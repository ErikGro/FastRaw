use std::path::{Path, PathBuf};

use gpui_kit::{Context, PathPromptOptions, SharedString, TaskExt as _};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    File,
    Folder,
}

/// Opens the system's dialog for one file or folder. `on_answer` gets the chosen path, or why the
/// dialog didn't open. It isn't called when the dialog is cancelled.
pub fn prompt_for_path<View: 'static>(
    kind: PathKind,
    cx: &mut Context<View>,
    on_answer: impl FnOnce(&mut View, Result<PathBuf, SharedString>, &mut Context<View>) + 'static,
) {
    let chosen_paths = cx.prompt_for_paths(PathPromptOptions {
        files: kind == PathKind::File,
        directories: kind == PathKind::Folder,
        multiple: false,
        prompt: None,
    });
    cx.spawn(async move |this, cx| {
        // The channel closes without an answer only when the app quits.
        let Ok(answer) = chosen_paths.await else {
            return Ok(());
        };
        let answer = match answer {
            Ok(paths) => match paths.and_then(|paths| paths.into_iter().next()) {
                Some(path) => Ok(path),
                None => return Ok(()),
            },
            Err(error) => {
                let dialog = match kind {
                    PathKind::File => "file",
                    PathKind::Folder => "folder",
                };
                Err(format!("The {dialog} dialog didn't open: {error}").into())
            }
        };
        this.update(cx, |this, cx| on_answer(this, answer, cx))
    })
    .detach_and_log_err(cx);
}

/// The last part of the path, or all of it if there is none, as for the root folder.
pub fn display_name(path: &Path) -> SharedString {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
        .into()
}
