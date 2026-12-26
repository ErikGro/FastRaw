use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, Corners, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, PathPromptOptions, Pixels, Render, RenderImage, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, TaskExt as _,
    TestSupportExt as _, Window, canvas, div, point, px, rems, size,
};
use image::{Frame, RgbaImage};

use crate::core::develop::{Edits, develop, fit_within, shrink};
use crate::core::raw::{self, LoadError, Photo};

/// The editor screen: opens a raw photo, shows it and edits it.
pub struct Editor {
    document: Document,
}

enum Document {
    Empty,
    Loading { name: SharedString, _load: Task<()> },
    Failed(SharedString),
    Open(Box<OpenPhoto>),
}

struct OpenPhoto {
    name: SharedString,
    photo: Arc<Photo>,
    sliders: Sliders,
    /// The size of the preview that the window asked for last, in device pixels.
    wanted_size: Option<(usize, usize)>,
    preview: Option<Preview>,
    /// One preview renders at a time. When it is done, the next one starts if it is outdated.
    preview_task: Option<Task<()>>,
}

struct Preview {
    size: (usize, usize),
    edits: Edits,
    /// The photo at this size without the edits, so that a new edit doesn't have to shrink it again.
    shrunken: Arc<Photo>,
    image: Arc<RenderImage>,
}

/// The sliders hold the edits, nothing else does.
struct Sliders {
    exposure: Entity<SliderState>,
    temperature: Entity<SliderState>,
    tint: Entity<SliderState>,
    contrast: Entity<SliderState>,
    _subscriptions: [Subscription; 4],
}

impl Sliders {
    fn new(cx: &mut Context<Editor>) -> Self {
        let mut slider = |limit: f32, step: f32| {
            cx.new(|_| SliderState::new().min(-limit).max(limit).step(step))
        };
        let exposure = slider(5.0, 0.05);
        let temperature = slider(100.0, 1.0);
        let tint = slider(100.0, 1.0);
        let contrast = slider(100.0, 1.0);
        let _subscriptions = [&exposure, &temperature, &tint, &contrast].map(|slider| {
            cx.subscribe(slider, |editor, _, _: &SliderEvent, cx| {
                editor.update_preview(cx);
                cx.notify();
            })
        });
        Self {
            exposure,
            temperature,
            tint,
            contrast,
            _subscriptions,
        }
    }

    fn edits(&self, cx: &App) -> Edits {
        let value = |slider: &Entity<SliderState>| slider.read(cx).value().end();
        Edits {
            exposure: value(&self.exposure),
            temperature: value(&self.temperature),
            tint: value(&self.tint),
            contrast: value(&self.contrast),
        }
    }
}

impl Editor {
    pub fn new() -> Self {
        Self {
            document: Document::Empty,
        }
    }

    fn choose_file(&mut self, cx: &mut Context<Self>) {
        let chosen_paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            // The channel closes without an answer only when the app quits.
            let Ok(answer) = chosen_paths.await else {
                return Ok(());
            };
            this.update(cx, |this, cx| match answer {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.open(path, cx);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    this.document =
                        Document::Failed(format!("The file dialog didn't open: {error}").into());
                    cx.notify();
                }
            })
        })
        .detach_and_log_err(cx);
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let name = file_name(&path);
        let loading = cx.background_spawn(async move { raw::load(&path) });
        self.document = Document::Loading {
            name: name.clone(),
            _load: cx.spawn(async move |this, cx| {
                let result = loading.await;
                // It fails only when the editor is gone, and then nobody waits for the photo.
                let _ = this.update(cx, |this, cx| this.finish_loading(name, result, cx));
            }),
        };
        cx.notify();
    }

    fn finish_loading(
        &mut self,
        name: SharedString,
        result: Result<Photo, LoadError>,
        cx: &mut Context<Self>,
    ) {
        self.document = match result {
            Ok(photo) => Document::Open(Box::new(OpenPhoto {
                name,
                photo: Arc::new(photo),
                sliders: Sliders::new(cx),
                wanted_size: None,
                preview: None,
                preview_task: None,
            })),
            Err(error) => Document::Failed(format!("{name}: {error}").into()),
        };
        cx.notify();
    }

    fn reset_edits(&mut self, cx: &mut Context<Self>) {
        if let Document::Open(open) = &mut self.document {
            open.sliders = Sliders::new(cx);
            self.update_preview(cx);
            cx.notify();
        }
    }

    /// Called whenever the photo is drawn, with the space it has in device pixels.
    fn fit_preview(&mut self, available: (usize, usize), cx: &mut Context<Self>) {
        let Document::Open(open) = &mut self.document else {
            return;
        };
        let wanted_size = fit_within((open.photo.width, open.photo.height), available);
        if open.wanted_size != Some(wanted_size) {
            open.wanted_size = Some(wanted_size);
            self.update_preview(cx);
        }
    }

    fn update_preview(&mut self, cx: &mut Context<Self>) {
        let Document::Open(open) = &mut self.document else {
            return;
        };
        let Some(size) = open.wanted_size else {
            return;
        };
        let edits = open.sliders.edits(cx);
        let same_size = open.preview.as_ref().filter(|preview| preview.size == size);
        let is_current = same_size.is_some_and(|preview| preview.edits == edits);
        if is_current || open.preview_task.is_some() {
            return;
        }
        let shrunken = same_size.map(|preview| preview.shrunken.clone());
        let photo = open.photo.clone();
        let rendering = cx.background_spawn(async move {
            let shrunken = shrunken.unwrap_or_else(|| Arc::new(shrink(&photo, size)));
            render_preview(shrunken, edits)
        });
        open.preview_task = Some(cx.spawn(async move |this, cx| {
            let preview = rendering.await;
            // Opening another photo drops this task, so the preview belongs to the open photo.
            let _ = this.update(cx, |this, cx| {
                if let Document::Open(open) = &mut this.document {
                    open.preview = Some(preview);
                    open.preview_task = None;
                    cx.notify();
                    this.update_preview(cx);
                }
            });
        }));
    }

    fn content(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.document {
            Document::Empty => Empty::new()
                .header(
                    EmptyHeader::new()
                        .title(EmptyTitle::new().child("No photo open"))
                        .description(EmptyDescription::new().child("Open a raw file to edit it.")),
                )
                .into_any_element(),
            Document::Loading { name, .. } => h_flex()
                .id("loading")
                .test_support()
                .role(Role::Status)
                .aria_label(format!("Opening {name}"))
                .size_full()
                .justify_center()
                .gap_2()
                .child(Spinner::new())
                .child(format!("Opening {name}"))
                .into_any_element(),
            Document::Failed(message) => div()
                .id("load-error")
                .test_support()
                .child(Alert::error("load-error-alert", message.clone()))
                .into_any_element(),
            Document::Open(open) => h_flex()
                .size_full()
                .gap_4()
                .child(
                    div()
                        .id("photo")
                        .test_support()
                        .role(Role::Image)
                        .aria_label(open.name.clone())
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(photo_canvas(cx.entity(), open)),
                )
                .child(edit_panel(&open.sliders, cx))
                .into_any_element(),
        }
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .gap_4()
            .child(
                h_flex().child(
                    Button::new("open-photo")
                        .primary()
                        .icon(IconName::FolderOpen)
                        .label("Open photo")
                        .on_click(cx.listener(|this, _, _, cx| this.choose_file(cx))),
                ),
            )
            .child(v_flex().flex_1().min_h_0().w_full().child(self.content(cx)))
    }
}

fn file_name(path: &Path) -> SharedString {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
        .into()
}

fn render_preview(shrunken: Arc<Photo>, edits: Edits) -> Preview {
    let size = (shrunken.width, shrunken.height);
    // GPUI reads the pixels as BGRA, although the type says RGBA.
    let pixels = RgbaImage::from_raw(size.0 as u32, size.1 as u32, develop(&shrunken, &edits))
        .expect("the preview has four bytes for each pixel");
    Preview {
        size,
        edits,
        shrunken,
        image: Arc::new(RenderImage::new(vec![Frame::new(pixels)])),
    }
}

fn edit_panel(sliders: &Sliders, cx: &mut Context<Editor>) -> impl IntoElement {
    let edits = sliders.edits(cx);
    v_flex()
        .w(rems(12.5))
        .h_full()
        .flex_none()
        .gap_4()
        .child(edit_slider(
            "Exposure",
            format!("{:+.2} EV", edits.exposure),
            &sliders.exposure,
            cx,
        ))
        .child(edit_slider(
            "Temperature",
            format!("{:+.0}", edits.temperature),
            &sliders.temperature,
            cx,
        ))
        .child(edit_slider(
            "Tint",
            format!("{:+.0}", edits.tint),
            &sliders.tint,
            cx,
        ))
        .child(edit_slider(
            "Contrast",
            format!("{:+.0}", edits.contrast),
            &sliders.contrast,
            cx,
        ))
        .child(
            Button::new("reset-edits")
                .label("Reset")
                .disabled(edits == Edits::default())
                .on_click(cx.listener(|this, _, _, cx| this.reset_edits(cx))),
        )
}

fn edit_slider(
    label: &'static str,
    value: String,
    slider: &Entity<SliderState>,
    cx: &App,
) -> impl IntoElement {
    v_flex()
        .gap_2()
        .text_sm()
        .child(
            h_flex()
                .justify_between()
                .child(label)
                .child(div().text_color(cx.theme().muted_foreground).child(value)),
        )
        .child(Slider::new(slider).accessibility_label(label))
}

fn photo_canvas(editor: Entity<Editor>, open: &OpenPhoto) -> impl IntoElement {
    let photo_size = (open.photo.width, open.photo.height);
    let image = open.preview.as_ref().map(|preview| preview.image.clone());
    canvas(
        move |bounds, window: &mut Window, cx: &mut App| {
            let available = device_size(bounds, window.scale_factor());
            editor.update(cx, |editor, cx| editor.fit_preview(available, cx));
        },
        move |bounds, (), window, _| {
            let Some(image) = image else {
                return;
            };
            // While the window resizes, the last preview is stretched until the next one is done.
            let scale_factor = window.scale_factor();
            let fitted_size = fit_within(photo_size, device_size(bounds, scale_factor));
            let image_bounds = centered(fitted_size, bounds, scale_factor);
            window
                .paint_image(
                    image_bounds,
                    image_bounds,
                    Corners::default(),
                    image,
                    0,
                    false,
                )
                .expect("a preview is never larger than the window, so it fits into a texture");
        },
    )
    .size_full()
}

fn device_size(bounds: Bounds<Pixels>, scale_factor: f32) -> (usize, usize) {
    let device_length = |length: Pixels| (f32::from(length) * scale_factor).floor() as usize;
    (
        device_length(bounds.size.width),
        device_length(bounds.size.height),
    )
}

/// Centers an area of `used` device pixels so that its pixels line up with the screen's.
fn centered(used: (usize, usize), bounds: Bounds<Pixels>, scale_factor: f32) -> Bounds<Pixels> {
    let available = device_size(bounds, scale_factor);
    let offset = |available: usize, used: usize| available.saturating_sub(used) / 2;
    let logical = |device_length: usize| px(device_length as f32 / scale_factor);
    Bounds::new(
        bounds.origin
            + point(
                logical(offset(available.0, used.0)),
                logical(offset(available.1, used.1)),
            ),
        size(logical(used.0), logical(used.1)),
    )
}

#[cfg(test)]
mod tests {
    use super::{Document, Editor, device_size};
    use crate::core::develop::{Edits, fit_within};
    use crate::core::raw::{LoadError, Photo};
    use gpui_kit::component::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, point, px};
    use std::path::PathBuf;

    fn open_editor(cx: &mut TestAppContext) -> (Entity<Editor>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let editor = cx.new(|_| Editor::new());
        let shown = editor.clone();
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(shown, window, cx));
        cx.update(|window, cx| window.render_frame(cx));
        (editor, cx)
    }

    fn gray_photo(width: usize, height: usize) -> Photo {
        Photo {
            width,
            height,
            samples: vec![0.5; width * height * 3],
        }
    }

    fn finish_loading(
        editor: &Entity<Editor>,
        result: Result<Photo, LoadError>,
        cx: &mut VisualTestContext,
    ) {
        editor.update(cx, |editor, cx| {
            editor.finish_loading("photo.cr3".into(), result, cx);
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    }

    #[gpui_kit::test]
    fn an_open_photo_gets_a_preview_that_fits_the_window(cx: &mut TestAppContext) {
        let (editor, cx) = open_editor(cx);
        finish_loading(&editor, Ok(gray_photo(8000, 10)), cx);

        let available = cx.update(|window, _| {
            let photo = window.find("photo");
            assert_eq!(photo.label(), Some("photo.cr3"));
            device_size(photo.bounds(), window.scale_factor())
        });
        editor.read_with(cx, |editor, _| {
            let Document::Open(open) = &editor.document else {
                panic!("the photo is open");
            };
            let preview = open.preview.as_ref().expect("the preview is rendered");
            assert_eq!(preview.size, fit_within((8000, 10), available));
            assert!(preview.size.0 < 8000);
        });
    }

    fn preview_edits(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> Edits {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        editor.read_with(cx, |editor, _| {
            let Document::Open(open) = &editor.document else {
                panic!("the photo is open");
            };
            open.preview
                .as_ref()
                .expect("the preview is rendered")
                .edits
        })
    }

    /// Clicks near the right end of the exposure slider.
    fn raise_exposure(editor: &Entity<Editor>, cx: &mut VisualTestContext) {
        let slider = editor.read_with(cx, |editor, _| {
            let Document::Open(open) = &editor.document else {
                panic!("the photo is open");
            };
            ("slider", open.sliders.exposure.entity_id())
        });
        cx.update(|window, cx| {
            let bounds = window.find(slider).bounds();
            let near_the_end = point(bounds.size.width - px(20.), bounds.size.height / 2.);
            window.click_at(slider, near_the_end, cx);
        });
    }

    #[gpui_kit::test]
    fn moving_a_slider_edits_the_preview_until_reset(cx: &mut TestAppContext) {
        let (editor, cx) = open_editor(cx);
        finish_loading(&editor, Ok(gray_photo(30, 20)), cx);
        assert_eq!(preview_edits(&editor, cx), Edits::default());
        cx.update(|window, _| assert_eq!(window.find("reset-edits").disabled(), Some(true)));

        raise_exposure(&editor, cx);
        let edits = preview_edits(&editor, cx);
        assert!(edits.exposure > 1.0, "{edits:?}");
        assert_eq!(
            Edits {
                exposure: 0.0,
                ..edits
            },
            Edits::default()
        );

        cx.update(|window, cx| window.click("reset-edits", cx));
        assert_eq!(preview_edits(&editor, cx), Edits::default());
        cx.update(|window, _| assert_eq!(window.find("reset-edits").disabled(), Some(true)));
    }

    #[gpui_kit::test]
    fn another_photo_starts_without_edits(cx: &mut TestAppContext) {
        let (editor, cx) = open_editor(cx);
        finish_loading(&editor, Ok(gray_photo(30, 20)), cx);
        raise_exposure(&editor, cx);
        assert_ne!(preview_edits(&editor, cx), Edits::default());

        finish_loading(&editor, Ok(gray_photo(30, 20)), cx);
        assert_eq!(preview_edits(&editor, cx), Edits::default());
    }

    #[gpui_kit::test]
    fn choosing_an_unreadable_file_shows_why(cx: &mut TestAppContext) {
        let (_, cx) = open_editor(cx);
        cx.update(|window, cx| window.click("open-photo", cx));
        cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("missing.cr3")]));
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("photo").is_none());
            window.find("load-error");
        });
    }

    #[gpui_kit::test]
    fn cancelling_the_dialog_keeps_the_photo(cx: &mut TestAppContext) {
        let (editor, cx) = open_editor(cx);
        finish_loading(&editor, Ok(gray_photo(30, 20)), cx);
        cx.update(|window, cx| window.click("open-photo", cx));
        cx.simulate_path_prompt_response(|_| None);
        cx.run_until_parked();

        editor.read_with(cx, |editor, _| {
            assert!(matches!(editor.document, Document::Open(_)));
        });
    }
}
