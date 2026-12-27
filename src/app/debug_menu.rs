use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use gpui_kit::{Action, Menu, MenuItem, NoAction};

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = fastraw, no_json)]
pub struct OpenDemo {
    pub path: PathBuf,
}

/// The files that `samples/fetch.sh` has downloaded.
pub fn sample_files() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/raw");
    let entries = match directory.read_dir() {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Vec::new(),
        Err(error) => panic!("{} can't be read: {error}", directory.display()),
    };
    let mut files: Vec<PathBuf> = entries
        .map(|entry| entry.expect("the folder can be listed").path())
        .filter(|path| is_finished_download(path))
        .collect();
    files.sort();
    files
}

fn is_finished_download(path: &Path) -> bool {
    let is_hidden = file_name(path).starts_with('.');
    let is_partial = path
        .extension()
        .is_some_and(|extension| extension == "part");
    !is_hidden && !is_partial
}

pub fn debug_menu(sample_files: Vec<PathBuf>) -> Menu {
    let mut demos: Vec<MenuItem> = sample_files
        .into_iter()
        .map(|path| MenuItem::action(file_name(&path), OpenDemo { path }))
        .collect();
    if demos.is_empty() {
        demos.push(MenuItem::action("Run samples/fetch.sh first", NoAction).disabled(true));
    }
    Menu::new("Debug").items([
        MenuItem::submenu(Menu::new("Open demo").items(demos)),
        #[cfg(feature = "performance")]
        MenuItem::action("Performance", crate::features::performance::OpenPerformance),
    ])
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .expect("a listed file has a name")
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::{OpenDemo, debug_menu, is_finished_download};
    use gpui_kit::{Menu, MenuItem};
    use std::path::{Path, PathBuf};

    fn demos(menu: Menu) -> Vec<MenuItem> {
        match menu.items.into_iter().next() {
            Some(MenuItem::Submenu(submenu)) => submenu.items,
            _ => panic!("the menu starts with the demos"),
        }
    }

    #[test]
    fn each_file_opens_from_its_own_entry() {
        let files = ["raw/a.cr3", "raw/b.nef"].map(PathBuf::from);
        let demos = demos(debug_menu(files.to_vec()));

        assert_eq!(demos.len(), 2);
        for ((demo, path), expected_name) in demos.iter().zip(files).zip(["a.cr3", "b.nef"]) {
            let MenuItem::Action { name, action, .. } = demo else {
                panic!("a demo is an action");
            };
            assert_eq!(name, expected_name);
            assert!(action.partial_eq(&OpenDemo { path }));
        }
    }

    #[test]
    fn without_files_the_menu_says_how_to_get_them() {
        let demos = demos(debug_menu(Vec::new()));

        assert!(matches!(
            demos.as_slice(),
            [MenuItem::Action { disabled: true, .. }]
        ));
    }

    #[test]
    fn hidden_and_partial_files_are_left_out() {
        assert!(is_finished_download(Path::new("raw/a.cr3")));
        assert!(!is_finished_download(Path::new("raw/.DS_Store")));
        assert!(!is_finished_download(Path::new("raw/a.cr3.part")));
    }
}
