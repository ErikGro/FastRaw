use super::history::{Frames, SAMPLE_INTERVAL, Sample};
use super::process::Usage;
use super::{Performance, frames_label};
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Empty, Entity, Render, TestAppContext, VisualTestContext,
};
use std::time::Duration;

struct Blank;

impl Render for Blank {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        Empty
    }
}

/// The main window, which the performance window measures.
fn open_measured_window(cx: &mut TestAppContext) -> AnyWindowHandle {
    cx.update(|cx| {
        gpui_kit::init(cx);
        super::bind_keys(cx);
    });
    let window = cx.add_window(|window, cx| {
        let blank = cx.new(|_| Blank);
        Root::new(blank, window, cx)
    });
    let window = window.into();
    cx.update(|cx| super::init(window, cx));
    window
}

fn press_shortcut(window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| window.press("secondary-alt-p", cx))
        .expect("the window is open");
    cx.run_until_parked();
}

fn performance_window(measured: AnyWindowHandle, cx: &TestAppContext) -> AnyWindowHandle {
    let others: Vec<_> = cx
        .windows()
        .into_iter()
        .filter(|window| *window != measured)
        .collect();
    let [window] = others.as_slice() else {
        panic!("there is one performance window, not {}", others.len());
    };
    *window
}

fn pass_time(cx: &mut TestAppContext) {
    cx.executor().advance_clock(SAMPLE_INTERVAL);
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_shortcut_opens_one_window_from_either_window(cx: &mut TestAppContext) {
    let measured = open_measured_window(cx);
    press_shortcut(measured, cx);
    let performance = performance_window(measured, cx);

    press_shortcut(measured, cx);
    press_shortcut(performance, cx);
    assert_eq!(performance_window(measured, cx), performance);
}

#[gpui_kit::test]
fn a_closed_window_opens_again(cx: &mut TestAppContext) {
    let measured = open_measured_window(cx);
    press_shortcut(measured, cx);
    let first = performance_window(measured, cx);
    cx.update_window(first, |_, window, _| window.remove_window())
        .expect("the window is open");
    cx.run_until_parked();

    press_shortcut(measured, cx);
    assert_ne!(performance_window(measured, cx), first);
}

#[gpui_kit::test]
fn it_closes_with_the_measured_window(cx: &mut TestAppContext) {
    let measured = open_measured_window(cx);
    press_shortcut(measured, cx);
    cx.update_window(measured, |_, window, _| window.remove_window())
        .expect("the window is open");

    pass_time(cx);
    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn it_measures_the_process_and_the_frames(cx: &mut TestAppContext) {
    let measured = open_measured_window(cx);
    press_shortcut(measured, cx);
    let performance = performance_window(measured, cx);
    cx.update_window(performance, |_, window, cx| {
        window.render_frame(cx);
        window.find("measuring");
    })
    .expect("the window is open");

    pass_time(cx);
    cx.update_window(performance, |_, window, cx| {
        window.render_frame(cx);
        let memory = window.find("memory");
        let label = memory.label().expect("the memory has a label");
        assert!(label.ends_with(" MB") && label != "Memory: 0 MB", "{label}");
    })
    .expect("the window is open");
}

fn show_sample(sample: Sample, cx: &mut TestAppContext) -> &mut VisualTestContext {
    let measured = open_measured_window(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let performance: Entity<Performance> = cx.new(|cx| Performance::new(measured, window, cx));
        performance.update(cx, |performance, _| performance.history.push(sample));
        Root::new(performance, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx
}

#[gpui_kit::test]
fn missing_values_are_not_shown_as_zero(cx: &mut TestAppContext) {
    let sample = Sample {
        frames: Frames {
            count: 3,
            late: Some(1),
            slowest_draw: Duration::from_micros(4200),
        },
        usage: Usage {
            cpu_percent: 250.0,
            memory_bytes: 540_000_000,
            gpu_percent: None,
        },
    };
    let cx = show_sample(sample, cx);

    cx.update(|window, _| {
        for (id, label) in [
            ("slowest-draw", "Slowest draw: 4.2 ms"),
            ("cpu", "CPU: 250%"),
            ("memory", "Memory: 540 MB"),
            ("gpu", "GPU: Not available"),
        ] {
            assert_eq!(window.find(id).label(), Some(label));
        }
    });
}

#[test]
fn late_frames_are_named_only_if_they_are_known() {
    let mut frames = Frames {
        count: 12,
        ..Frames::default()
    };
    assert_eq!(frames_label(&frames), "12 frames");
    frames.late = Some(0);
    assert_eq!(frames_label(&frames), "12 frames, 0 late");
}
