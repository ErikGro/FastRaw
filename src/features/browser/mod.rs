mod grid;
mod layout;
mod search;
mod selection;
#[cfg(test)]
mod tests;
mod thumbnail;
mod tile;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex, v_virtual_list};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, PathPromptOptions,
    Render, Role, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, TaskExt as _, TestSupportExt as _, Window, actions, div,
    prelude::FluentBuilder as _, px, rems, size,
};

use crate::ui::zoom;
use grid::Grid;
use layout::{DEFAULT_TILE_WIDTH, TILE_WIDTH_LIMITS, thumbnail_size};
use search::find_photos;
use thumbnail::{Thumbnail, load_thumbnail};
use tile::photo_tile;

const KEY_CONTEXT: &str = "Browser";

actions!(
    browser,
    [
        SelectPrevious,
        SelectNext,
        SelectAbove,
        SelectBelow,
        OpenSelected
    ]
);

pub fn init(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", SelectPrevious, context),
        KeyBinding::new("right", SelectNext, context),
        KeyBinding::new("up", SelectAbove, context),
        KeyBinding::new("down", SelectBelow, context),
        KeyBinding::new("enter", OpenSelected, context),
    ]);
}

/// The browse screen: shows the raw photos of a folder. It emits [`OpenPhoto`] when one is chosen
/// for editing.
pub struct Browser {
    content: Content,
    focus_handle: FocusHandle,
    tile_width: Entity<SliderState>,
    _tile_width_changed: Subscription,
}

pub struct OpenPhoto(pub PathBuf);

impl EventEmitter<OpenPhoto> for Browser {}

enum Content {
    NoFolder,
    Listing { name: SharedString, _list: Task<()> },
    Failed(SharedString),
    Open(Grid),
}

impl Browser {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let tile_width = cx.new(|_| {
            SliderState::new()
                .min(TILE_WIDTH_LIMITS.start)
                .max(TILE_WIDTH_LIMITS.end)
                // Zero means that it moves without steps.
                .step(0.0)
                .default_value(DEFAULT_TILE_WIDTH)
        });
        let _tile_width_changed =
            cx.subscribe(&tile_width, |_, _, _: &SliderEvent, cx| cx.notify());
        Self {
            content: Content::NoFolder,
            focus_handle: cx.focus_handle().tab_stop(true),
            tile_width,
            _tile_width_changed,
        }
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let chosen_paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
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
                    this.content =
                        Content::Failed(format!("The folder dialog didn't open: {error}").into());
                    cx.notify();
                }
            })
        })
        .detach_and_log_err(cx);
    }

    pub fn open(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let name = display_name(&folder);
        self.content = Content::Listing {
            name: name.clone(),
            // Opening another folder drops this task, which ends the search.
            _list: cx.spawn(async move |this, cx| {
                let result = find_photos(folder, cx).await;
                // It fails only when the browser is gone, and then nobody waits for the photos.
                let _ = this.update(cx, |this, cx| {
                    this.content = match result {
                        Ok(found) => Content::Open(Grid::new(name, found)),
                        Err(error) => {
                            Content::Failed(format!("{name} can't be read: {error}").into())
                        }
                    };
                    cx.notify();
                });
            }),
        };
        cx.notify();
    }

    /// Called whenever the rows are drawn.
    fn fit_grid(&mut self, window: &Window, cx: &mut Context<Self>) {
        let chosen_width = self.tile_width.read(cx).value().end();
        let zoom = zoom::factor(cx);
        let Content::Open(grid) = &mut self.content else {
            return;
        };
        let viewport = grid.scroll_handle.bounds().size;
        if grid.fit(viewport, chosen_width, zoom, window) {
            // GPUI ignores a `notify` while it draws.
            let browser = cx.entity();
            window.on_next_frame(move |_, cx| browser.update(cx, |_, cx| cx.notify()));
        }
        self.load_thumbnails(cx);
    }

    fn load_thumbnails(&mut self, cx: &mut Context<Self>) {
        let Content::Open(grid) = &mut self.content else {
            return;
        };
        let size = thumbnail_size(grid.image_width);
        for index in grid.plan_loading() {
            let previous = grid
                .thumbnails
                .get(&index)
                .and_then(Thumbnail::image)
                .cloned();
            let path = grid.photos[index].clone();
            let loading = cx.background_spawn(async move { load_thumbnail(&path, size) });
            let _load = cx.spawn(async move |this, cx| {
                let result = loading.await;
                // Opening another folder drops this task, so the index belongs to the open folder.
                let _ = this.update(cx, |this, cx| {
                    if let Content::Open(grid) = &mut this.content {
                        let thumbnail = match result {
                            Ok(image) => Thumbnail::Ready { image, size },
                            Err(error) => Thumbnail::Failed(error.to_string().into()),
                        };
                        grid.thumbnails.insert(index, thumbnail);
                        this.load_thumbnails(cx);
                        cx.notify();
                    }
                });
            });
            grid.thumbnails
                .insert(index, Thumbnail::Loading { previous, _load });
        }
    }

    fn click_photo(&mut self, index: usize, event: &ClickEvent, cx: &mut Context<Self>) {
        let Content::Open(grid) = &mut self.content else {
            return;
        };
        let modifiers = event.modifiers();
        if modifiers.shift {
            grid.selection.extend_to(index);
        } else if modifiers.secondary(cx) {
            grid.selection.toggle(index);
        } else {
            grid.selection.select_only(index);
            if event.click_count() == 2 {
                self.open_selected(cx);
            }
        }
        cx.notify();
    }

    fn open_selected(&mut self, cx: &mut Context<Self>) {
        if let Content::Open(grid) = &self.content
            && let Some(index) = grid.selection.current()
        {
            cx.emit(OpenPhoto(grid.photos[index].clone()));
        }
    }

    /// Moves the selection by photos and rows.
    fn move_selection(&mut self, photos: isize, rows: isize, cx: &mut Context<Self>) {
        let Content::Open(grid) = &mut self.content else {
            return;
        };
        let columns = grid.columns;
        let offset = photos + rows * columns as isize;
        grid.selection.move_by(offset, grid.photos.len());
        if let Some(index) = grid.selection.current() {
            grid.scroll_handle
                .scroll_to_item(index / columns, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn content(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.content {
            Content::NoFolder => message("No folder open", "Open a folder to see its raw photos."),
            Content::Listing { name, .. } => h_flex()
                .id("listing")
                .test_support()
                .role(Role::Status)
                .aria_label(format!("Looking for photos in {name}"))
                .size_full()
                .justify_center()
                .gap_2()
                .child(Spinner::new())
                .child(format!("Looking for photos in {name}"))
                .into_any_element(),
            Content::Failed(message) => div()
                .id("folder-error")
                .test_support()
                .child(Alert::error("folder-error-alert", message.clone()))
                .into_any_element(),
            Content::Open(grid) => v_flex()
                .size_full()
                .gap_4()
                .children(unreadable_folders_alert(&grid.unreadable_folders))
                .child(if grid.photos.is_empty() {
                    message(
                        "No raw photos",
                        format!("{} and its subfolders contain none.", grid.folder_name),
                    )
                } else {
                    self.grid(grid, cx)
                })
                .into_any_element(),
        }
    }

    fn grid(&self, grid: &Grid, cx: &mut Context<Self>) -> AnyElement {
        let browser = cx.entity();
        let row_sizes = Rc::new(vec![size(px(0.), grid.row_height); grid.row_count()]);
        div()
            .id("photos")
            .test_support()
            .role(Role::ListBox)
            .aria_label("Photos")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
                this.move_selection(-1, 0, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                this.move_selection(1, 0, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAbove, _, cx| {
                this.move_selection(0, -1, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectBelow, _, cx| {
                this.move_selection(0, 1, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSelected, _, cx| this.open_selected(cx)))
            .relative()
            .flex_1()
            .min_h_0()
            // Puts the scroll bar into the screen's right margin instead of over the photos.
            .mr_neg_4()
            .pr_4()
            .child(
                v_virtual_list(cx.entity(), "rows", row_sizes, |this, rows, _, cx| {
                    let Content::Open(grid) = &this.content else {
                        return Vec::new();
                    };
                    rows.map(|row| {
                        h_flex().w_full().items_start().children(
                            grid.photos_in_rows(row..row + 1)
                                .map(|index| photo_tile(grid, index, cx)),
                        )
                    })
                    .collect()
                })
                .track_scroll(&grid.scroll_handle),
            )
            .vertical_scrollbar(&grid.scroll_handle)
            .on_prepaint(move |_, window, cx| {
                browser.update(cx, |this, cx| this.fit_grid(window, cx));
            })
            .into_any_element()
    }
}

impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = match &self.content {
            Content::Open(grid) => Some(grid.summary()),
            _ => None,
        };
        v_flex()
            .size_full()
            .gap_4()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_4()
                    .child(
                        Button::new("open-folder")
                            .primary()
                            .icon(IconName::FolderOpen)
                            .label("Open folder")
                            .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx))),
                    )
                    .when_some(summary, |header, summary| {
                        header
                            .child(
                                div()
                                    .id("summary")
                                    .test_support()
                                    .role(Role::Status)
                                    .aria_label(summary.clone())
                                    .flex_1()
                                    .min_w(rems(8.))
                                    .truncate()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(summary),
                            )
                            .child(tile_size_slider(&self.tile_width, cx))
                    }),
            )
            .child(v_flex().flex_1().min_h_0().w_full().child(self.content(cx)))
    }
}

fn tile_size_slider(tile_width: &Entity<SliderState>, cx: &App) -> impl IntoElement {
    const LABEL: &str = "Tile size";
    h_flex()
        .flex_none()
        .gap_4()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(LABEL),
        )
        .child(
            div()
                .w(rems(8.75))
                .child(Slider::new(tile_width).accessibility_label(LABEL)),
        )
}

fn message(title: &'static str, description: impl Into<SharedString>) -> AnyElement {
    Empty::new()
        .header(
            EmptyHeader::new()
                .title(EmptyTitle::new().child(title))
                .description(EmptyDescription::new().child(description.into())),
        )
        .into_any_element()
}

fn unreadable_folders_alert(folders: &[String]) -> Option<impl IntoElement> {
    const NAMED: usize = 3;
    if folders.is_empty() {
        return None;
    }
    let mut names: Vec<String> = folders.iter().take(NAMED).cloned().collect();
    if folders.len() > NAMED {
        names.push(format!("{} more", folders.len() - NAMED));
    }
    Some(
        div().id("unreadable-folders").test_support().child(
            Alert::warning("unreadable-folders-alert", names.join(", "))
                .title("Some subfolders can't be read"),
        ),
    )
}

fn display_name(path: &Path) -> SharedString {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
        .into()
}
