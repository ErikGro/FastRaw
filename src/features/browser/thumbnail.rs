use std::path::Path;
use std::sync::Arc;

use gpui_kit::{RenderImage, SharedString, Task};
use image::{DynamicImage, Frame};

use crate::core::raw::{self, LoadError};

pub(super) enum Thumbnail {
    Loading {
        /// The one of another size, shown until this one is there.
        previous: Option<Arc<RenderImage>>,
        _load: Task<()>,
    },
    Ready {
        image: Arc<RenderImage>,
        /// One of `layout::THUMBNAIL_SIZES`. The image is smaller if the camera's preview is.
        size: usize,
    },
    Failed(SharedString),
}

impl Thumbnail {
    pub(super) fn image(&self) -> Option<&Arc<RenderImage>> {
        match self {
            Self::Loading { previous, .. } => previous.as_ref(),
            Self::Ready { image, .. } => Some(image),
            Self::Failed(_) => None,
        }
    }
}

pub(super) fn load_thumbnail(path: &Path, size: usize) -> Result<Arc<RenderImage>, LoadError> {
    let preview = raw::load_preview(path, size)?;
    let mut pixels = DynamicImage::from(preview).into_rgba8();
    // GPUI reads the pixels as BGRA, although the type says RGBA.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}
