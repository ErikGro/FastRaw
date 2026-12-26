use std::ops::Range;

/// What the slider offers, before zooming. The tiles take the closest width that fills the row.
pub(super) const TILE_WIDTH_LIMITS: Range<f32> = 120.0..460.0;
pub(super) const DEFAULT_TILE_WIDTH: f32 = 240.0;
/// The padding on both sides of a tile.
const TILE_PADDING: f32 = 16.0;
/// The border on both sides of a tile, which doesn't follow the zoom.
const TILE_BORDER: f32 = 4.0;
/// The space below the image, including the gap.
const NAME_HEIGHT: f32 = 24.0;
/// Height by width.
const IMAGE_PROPORTION: f32 = 5.0 / 6.0;
/// In pixels. A few fixed sizes, so that a small move of the slider doesn't load everything again.
const THUMBNAIL_SIZES: [usize; 4] = [220, 440, 880, 1760];

/// Enough for an image of this width on a screen with two pixels per point.
pub(super) fn thumbnail_size(image_width: f32) -> usize {
    let pixels = (image_width * 2.0) as usize;
    let largest = THUMBNAIL_SIZES[THUMBNAIL_SIZES.len() - 1];
    THUMBNAIL_SIZES
        .into_iter()
        .find(|size| *size >= pixels)
        .unwrap_or(largest)
}

pub(super) fn image_width(tile_width: f32, zoom: f32) -> f32 {
    tile_width - TILE_PADDING * zoom - TILE_BORDER
}

pub(super) fn row_height(tile_width: f32, zoom: f32) -> f32 {
    image_width(tile_width, zoom) * IMAGE_PROPORTION
        + (TILE_PADDING + NAME_HEIGHT) * zoom
        + TILE_BORDER
}

pub(super) struct RowsNearView {
    pub(super) visible: Range<usize>,
    /// The visible rows and one more screen on each side.
    pub(super) nearby: Range<usize>,
}

pub(super) fn rows_near_view(
    scroll_top: f32,
    viewport_height: f32,
    row_height: f32,
    row_count: usize,
) -> RowsNearView {
    let rows_between = |top: f32, bottom: f32| {
        let first = (top.max(0.0) / row_height) as usize;
        let end = (bottom.max(0.0) / row_height).ceil() as usize;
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

#[cfg(test)]
mod tests {
    use super::{
        DEFAULT_TILE_WIDTH, TILE_WIDTH_LIMITS, image_width, rows_near_view, thumbnail_size,
    };

    #[test]
    fn thumbnails_have_enough_pixels_for_every_tile_size() {
        assert_eq!(
            thumbnail_size(image_width(TILE_WIDTH_LIMITS.start, 1.0)),
            220
        );
        assert_eq!(thumbnail_size(110.0), 220);
        assert_eq!(thumbnail_size(111.0), 440);
        assert_eq!(thumbnail_size(image_width(DEFAULT_TILE_WIDTH, 1.0)), 440);
        assert_eq!(thumbnail_size(image_width(TILE_WIDTH_LIMITS.end, 1.0)), 880);
        assert_eq!(thumbnail_size(700.0), 1760);
        assert_eq!(thumbnail_size(2000.0), 1760);
    }

    #[test]
    fn rows_near_the_view_include_a_screen_on_each_side() {
        let row_height = 200.0;
        let height = 2.0 * row_height;
        let top = rows_near_view(0.0, height, row_height, 100);
        assert_eq!((top.visible, top.nearby), (0..2, 0..4));
        let middle = rows_near_view(10.5 * row_height, height, row_height, 100);
        assert_eq!((middle.visible, middle.nearby), (10..13, 8..15));
        let end = rows_near_view(98.0 * row_height, height, row_height, 100);
        assert_eq!((end.visible, end.nearby), (98..100, 96..100));
    }
}
