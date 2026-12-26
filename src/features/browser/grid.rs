use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::{Pixels, SharedString, Size, Window, px};

use super::layout::{DEFAULT_TILE_WIDTH, image_width, row_height, rows_near_view, thumbnail_size};
use super::search::FoundPhotos;
use super::selection::Selection;
use super::thumbnail::Thumbnail;

/// Some cameras embed previews of over 100 MB once decoded, so more at a time cost much memory.
pub(super) const PARALLEL_LOADS: usize = 4;

pub(super) struct Grid {
    pub(super) folder_name: SharedString,
    pub(super) photos: Vec<PathBuf>,
    pub(super) unreadable_folders: Vec<String>,
    pub(super) selection: Selection,
    /// By index in `photos`. Only those near the view are kept.
    pub(super) thumbnails: HashMap<usize, Thumbnail>,
    /// The space for the rows when they were drawn last.
    viewport: Size<Pixels>,
    pub(super) columns: usize,
    pub(super) row_height: Pixels,
    pub(super) image_width: f32,
    anchor: Option<Anchor>,
    pub(super) scroll_handle: VirtualListScrollHandle,
}

/// The photo that stays in the top row while the tiles change their size, until someone scrolls.
/// Taking the first visible photo each time instead would slowly drift towards the start.
struct Anchor {
    photo: usize,
    offset: Pixels,
}

impl Grid {
    pub(super) fn new(folder_name: SharedString, found: FoundPhotos) -> Self {
        Self {
            folder_name,
            photos: found.photos,
            unreadable_folders: found.unreadable_folders,
            selection: Selection::default(),
            thumbnails: HashMap::new(),
            viewport: Size::default(),
            columns: 1,
            row_height: px(row_height(DEFAULT_TILE_WIDTH, 1.0)),
            image_width: image_width(DEFAULT_TILE_WIDTH, 1.0),
            anchor: None,
            scroll_handle: VirtualListScrollHandle::new(),
        }
    }

    /// Adapts the tiles to the space and returns whether their arrangement changed.
    pub(super) fn fit(
        &mut self,
        viewport: Size<Pixels>,
        chosen_width: f32,
        zoom: f32,
        window: &Window,
    ) -> bool {
        self.viewport = viewport;
        let width = f32::from(viewport.width);
        let columns = ((width / (chosen_width * zoom)).round() as usize).max(1);
        let tile_width = width / columns as f32;
        self.image_width = image_width(tile_width, zoom);
        // The list snaps its rows too. Without it, the difference adds up over many rows.
        let row_height = window.pixel_snap(px(row_height(tile_width, zoom)));
        if columns == self.columns && row_height == self.row_height {
            return false;
        }
        let mut offset = self.scroll_handle.offset();
        let rows_above = -offset.y / self.row_height;
        let photo = match &self.anchor {
            Some(anchor) if anchor.offset == offset.y => anchor.photo,
            _ => rows_above as usize * self.columns,
        };
        offset.y = -row_height * ((photo / columns) as f32 + rows_above.fract());
        self.scroll_handle.set_offset(offset);
        self.anchor = Some(Anchor {
            photo,
            offset: offset.y,
        });
        self.columns = columns;
        self.row_height = row_height;
        true
    }

    pub(super) fn row_count(&self) -> usize {
        self.photos.len().div_ceil(self.columns)
    }

    pub(super) fn photos_in_rows(&self, rows: Range<usize>) -> Range<usize> {
        let first = rows.start * self.columns;
        let end = rows.end * self.columns;
        first.min(self.photos.len())..end.min(self.photos.len())
    }

    /// Forgets the thumbnails far from the view and returns the photos to load next.
    pub(super) fn plan_loading(&mut self) -> Vec<usize> {
        let rows = rows_near_view(
            -f32::from(self.scroll_handle.offset().y),
            f32::from(self.viewport.height),
            f32::from(self.row_height),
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
        let size_needed = thumbnail_size(self.image_width);
        visible
            .clone()
            .chain(visible.end..nearby.end)
            .chain(nearby.start..visible.start)
            .filter(|index| match self.thumbnails.get(index) {
                None => true,
                // Drawing a much larger image looks jagged.
                Some(Thumbnail::Ready { size, .. }) => *size != size_needed,
                Some(Thumbnail::Loading { .. } | Thumbnail::Failed(_)) => false,
            })
            .take(PARALLEL_LOADS.saturating_sub(loading))
            .collect()
    }

    pub(super) fn summary(&self) -> String {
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
