use super::grid::PARALLEL_LOADS;
use super::layout::{DEFAULT_TILE_WIDTH, thumbnail_size};
use super::thumbnail::Thumbnail;
use super::{Browser, Content, OpenPhoto};
use crate::ui::zoom;
use gpui_kit::component::Root;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, ElementId, Entity, Modifiers, MouseButton, RenderImage, Role, TestAppContext,
    VisualTestContext, point, px, size,
};
use image::{Frame, RgbaImage};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

struct TemporaryFolder(PathBuf);

impl TemporaryFolder {
    fn new(name: &str, files: &[&str]) -> Self {
        let folder = std::env::temp_dir().join(format!("fastraw-{}-{name}", std::process::id()));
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
        assert!(grid.columns > 1);
        let current = 15 * grid.columns;
        assert_eq!(grid.selection.current(), Some(current));
        assert!(grid.thumbnails.contains_key(&current));
        assert!(!grid.thumbnails.contains_key(&0));
    });
}

#[gpui_kit::test]
fn full_rows_fill_the_width(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..50).map(|index| format!("{index:03}.cr3")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let folder = TemporaryFolder::new("width", &files);
    let (browser, cx) = open_browser(cx);
    open_folder(&browser, &folder.0, cx);

    for width in [300., 513., 719., 721., 1000., 1777.] {
        cx.simulate_resize(size(px(width), px(600.)));
        draw(cx);
        let (columns, list) = browser.read_with(cx, |browser, _| {
            let Content::Open(grid) = &browser.content else {
                panic!("the folder is open");
            };
            (grid.columns, grid.scroll_handle.bounds())
        });
        cx.update(|window, _| {
            assert_eq!(list.right(), window.viewport_size().width);
            let first = window.find(folder.id(&names[0])).bounds();
            let last = window.find(folder.id(&names[columns - 1])).bounds();
            let next = window.find(folder.id(&names[columns])).bounds();
            assert!((first.left() - list.left()).abs() <= px(1.), "{width}");
            assert!((last.right() - list.right()).abs() <= px(1.), "{width}");
            assert!(first.size.width <= px(DEFAULT_TILE_WIDTH * 1.5), "{width}");
            assert_eq!(last.top(), first.top());
            assert_eq!(next.top(), first.bottom());
        });
    }
}

#[gpui_kit::test]
fn resizing_keeps_the_first_photo_in_the_top_row(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..900).map(|index| format!("{index:03}.cr3")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let folder = TemporaryFolder::new("resize", &files);
    let (browser, cx) = open_browser(cx);
    cx.simulate_resize(size(px(700.), px(600.)));
    open_folder(&browser, &folder.0, cx);
    // Three columns, so row 100 starts with photo 300.
    browser.update(cx, |browser, cx| {
        let Content::Open(grid) = &browser.content else {
            panic!("the folder is open");
        };
        assert_eq!(grid.columns, 3);
        let offset = point(px(0.), -grid.row_height * 100.25);
        grid.scroll_handle.set_offset(offset);
        cx.notify();
    });
    draw(cx);

    for width in [690., 610., 1000., 1400.] {
        cx.simulate_resize(size(px(width), px(600.)));
        draw(cx);
        let list = browser.read_with(cx, |browser, _| {
            let Content::Open(grid) = &browser.content else {
                panic!("the folder is open");
            };
            grid.scroll_handle.bounds()
        });
        cx.update(|window, _| {
            let photo = window.find(folder.id("300.cr3")).bounds();
            assert!(photo.top() <= list.top(), "{width}");
            assert!(photo.bottom() > list.top(), "{width}");
        });
    }
}

/// Clicks the tile size slider, from 0.0 at the left end to 1.0 at the right end.
fn set_tile_size(browser: &Entity<Browser>, position: f32, cx: &mut VisualTestContext) {
    let slider = browser.read_with(cx, |browser, _| ("slider", browser.tile_width.entity_id()));
    cx.update(|window, cx| {
        let bounds = window.find(slider).bounds();
        let target = point(bounds.size.width * position, bounds.size.height / 2.);
        window.click_at(slider, target, cx);
    });
    draw(cx);
}

fn columns_in_view(browser: &Entity<Browser>, cx: &mut VisualTestContext) -> usize {
    browser.read_with(cx, |browser, _| {
        let Content::Open(grid) = &browser.content else {
            panic!("the folder is open");
        };
        grid.columns
    })
}

#[gpui_kit::test]
fn the_slider_changes_the_tile_size_for_every_folder(cx: &mut TestAppContext) {
    let first = TemporaryFolder::new("size-first", &["a.cr3"]);
    let second = TemporaryFolder::new("size-second", &["b.cr3"]);
    let (browser, cx) = open_browser(cx);
    cx.simulate_resize(size(px(1200.), px(600.)));
    open_folder(&browser, &first.0, cx);
    assert_eq!(columns_in_view(&browser, cx), 5);

    set_tile_size(&browser, 0.99, cx);
    assert_eq!(columns_in_view(&browser, cx), 3);
    set_tile_size(&browser, 0.01, cx);
    assert_eq!(columns_in_view(&browser, cx), 10);

    open_folder(&browser, &second.0, cx);
    assert_eq!(columns_in_view(&browser, cx), 10);
}

#[gpui_kit::test]
fn the_slider_moves_without_steps_while_whole_tiles_fill_the_row(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..50).map(|index| format!("{index:03}.cr3")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let folder = TemporaryFolder::new("drag", &files);
    let (browser, cx) = open_browser(cx);
    cx.simulate_resize(size(px(1200.), px(600.)));
    open_folder(&browser, &folder.0, cx);
    let slider = browser.read_with(cx, |browser, _| ("slider", browser.tile_width.entity_id()));
    let track = cx.update(|window, _| window.find(slider).bounds());
    // Returns the number of columns and the width of a tile.
    let check_row = |cx: &mut VisualTestContext| {
        let columns = columns_in_view(&browser, cx);
        cx.update(|window, _| {
            let first = window.find(folder.id(&names[0])).bounds();
            let last = window.find(folder.id(&names[columns - 1])).bounds();
            let next = window.find(folder.id(&names[columns])).bounds();
            assert!(first.left().abs() <= px(1.));
            assert!((last.right() - window.viewport_size().width).abs() <= px(1.));
            assert_eq!(last.top(), first.top());
            assert_eq!(next.top(), first.bottom());
            (columns, first.size.width)
        })
    };

    let start = point(track.left() + px(10.), track.center().y);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    let mut chosen_widths = Vec::new();
    let mut rows = Vec::new();
    for moved in 3..=120 {
        let position = start + point(px(moved as f32), px(0.));
        cx.simulate_mouse_move(position, MouseButton::Left, Modifiers::default());
        draw(cx);
        chosen_widths
            .push(browser.read_with(cx, |browser, cx| browser.tile_width.read(cx).value().end()));
        rows.push(check_row(cx));
    }
    assert!(chosen_widths.is_sorted_by(|before, after| before < after));
    assert!(rows.is_sorted_by(|before, after| before.0 >= after.0));
    assert_ne!(rows.first(), rows.last());

    let end = start + point(px(120.), px(0.));
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    draw(cx);
    assert_eq!(Some(&check_row(cx)), rows.last());
}

#[gpui_kit::test]
fn zoomed_tiles_fill_the_row_and_keep_the_place(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..900).map(|index| format!("{index:03}.cr3")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let folder = TemporaryFolder::new("zoom", &files);
    let (browser, cx) = open_browser(cx);
    cx.update(|_, cx| zoom::init(cx));
    cx.simulate_resize(size(px(1200.), px(600.)));
    open_folder(&browser, &folder.0, cx);
    // Five columns, so row 40 starts with photo 200.
    assert_eq!(columns_in_view(&browser, cx), 5);
    browser.update(cx, |browser, cx| {
        let Content::Open(grid) = &browser.content else {
            panic!("the folder is open");
        };
        let offset = point(px(0.), -grid.row_height * 40.);
        grid.scroll_handle.set_offset(offset);
        cx.notify();
    });
    draw(cx);

    for (key, times, expected_columns) in [
        ("secondary-+", 3, 3),
        ("secondary--", 8, 10),
        ("secondary-0", 1, 5),
    ] {
        for _ in 0..times {
            cx.update(|window, cx| window.press(key, cx));
            draw(cx);
        }
        let columns = columns_in_view(&browser, cx);
        assert_eq!(columns, expected_columns);
        let list = browser.read_with(cx, |browser, _| {
            let Content::Open(grid) = &browser.content else {
                panic!("the folder is open");
            };
            grid.scroll_handle.bounds()
        });
        let first = 200 / columns * columns;
        cx.update(|window, _| {
            let kept = window.find(folder.id("200.cr3")).bounds();
            let first = window.find(folder.id(&names[first])).bounds();
            let last = window.find(folder.id(&names[200 / columns * columns + columns - 1]));
            assert!((kept.top() - list.top()).abs() <= px(1.), "{key}");
            assert!((first.left() - list.left()).abs() <= px(1.), "{key}");
            assert!(
                (last.bounds().right() - list.right()).abs() <= px(1.),
                "{key}"
            );
        });
    }
}

#[gpui_kit::test]
fn changing_the_tile_size_back_and_forth_keeps_the_place(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..900).map(|index| format!("{index:03}.cr3")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let folder = TemporaryFolder::new("place", &files);
    let (browser, cx) = open_browser(cx);
    cx.simulate_resize(size(px(1200.), px(600.)));
    open_folder(&browser, &folder.0, cx);
    let scroll_offset = |cx: &mut VisualTestContext| {
        browser.read_with(cx, |browser, _| {
            let Content::Open(grid) = &browser.content else {
                panic!("the folder is open");
            };
            grid.scroll_handle.offset().y
        })
    };
    browser.update(cx, |browser, cx| {
        let Content::Open(grid) = &browser.content else {
            panic!("the folder is open");
        };
        let offset = point(px(0.), -grid.row_height * 41.);
        grid.scroll_handle.set_offset(offset);
        cx.notify();
    });
    draw(cx);
    let before = scroll_offset(cx);

    for position in [0.6, 0.1, 0.3, 0.05, 0.9, 0.2] {
        set_tile_size(&browser, position, cx);
    }
    set_tile_size(&browser, (DEFAULT_TILE_WIDTH - 120.) / 340., cx);
    assert_eq!(columns_in_view(&browser, cx), 5);
    assert!((scroll_offset(cx) - before).abs() < px(1.));
}

#[gpui_kit::test]
fn thumbnails_of_another_size_load_again(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new("another-size", &["a.cr3", "b.cr3", "c.cr3"]);
    let (browser, cx) = open_browser(cx);
    open_folder(&browser, &folder.0, cx);
    browser.update(cx, |browser, _| {
        let Content::Open(grid) = &mut browser.content else {
            panic!("the folder is open");
        };
        let ready = |size| {
            let image = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(1, 1))]));
            Thumbnail::Ready { image, size }
        };
        let needed = thumbnail_size(grid.image_width);
        grid.thumbnails.insert(0, ready(needed / 2));
        grid.thumbnails.insert(1, ready(needed));
        grid.thumbnails.insert(2, ready(needed * 2));
        assert_eq!(grid.plan_loading(), [0, 2]);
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
