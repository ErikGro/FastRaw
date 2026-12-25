use std::fmt;
use std::panic::catch_unwind;
use std::path::Path;

use image::{DynamicImage, RgbImage};
use rawler::decoders::RawDecodeParams;
use rawler::imgop::color::OutputSpace;
use rawler::imgop::render::{ProcessingStep, RenderOptions, StepSet, render};
use rawler::rawsource::RawSource;
use rawler::{Orientation, RawImage, RawlerError};
use rayon::prelude::*;

use crate::develop::fit_within;

/// A demosaiced, white balanced and upright photo in linear ProPhoto RGB. White is 1.0, and values
/// outside of 0.0 to 1.0 are kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    pub width: usize,
    pub height: usize,
    /// Interleaved red, green and blue, row by row.
    pub samples: Vec<f32>,
}

impl Photo {
    pub const COLOR_SPACE: OutputSpace = OutputSpace::ProPhotoRgb;

    pub fn pixels(&self) -> &[[f32; 3]] {
        self.samples.as_chunks().0
    }
}

#[derive(Debug)]
pub enum LoadError {
    Read(std::io::Error),
    Decode(RawlerError),
    NotColor,
    NoPreview,
    DecoderPanicked,
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(error) => write!(formatter, "The file can't be read: {error}"),
            Self::Decode(RawlerError::Unsupported { model, .. }) if model.is_empty() => {
                write!(
                    formatter,
                    "The file is damaged or not from a supported camera"
                )
            }
            Self::Decode(RawlerError::Unsupported {
                what, make, model, ..
            }) => write!(formatter, "{make} {model} is not supported: {what}"),
            Self::Decode(error) => write!(formatter, "The file can't be decoded: {error}"),
            Self::NotColor => write!(formatter, "Monochrome photos are not supported"),
            Self::NoPreview => write!(formatter, "The file has no preview"),
            Self::DecoderPanicked => {
                write!(formatter, "The decoder crashed, the file may be damaged")
            }
        }
    }
}

impl std::error::Error for LoadError {}

pub fn load(path: &Path) -> Result<Photo, LoadError> {
    let source = RawSource::new(path).map_err(LoadError::Read)?;
    let raw_image =
        rawler::decode(&source, &RawDecodeParams::default()).map_err(LoadError::Decode)?;
    // Unlike `decode`, `render` doesn't catch the panics that a malformed file can cause.
    catch_unwind(|| photo_from_raw_image(raw_image)).map_err(|_| LoadError::DecoderPanicked)?
}

fn photo_from_raw_image(raw_image: RawImage) -> Result<Photo, LoadError> {
    let orientation = raw_image.orientation.unwrap_or(Orientation::Normal);
    let options = RenderOptions {
        steps: scene_linear_steps(),
        color_space: Photo::COLOR_SPACE,
        ..RenderOptions::default()
    };
    let rendered = render(raw_image, &options).map_err(LoadError::Decode)?;
    if rendered.channels != 3 {
        return Err(LoadError::NotColor);
    }
    Ok(orient(
        Photo {
            width: rendered.width,
            height: rendered.height,
            samples: rendered.data,
        },
        orientation,
    ))
}

/// The image that the camera embedded in the file, upright and at most `longest_side` pixels wide
/// and high.
#[cfg_attr(not(test), expect(dead_code, reason = "the Browse screen will use it"))]
pub fn load_preview(path: &Path, longest_side: usize) -> Result<RgbImage, LoadError> {
    // Unlike `new`, `new_lazy` doesn't read the whole file, which would be slow on a memory card.
    let source = RawSource::new_lazy(path).map_err(LoadError::Read)?;
    let (preview, orientation) =
        catch_unwind(|| embedded_preview(&source)).map_err(|_| LoadError::DecoderPanicked)??;
    Ok(upright_thumbnail(&preview, orientation, longest_side))
}

/// The preview as it is stored, and how it has to be turned.
fn embedded_preview(
    source: &RawSource,
) -> Result<(DynamicImage, image::metadata::Orientation), LoadError> {
    let parameters = RawDecodeParams::default();
    let decoder = rawler::get_decoder(source).map_err(LoadError::Decode)?;
    let preview = decoder
        .preview_image(source, &parameters)
        .map_err(LoadError::Decode)?
        .ok_or(LoadError::NoPreview)?;
    let metadata = decoder
        .raw_metadata(source, &parameters)
        .map_err(LoadError::Decode)?;
    let orientation = metadata
        .exif
        .orientation
        .and_then(|value| u8::try_from(value).ok())
        .and_then(image::metadata::Orientation::from_exif)
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    Ok((preview, orientation))
}

fn upright_thumbnail(
    image: &DynamicImage,
    orientation: image::metadata::Orientation,
    longest_side: usize,
) -> RgbImage {
    let (width, height) = fit_within(
        (image.width() as usize, image.height() as usize),
        (longest_side, longest_side),
    );
    let mut thumbnail = image.thumbnail_exact(width as u32, height as u32);
    thumbnail.apply_orientation(orientation);
    thumbnail.into_rgb8()
}

/// Everything that turns sensor data into a photo, without the steps that decide how it looks.
fn scene_linear_steps() -> StepSet {
    StepSet::all()
        .without(ProcessingStep::ProfileRender)
        .without(ProcessingStep::ToneCurve)
        .without(ProcessingStep::Denoise)
        .without(ProcessingStep::Sharpen)
        .without(ProcessingStep::TransferFunction)
}

fn orient(photo: Photo, orientation: Orientation) -> Photo {
    if orientation == Orientation::Normal {
        return photo;
    }
    let (transpose, flip_horizontal, flip_vertical) = orientation.to_flips();
    let (width, height) = if transpose {
        (photo.height, photo.width)
    } else {
        (photo.width, photo.height)
    };
    let source = photo.pixels();
    let mut samples = vec![0.0; photo.samples.len()];
    samples
        .par_chunks_mut(width * 3)
        .enumerate()
        .for_each(|(row, output)| {
            for (column, pixel) in output.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let (x, y) = if transpose {
                    (row, column)
                } else {
                    (column, row)
                };
                let x = if flip_horizontal {
                    photo.width - 1 - x
                } else {
                    x
                };
                let y = if flip_vertical {
                    photo.height - 1 - y
                } else {
                    y
                };
                *pixel = source[y * photo.width + x];
            }
        });
    Photo {
        width,
        height,
        samples,
    }
}

#[cfg(test)]
mod tests {
    use super::{LoadError, Photo, load, load_preview, orient, upright_thumbnail};
    use image::{DynamicImage, Rgb, RgbImage};
    use rawler::Orientation;
    use std::path::PathBuf;

    /// Pixels are numbered 0, 1, 2 in the first row and 3, 4, 5 in the second.
    fn numbered_photo() -> Photo {
        Photo {
            width: 3,
            height: 2,
            samples: (0..6).flat_map(|number| [number as f32; 3]).collect(),
        }
    }

    fn numbers(photo: &Photo) -> Vec<f32> {
        photo.pixels().iter().map(|pixel| pixel[0]).collect()
    }

    fn write_temporary_file(name: &str, content: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("fastraw-{}-{name}", std::process::id()));
        std::fs::write(&path, content).expect("the temporary directory is writable");
        path
    }

    #[test]
    fn rotating_right_moves_the_bottom_left_pixel_to_the_top_left() {
        let rotated = orient(numbered_photo(), Orientation::Rotate90);
        assert_eq!((rotated.width, rotated.height), (2, 3));
        assert_eq!(numbers(&rotated), [3.0, 0.0, 4.0, 1.0, 5.0, 2.0]);
    }

    #[test]
    fn rotating_left_moves_the_top_right_pixel_to_the_top_left() {
        let rotated = orient(numbered_photo(), Orientation::Rotate270);
        assert_eq!((rotated.width, rotated.height), (2, 3));
        assert_eq!(numbers(&rotated), [2.0, 5.0, 1.0, 4.0, 0.0, 3.0]);
    }

    #[test]
    fn turning_upside_down_reverses_the_pixels() {
        let rotated = orient(numbered_photo(), Orientation::Rotate180);
        assert_eq!((rotated.width, rotated.height), (3, 2));
        assert_eq!(numbers(&rotated), [5.0, 4.0, 3.0, 2.0, 1.0, 0.0]);
    }

    #[test]
    fn a_thumbnail_fits_the_longest_side_but_is_never_enlarged() {
        let image = DynamicImage::ImageRgb8(RgbImage::new(300, 200));
        let size = |longest_side| {
            upright_thumbnail(
                &image,
                image::metadata::Orientation::NoTransforms,
                longest_side,
            )
            .dimensions()
        };
        assert_eq!(size(30), (30, 20));
        assert_eq!(size(1000), (300, 200));
    }

    #[test]
    fn a_thumbnail_is_turned_upright() {
        let mut image = RgbImage::new(300, 200);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            let is_bottom_left = x < 150 && y >= 100;
            *pixel = Rgb([if is_bottom_left { 255 } else { 0 }; 3]);
        }
        let thumbnail = upright_thumbnail(
            &DynamicImage::ImageRgb8(image),
            image::metadata::Orientation::Rotate90,
            30,
        );
        assert_eq!(thumbnail.dimensions(), (20, 30));
        assert_eq!(thumbnail.get_pixel(0, 0), &Rgb([255; 3]));
        for (x, y) in [(19, 0), (0, 29), (19, 29)] {
            assert_eq!(thumbnail.get_pixel(x, y), &Rgb([0; 3]));
        }
    }

    #[test]
    fn a_missing_file_is_a_read_error() {
        let path = "does-not-exist.cr3".as_ref();
        for error in [
            load(path).unwrap_err(),
            load_preview(path, 100).unwrap_err(),
        ] {
            assert!(matches!(error, LoadError::Read(_)), "{error:?}");
        }
    }

    #[test]
    fn a_file_that_is_not_raw_is_a_decode_error() {
        let path = write_temporary_file("text.cr3", b"not a photo");
        let errors = [load(&path).err(), load_preview(&path, 100).err()];
        std::fs::remove_file(&path).unwrap();
        for error in errors {
            let error = error.expect("text can't be decoded");
            assert!(matches!(error, LoadError::Decode(_)), "{error:?}");
            assert_eq!(
                error.to_string(),
                "The file is damaged or not from a supported camera"
            );
        }
    }

    #[test]
    fn a_file_that_ends_after_its_header_is_a_decode_error() {
        let path = write_temporary_file("truncated.arw", b"II*\0\x08\0\0\0\x05\0");
        let errors = [load(&path).err(), load_preview(&path, 100).err()];
        std::fs::remove_file(&path).unwrap();
        for error in errors {
            let error = error.expect("a header alone can't be decoded");
            assert!(matches!(error, LoadError::Decode(_)), "{error:?}");
        }
    }
}
