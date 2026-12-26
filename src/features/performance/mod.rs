//! A window that shows how fast the app is and what it uses, for development.

mod history;
mod process;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::chart::AreaChart;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncWindowContext, Bounds, Context,
    FrameDurationSnapshot, InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Task, TaskExt as _,
    TestSupportExt as _, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowOptions, actions,
    div, px, rems, size,
};

use crate::core::timing::Step;
use crate::ui::status;
use history::{CAPACITY, Frames, History, SAMPLE_INTERVAL, Sample};
use process::ProcessMonitor;

actions!(performance, [OpenPerformance]);

/// Lets `OpenPerformance` open the window that measures `measured`.
pub fn init(measured: AnyWindowHandle, cx: &mut App) {
    let opened = Rc::new(Cell::new(None::<AnyWindowHandle>));
    cx.on_action(move |_: &OpenPerformance, cx| {
        let opened = opened.clone();
        // The shortcut arrives while its window is being updated, and then nothing else can.
        cx.defer(move |cx| {
            let is_open = opened.get().is_some_and(|window| {
                window
                    .update(cx, |_, window, _| window.activate_window())
                    .is_ok()
            });
            if !is_open {
                open(measured, opened, cx);
            }
        });
    });
}

/// Separate from `init`, because the menu shows only shortcuts that are bound before it is set.
pub fn bind_keys(cx: &mut App) {
    let action = Box::new(OpenPerformance);
    let shortcut = KeyBinding::load("secondary-alt-p", action, None, false, None, cx)
        .expect("the shortcut is valid");
    cx.bind_keys([shortcut]);
}

fn open(measured: AnyWindowHandle, opened: Rc<Cell<Option<AnyWindowHandle>>>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(760.), px(680.)),
            cx,
        ))),
        window_min_size: Some(size(px(560.), px(400.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Performance".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        opened.set(Some(window.window_handle()));
        cx.new(|cx| Performance::new(measured, window, cx))
    })
    .detach_and_log_err(cx);
}

struct Performance {
    history: History,
    failure: Option<SharedString>,
    _sampling: Task<()>,
}

impl Performance {
    fn new(measured: AnyWindowHandle, window: &Window, cx: &mut Context<Self>) -> Self {
        Self {
            history: History::default(),
            failure: None,
            _sampling: cx.spawn_in(window, async move |this, cx| {
                sample_until_closed(measured, this, cx).await;
            }),
        }
    }
}

async fn sample_until_closed(
    measured: AnyWindowHandle,
    this: WeakEntity<Performance>,
    cx: &mut AsyncWindowContext,
) {
    let mut monitor = ProcessMonitor::start();
    let mut previous = None;
    loop {
        let snapshot = measured.update(cx, |_, window, _| window.frame_duration_snapshot());
        let Ok(snapshot) = snapshot else {
            // On Windows and Linux the app runs until its last window is closed. If this one is
            // closed as well, there is nothing left to do.
            let _ = cx.update(|window, _| window.remove_window());
            return;
        };
        if let Some(previous) = &previous {
            let frames = frames_between(previous, &snapshot);
            let usage;
            (monitor, usage) = cx
                .background_spawn(async move {
                    let usage = monitor.read();
                    (monitor, usage)
                })
                .await;
            let has_failed = usage.is_err();
            let updated = this.update(cx, |this, cx| {
                match usage {
                    Ok(usage) => this.history.push(Sample { frames, usage }),
                    Err(error) => {
                        this.failure = Some(format!("The app can't be measured: {error}").into());
                    }
                }
                cx.notify();
            });
            if has_failed || updated.is_err() {
                return;
            }
        }
        previous = Some(snapshot);
        cx.background_executor().timer(SAMPLE_INTERVAL).await;
    }
}

/// GPUI counts since the window opened, separately for each refresh rate it was shown at.
fn frames_between(earlier: &FrameDurationSnapshot, later: &FrameDurationSnapshot) -> Frames {
    let mut frames = Frames::default();
    for total in &later.by_refresh_interval {
        let recent = earlier
            .by_refresh_interval
            .iter()
            .find(|earlier| earlier.refresh_interval == total.refresh_interval)
            .map_or_else(|| total.clone(), |earlier| total.since(earlier));
        frames.count += recent.frames_drawn;
        if recent.frames_on_time + recent.frames_late > 0 {
            *frames.late.get_or_insert(0) += recent.frames_late;
        }
        if recent.frames_drawn > 0 {
            let slowest_draw = Duration::from_nanos(recent.draw_duration.max());
            frames.slowest_draw = frames.slowest_draw.max(slowest_draw);
        }
    }
    frames
}

impl Render for Performance {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = if let Some(failure) = &self.failure {
            status::error("performance-error", failure.clone())
        } else if let Some(latest) = self.history.latest() {
            v_flex()
                .gap_6()
                .child(self.charts(latest, cx))
                .child(step_table())
                .into_any_element()
        } else {
            status::loading("measuring", "Measuring")
        };
        div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                v_flex()
                    .size_full()
                    .p_4()
                    .child(content)
                    .overflow_y_scrollbar(),
            )
    }
}

impl Performance {
    fn charts(&self, latest: &Sample, cx: &App) -> impl IntoElement {
        let draws = Metric {
            id: "slowest-draw",
            title: "Slowest draw",
            note: frames_label(&latest.frames).into(),
            format: |value| format!("{value:.1} ms"),
            latest: Some(milliseconds(latest.frames.slowest_draw)),
            values: self
                .history
                .values(|sample| Some(milliseconds(sample.frames.slowest_draw))),
            maximum: None,
        };
        let cpu = Metric {
            id: "cpu",
            title: "CPU",
            note: "100% is one core".into(),
            format: |value| format!("{value:.0}%"),
            latest: Some(latest.usage.cpu_percent.into()),
            values: self
                .history
                .values(|sample| Some(sample.usage.cpu_percent.into())),
            maximum: None,
        };
        let memory = Metric {
            id: "memory",
            title: "Memory",
            note: "Resident".into(),
            format: |value| format!("{value:.0} MB"),
            latest: Some(megabytes(latest.usage.memory_bytes)),
            values: self
                .history
                .values(|sample| Some(megabytes(sample.usage.memory_bytes))),
            maximum: None,
        };
        let gpu = Metric {
            id: "gpu",
            title: "GPU",
            note: "All apps".into(),
            format: |value| format!("{value:.0}%"),
            latest: latest.usage.gpu_percent.map(f64::from),
            values: self
                .history
                .values(|sample| sample.usage.gpu_percent.map(f64::from)),
            maximum: Some(100.0),
        };
        let row = |left: Metric, right: Metric| {
            h_flex()
                .gap_6()
                .child(left.render(cx))
                .child(right.render(cx))
        };
        v_flex()
            .gap_6()
            .child(row(draws, cpu))
            .child(row(memory, gpu))
    }
}

struct Metric {
    id: &'static str,
    title: &'static str,
    note: SharedString,
    format: fn(f64) -> String,
    /// `None` if the system doesn't report it.
    latest: Option<f64>,
    values: Vec<f64>,
    /// The top of the axis. `None` fits it to the values.
    maximum: Option<f64>,
}

impl Metric {
    fn render(self, cx: &App) -> impl IntoElement {
        let Self { title, format, .. } = self;
        let latest: SharedString = self
            .latest
            .map_or_else(|| "Not available".into(), |value| format(value).into());
        let count = self.values.len();
        let chart = AreaChart::new(self.values.into_iter().enumerate())
            .id(format!("{}-chart", self.id))
            .accessibility_label(format!("{title}, last two minutes"))
            .x(move |(index, _)| {
                let age = SAMPLE_INTERVAL * (count - 1 - index) as u32;
                format!("{:.1} s ago", age.as_secs_f64())
            })
            .y(|(_, value)| *value)
            .name(title)
            .linear()
            .point_count(CAPACITY)
            .x_axis(false)
            .y_axis(true)
            .y_tick_count(3)
            .y_tick_format(format)
            .tooltip_value(move |_, _, value| format(value).into())
            .appear(false);
        let chart = match self.maximum {
            Some(maximum) => chart.y_domain(0.0, maximum).y_padding(0.0, 0.0),
            None => chart,
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .child(div().font_semibold().child(title))
                    .child(
                        div()
                            .id(self.id)
                            .test_support()
                            .role(Role::Status)
                            .aria_label(format!("{title}: {latest}"))
                            .child(latest),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.note),
            )
            .child(div().h(rems(7.5)).child(chart))
    }
}

fn step_table() -> impl IntoElement {
    let header = ["Runs", "Latest", "Average", "Slowest"]
        .map(|title| TableHead::new().text_right().child(title));
    let rows = Step::ALL.map(|step| {
        let summary = step.summary();
        let duration = |duration: Option<Duration>| {
            let text = duration.map_or("–".into(), |duration| {
                format!("{:.1} ms", milliseconds(duration))
            });
            TableCell::new().text_right().child(text)
        };
        let average = summary.average();
        TableRow::new()
            .child(TableCell::new().child(step_title(step)))
            .child(
                TableCell::new()
                    .text_right()
                    .child(summary.count.to_string()),
            )
            .child(duration(average.map(|_| summary.latest)))
            .child(duration(average))
            .child(duration(average.map(|_| summary.slowest)))
    });
    Table::new()
        .child(
            TableHeader::new().child(
                TableRow::new()
                    .child(TableHead::new().child("Step, since the start"))
                    .children(header),
            ),
        )
        .child(TableBody::new().children(rows))
}

fn step_title(step: Step) -> &'static str {
    match step {
        Step::LoadRaw => "Load raw file",
        Step::Shrink => "Shrink to preview",
        Step::Develop => "Develop preview",
        Step::LoadThumbnail => "Load thumbnail",
    }
}

fn frames_label(frames: &Frames) -> String {
    match frames.late {
        Some(late) => format!("{} frames, {late} late", frames.count),
        None => format!("{} frames", frames.count),
    }
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}
