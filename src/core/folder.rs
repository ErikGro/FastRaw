use std::io;
use std::path::{Path, PathBuf};

use rawler::decoders::supported_extensions;

#[derive(Debug, Default, PartialEq)]
pub struct Listing {
    pub photos: Vec<PathBuf>,
    pub subfolders: Vec<PathBuf>,
}

/// The raw photos and subfolders directly inside `folder`, in no particular order. Hidden entries
/// and symbolic links are left out.
pub fn list(folder: &Path) -> io::Result<Listing> {
    let mut listing = Listing::default();
    for entry in folder.read_dir()? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let file_type = entry.file_type()?;
        let path = entry.path();
        if file_type.is_dir() {
            listing.subfolders.push(path);
        } else if file_type.is_file() && is_raw(&path) {
            listing.photos.push(path);
        }
    }
    Ok(listing)
}

fn is_raw(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        supported_extensions()
            .iter()
            .any(|supported| extension.eq_ignore_ascii_case(supported))
    })
}

#[cfg(test)]
mod tests {
    use super::{Listing, list};
    use std::io::ErrorKind;

    #[test]
    fn only_visible_raw_files_and_folders_are_listed() {
        let folder = std::env::temp_dir().join(format!("fastraw-{}-list", std::process::id()));
        std::fs::create_dir_all(folder.join("100CANON")).unwrap();
        std::fs::create_dir_all(folder.join(".Trashes")).unwrap();
        for name in ["a.CR3", "b.nef", "b.jpg", "._a.CR3", "no_extension"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&folder, folder.join("loop")).unwrap();

        let mut listing = list(&folder).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        listing.photos.sort();
        assert_eq!(
            listing,
            Listing {
                photos: vec![folder.join("a.CR3"), folder.join("b.nef")],
                subfolders: vec![folder.join("100CANON")],
            }
        );
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let error = list("does-not-exist".as_ref()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound);
    }
}
