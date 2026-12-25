use std::collections::HashMap;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, ClickEvent, Context, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, KeyBinding, ObjectFit, ParentElement as _,
    PathPromptOptions, Pixels, Render, RenderImage, Role, ScrollStrategy, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Task, TaskExt as _,
    TestSupportExt as _, Window, actions, div, img, prelude::FluentBuilder as _, px, size,
    transparent_black,
};
use image::{DynamicImage, Frame};

use crate::folder;
use crate::raw::{self, LoadError};
use crate::selection::Selection;

const TILE_WIDTH: f32 = 200.0;
const IMAGE_HEIGHT: f32 = 150.0;
const ROW_HEIGHT: f32 = 194.0;
/// In pixels, enough for a tile on a screen with two pixels per point.
const THUMBNAIL_SIZE: usize = 400;
/// Some cameras embed previews of over 100 MB once decoded, so more at a time cost much memory.
const PARALLEL_LOADS: usize = 4;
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
}

pub struct OpenPhoto(pub PathBuf);

impl EventEmitter<OpenPhoto> for Browser {}

enum Content {
    NoFolder,
    Listing { name: SharedString, _list: Task<()> },
    Failed(SharedString),
    Open(Grid),
}

struct Grid {
    folder_name: SharedString,
    photos: Vec<PathBuf>,
    unreadable_folders: Vec<String>,
    selection: Selection,
    /// By index in `photos`. Only those near the view are kept.
    thumbnails: HashMap<usize, Thumbnail>,
    /// The space for the rows when they were drawn last.
    viewport: Size<Pixels>,
    scroll_handle: VirtualListScrollHandle,
}

enum Thumbnail {
    Loading { _load: Task<()> },
    Ready(Arc<RenderImage>),
    Failed(SharedString),
}

#[derive(Default)]
struct FoundPhotos {
    photos: Vec<PathBuf>,
    unreadable_folders: Vec<String>,
}

impl Grid {
    fn new(folder_name: SharedString, found: FoundPhotos) -> Self {
        Self {
            folder_name,
            photos: found.photos,
            unreadable_folders: found.unreadable_folders,
            selection: Selection::default(),
            thumbnails: HashMap::new(),
            viewport: Size::default(),
            scroll_handle: VirtualListScrollHandle::new(),
        }
    }

    fn columns(&self) -> usize {
        ((f32::from(self.viewport.width) / TILE_WIDTH) as usize).max(1)
    }

    fn row_count(&self) -> usize {
        self.photos.len().div_ceil(self.columns())
    }

    fn photos_in_rows(&self, rows: Range<usize>) -> Range<usize> {
        let first = rows.start * self.columns();
        let end = rows.end * self.columns();
        first.min(self.photos.len())..end.min(self.photos.len())
    }

    /// Forgets the thumbnails far from the view and returns the photos to load next.
    fn plan_loading(&mut self) -> Vec<usize> {
        let rows = rows_near_view(
            -f32::from(self.scroll_handle.offset().y),
            f32::from(self.viewport.height),
            self.row_count(),
        );
        let nearby = self.photos_in_rows(rows.nearby);
        let visible = self.photos_in_rows(rows.visible);
        // A load can't be interrupted, so it has to count until it is done.
        self.thumbnails.retain(|index, thumbnail| {
            nearby.contains(index) || matches!(thumbnail, Thumbnail::Loading { .. })
        });
        let loading = self
            .thumbnails
            .values()
            .filter(|thumbnail| matches!(thumbnail, Thumbnail::Loading { .. }))
            .count();
        visible
            .clone()
            .chain(visible.end..nearby.end)
            .chain(nearby.start..visible.start)
            .filter(|index| !self.thumbnails.contains_key(index))
            .take(PARALLEL_LOADS.saturating_sub(loading))
            .collect()
    }

    fn summary(&self) -> String {
        let count = match self.photos.len() {
            1 => "1 photo".to_string(),
            count => format!("{count} photos"),
        };
        match self.selection.len() {
            0 => format!("{count} in {}", self.folder_name),
            selected => format!("{count} in {}, {selected} selected", self.folder_name),
        }
    }
}

struct RowsNearView {
    visible: Range<usize>,
    /// The visible rows and one more screen on each side.
    nearby: Range<usize>,
}

fn rows_near_view(scroll_top: f32, viewport_height: f32, row_count: usize) -> RowsNearView {
    let rows_between = |top: f32, bottom: f32| {
        let first = (top.max(0.0) / ROW_HEIGHT) as usize;
        let end = (bottom.max(0.0) / ROW_HEIGHT).ceil() as usize;
        first.min(row_count)..end.min(row_count)
    };
    let scroll_bottom = scroll_top + viewport_height;
    RowsNearView {
        visible: rows_between(scroll_top, scroll_bottom),
        nearby: rows_between(
            scroll_top - viewport_height,
            scroll_bottom + viewport_height,
        ),
    }
}

impl Browser {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            content: Content::NoFolder,
            focus_handle: cx.focus_handle().tab_stop(true),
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

    /// Called whenever the rows are drawn, with the space they have.
    fn fit_grid(&mut self, viewport: Size<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let Content::Open(grid) = &mut self.content else {
            return;
        };
        let drawn_columns = grid.columns();
        grid.viewport = viewport;
        if grid.columns() != drawn_columns {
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
        for index in grid.plan_loading() {
            let path = grid.photos[index].clone();
            let loading = cx.background_spawn(async move { load_thumbnail(&path) });
            let _load = cx.spawn(async move |this, cx| {
                let result = loading.await;
                // Opening another folder drops this task, so the index belongs to the open folder.
                let _ = this.update(cx, |this, cx| {
                    if let Content::Open(grid) = &mut this.content {
                        let thumbnail = match result {
                            Ok(image) => Thumbnail::Ready(image),
                            Err(error) => Thumbnail::Failed(error.to_string().into()),
                        };
                        grid.thumbnails.insert(index, thumbnail);
                        this.load_thumbnails(cx);
                        cx.notify();
                    }
                });
            });
            grid.thumbnails.insert(index, Thumbnail::Loading { _load });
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
        let columns = grid.columns();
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
        let row_sizes = Rc::new(vec![size(px(0.), px(ROW_HEIGHT)); grid.row_count()]);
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
            .w_full()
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
            .on_prepaint(move |bounds, window, cx| {
                browser.update(cx, |this, cx| this.fit_grid(bounds.size, window, cx));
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
                    .gap_4()
                    .child(
                        Button::new("open-folder")
                            .primary()
                            .icon(IconName::FolderOpen)
                            .label("Open folder")
                            .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx))),
                    )
                    .children(summary.map(|summary| {
                        div()
                            .id("summary")
                            .test_support()
                            .role(Role::Status)
                            .aria_label(summary.clone())
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(summary)
                    })),
            )
            .child(v_flex().flex_1().min_h_0().w_full().child(self.content(cx)))
    }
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

fn photo_tile(grid: &Grid, index: usize, cx: &mut Context<Browser>) -> AnyElement {
    let path = &grid.photos[index];
    let name = display_name(path);
    let is_selected = grid.selection.contains(index);
    let thumbnail = grid.thumbnails.get(&index);
    let tile = v_flex()
        .id(Arc::<Path>::from(path.as_path()))
        .test_support()
        .role(Role::ListBoxOption)
        .aria_label(name.clone())
        .aria_selected(is_selected)
        .aria_position_in_set(index + 1)
        .aria_size_of_set(grid.photos.len());
    let tile = match thumbnail {
        Some(Thumbnail::Failed(reason)) => tile.aria_description(reason.clone()),
        _ => tile,
    };
    let image = h_flex()
        .w_full()
        .h(px(IMAGE_HEIGHT))
        .justify_center()
        .overflow_hidden()
        .rounded(cx.theme().radius)
        .bg(cx.theme().muted);
    let image = match thumbnail {
        Some(Thumbnail::Ready(thumbnail)) => image.child(
            img(thumbnail.clone())
                .size_full()
                .object_fit(ObjectFit::Contain),
        ),
        Some(Thumbnail::Failed(reason)) => image
            .p_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(reason.clone()),
        Some(Thumbnail::Loading { .. }) | None => image,
    };
    tile.w(px(TILE_WIDTH))
        .h(px(ROW_HEIGHT))
        .flex_none()
        .p_2()
        .gap_1()
        .rounded(cx.theme().radius)
        .border_2()
        .border_color(transparent_black())
        .when(is_selected, |tile| {
            tile.bg(cx.theme().list_active)
                .border_color(cx.theme().list_active_border)
        })
        .child(image)
        .child(
            div()
                .w_full()
                .text_xs()
                .text_center()
                .truncate()
                .child(name),
        )
        .on_click(cx.listener(move |this, event, _, cx| this.click_photo(index, event, cx)))
        .into_any_element()
}

/// Searches one folder after another, so that dropping the future stops it soon.
async fn find_photos(folder: PathBuf, cx: &AsyncApp) -> io::Result<FoundPhotos> {
    let list = |folder: PathBuf| cx.background_spawn(async move { folder::list(&folder) });
    let top = list(folder).await?;
    let mut found = FoundPhotos {
        photos: top.photos,
        ..FoundPhotos::default()
    };
    let mut pending = top.subfolders;
    while let Some(subfolder) = pending.pop() {
        match list(subfolder.clone()).await {
            Ok(listing) => {
                found.photos.extend(listing.photos);
                pending.extend(listing.subfolders);
            }
            Err(error) => {
                let reason = format!("{} ({error})", subfolder.display());
                found.unreadable_folders.push(reason);
            }
        }
    }
    Ok(cx
        .background_spawn(async move {
            found.photos.sort();
            found.unreadable_folders.sort();
            found
        })
        .await)
}

fn load_thumbnail(path: &Path) -> Result<Arc<RenderImage>, LoadError> {
    let preview = raw::load_preview(path, THUMBNAIL_SIZE)?;
    let mut pixels = DynamicImage::from(preview).into_rgba8();
    // GPUI reads the pixels as BGRA, although the type says RGBA.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

fn display_name(path: &Path) -> SharedString {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
        .into()
}

#[cfg(test)]
mod tests {
    use super::{Browser, Content, OpenPhoto, PARALLEL_LOADS, Thumbnail, rows_near_view};
    use gpui_kit::component::Root;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{
        AppContext as _, ElementId, Entity, Modifiers, Role, TestAppContext, VisualTestContext,
    };
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::Arc;

    struct TemporaryFolder(PathBuf);

    impl TemporaryFolder {
        fn new(name: &str, files: &[&str]) -> Self {
            let folder =
                std::env::temp_dir().join(format!("fastraw-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&folder).expect("the temporary directory is writable");
            for file in files {
                let path = folder.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, "not a photo").unwrap();
            }
            Self(folder)
        }

        fn id(&self, file: &str) -> ElementId {
            Arc::<Path>::from(self.0.join(file)).into()
        }
    }

    impl Drop for TemporaryFolder {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).expect("the temporary folder can be removed");
        }
    }

    fn open_browser(cx: &mut TestAppContext) -> (Entity<Browser>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            super::init(cx);
        });
        let browser = cx.new(Browser::new);
        let shown = browser.clone();
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(shown, window, cx));
        draw(cx);
        (browser, cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.render_frame(cx));
        }
    }

    fn open_folder(browser: &Entity<Browser>, folder: &Path, cx: &mut VisualTestContext) {
        browser.update(cx, |browser, cx| browser.open(folder.to_path_buf(), cx));
        draw(cx);
    }

    fn selected(cx: &mut VisualTestContext) -> Vec<String> {
        cx.update(|window, _| {
            window
                .find_all_by_role(Role::ListBoxOption)
                .iter()
                .filter(|photo| photo.selected() == Some(true))
                .map(|photo| photo.label().expect("a photo has a label").to_string())
                .collect()
        })
    }

    #[gpui_kit::test]
    fn the_dialog_opens_a_folder_with_its_subfolders(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new("nested", &["b.cr3", "notes.txt", "a/c.nef"]);
        let (_, cx) = open_browser(cx);
        cx.update(|window, cx| window.click("open-folder", cx));
        cx.simulate_path_prompt_response(|options| {
            assert!(options.directories && !options.files);
            Some(vec![folder.0.clone()])
        });
        draw(cx);

        cx.update(|window, _| {
            let summary = window.find("summary");
            assert!(summary.label().unwrap().starts_with("2 photos in "));
            assert_eq!(window.find(folder.id("a/c.nef")).label(), Some("c.nef"));
            assert_eq!(window.find(folder.id("b.cr3")).label(), Some("b.cr3"));
        });
    }

    #[gpui_kit::test]
    fn an_unreadable_photo_shows_why(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new("damaged", &["a.cr3"]);
        let (browser, cx) = open_browser(cx);
        open_folder(&browser, &folder.0, cx);

        browser.read_with(cx, |browser, _| {
            let Content::Open(grid) = &browser.content else {
                panic!("the folder is open");
            };
            let Some(Thumbnail::Failed(reason)) = grid.thumbnails.get(&0) else {
                panic!("text has no preview");
            };
            assert!(reason.contains("damaged"), "{reason}");
        });
    }

    #[gpui_kit::test]
    fn clicks_and_arrow_keys_select_photos(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new("select", &["a.cr3", "b.cr3", "c.cr3", "d.cr3"]);
        let (browser, cx) = open_browser(cx);
        open_folder(&browser, &folder.0, cx);

        cx.update(|window, cx| window.click(folder.id("a.cr3"), cx));
        assert_eq!(selected(cx), ["a.cr3"]);
        cx.update(|window, cx| {
            window.click_with_modifiers(folder.id("c.cr3"), Modifiers::shift(), cx);
        });
        assert_eq!(selected(cx), ["a.cr3", "b.cr3", "c.cr3"]);
        cx.update(|window, cx| {
            let modifiers = Modifiers::secondary_key(cx);
            window.click_with_modifiers(folder.id("b.cr3"), modifiers, cx);
            let summary = window.find("summary");
            assert!(summary.label().unwrap().ends_with(", 2 selected"));
        });
        assert_eq!(selected(cx), ["a.cr3", "c.cr3"]);

        cx.update(|window, cx| window.press("right", cx));
        assert_eq!(selected(cx), ["c.cr3"]);
        cx.update(|window, cx| window.press("left", cx));
        assert_eq!(selected(cx), ["b.cr3"]);
    }

    #[gpui_kit::test]
    fn arrow_keys_move_by_rows_and_scroll(cx: &mut TestAppContext) {
        let names: Vec<String> = (0..200).map(|index| format!("{index:03}.cr3")).collect();
        let files: Vec<&str> = names.iter().map(String::as_str).collect();
        let folder = TemporaryFolder::new("rows", &files);
        let (browser, cx) = open_browser(cx);
        open_folder(&browser, &folder.0, cx);

        cx.update(|window, cx| window.click(folder.id("000.cr3"), cx));
        for _ in 0..15 {
            cx.update(|window, cx| window.press("down", cx));
        }
        draw(cx);
        browser.read_with(cx, |browser, _| {
            let Content::Open(grid) = &browser.content else {
                panic!("the folder is open");
            };
            assert!(grid.columns() > 1);
            let current = 15 * grid.columns();
            assert_eq!(grid.selection.current(), Some(current));
            assert!(grid.thumbnails.contains_key(&current));
            assert!(!grid.thumbnails.contains_key(&0));
        });
    }

    #[gpui_kit::test]
    fn only_a_few_thumbnails_load_at_once(cx: &mut TestAppContext) {
        let names: Vec<String> = (0..50).map(|index| format!("{index:03}.cr3")).collect();
        let files: Vec<&str> = names.iter().map(String::as_str).collect();
        let folder = TemporaryFolder::new("many", &files);
        let (browser, cx) = open_browser(cx);
        open_folder(&browser, &folder.0, cx);

        browser.update(cx, |browser, cx| {
            let Content::Open(grid) = &mut browser.content else {
                panic!("the folder is open");
            };
            grid.thumbnails.clear();
            browser.load_thumbnails(cx);
            browser.load_thumbnails(cx);
            let Content::Open(grid) = &browser.content else {
                panic!("the folder is open");
            };
            assert_eq!(grid.thumbnails.len(), PARALLEL_LOADS);
        });
    }

    #[gpui_kit::test]
    fn double_click_and_enter_open_a_photo(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new("open", &["a.cr3", "b.cr3"]);
        let (browser, cx) = open_browser(cx);
        open_folder(&browser, &folder.0, cx);
        let opened = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let opened = opened.clone();
            cx.subscribe(&browser, move |_, OpenPhoto(path), _| {
                opened.borrow_mut().push(path.clone());
            })
        });

        cx.update(|window, cx| window.click(folder.id("a.cr3"), cx));
        assert!(opened.borrow().is_empty());
        cx.update(|window, cx| window.double_click(folder.id("b.cr3"), cx));
        assert_eq!(*opened.borrow(), [folder.0.join("b.cr3")]);
        cx.update(|window, cx| {
            window.press("left", cx);
            window.press("enter", cx);
        });
        assert_eq!(opened.borrow().last(), Some(&folder.0.join("a.cr3")));
    }

    #[gpui_kit::test]
    fn empty_and_missing_folders_say_so(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new("empty", &[]);
        let (browser, cx) = open_browser(cx);
        open_folder(&browser, &folder.0, cx);
        cx.update(|window, _| {
            assert!(
                window
                    .find("summary")
                    .label()
                    .unwrap()
                    .starts_with("0 photos")
            );
            assert!(window.try_find("photos").is_none());
        });

        open_folder(&browser, &folder.0.join("missing"), cx);
        cx.update(|window, _| {
            window.find("folder-error");
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn an_unreadable_subfolder_is_reported(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt as _;

        let folder = TemporaryFolder::new("locked", &["a.cr3", "locked/b.cr3"]);
        let locked = folder.0.join("locked");
        let set_mode = |mode| {
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set_mode(0o000);
        let (browser, cx) = open_browser(cx);
        open_folder(&browser, &folder.0, cx);
        set_mode(0o755);

        cx.update(|window, _| {
            window.find("unreadable-folders");
            window.find(folder.id("a.cr3"));
        });
    }

    #[gpui_kit::test]
    fn another_folder_replaces_one_that_is_still_listed(cx: &mut TestAppContext) {
        let first = TemporaryFolder::new("first", &["a.cr3"]);
        let second = TemporaryFolder::new("second", &["b.cr3"]);
        let (browser, cx) = open_browser(cx);
        browser.update(cx, |browser, cx| {
            browser.open(first.0.clone(), cx);
            browser.open(second.0.clone(), cx);
        });
        draw(cx);

        cx.update(|window, _| {
            window.find(second.id("b.cr3"));
            assert!(window.try_find(first.id("a.cr3")).is_none());
        });
    }

    #[test]
    fn rows_near_the_view_include_a_screen_on_each_side() {
        let height = 2.0 * super::ROW_HEIGHT;
        let top = rows_near_view(0.0, height, 100);
        assert_eq!((top.visible, top.nearby), (0..2, 0..4));
        let middle = rows_near_view(10.5 * super::ROW_HEIGHT, height, 100);
        assert_eq!((middle.visible, middle.nearby), (10..13, 8..15));
        let end = rows_near_view(98.0 * super::ROW_HEIGHT, height, 100);
        assert_eq!((end.visible, end.nearby), (98..100, 96..100));
    }
}
