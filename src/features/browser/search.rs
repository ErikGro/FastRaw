use std::io;
use std::path::PathBuf;

use gpui_kit::{AppContext as _, AsyncApp};

use crate::core::folder;

#[derive(Default)]
pub(super) struct FoundPhotos {
    pub(super) photos: Vec<PathBuf>,
    pub(super) unreadable_folders: Vec<String>,
}

/// Searches one folder after another, so that dropping the future stops it soon.
pub(super) async fn find_photos(folder: PathBuf, cx: &AsyncApp) -> io::Result<FoundPhotos> {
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
