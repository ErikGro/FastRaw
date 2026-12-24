use std::fmt;
use std::panic::catch_unwind;
use std::path::Path;

use rawler::decoders::RawDecodeParams;
use rawler::imgop::color::OutputSpace;
use rawler::imgop::render::{ProcessingStep, RenderOptions, StepSet, render};
use rawler::rawsource::RawSource;
use rawler::{Orientation, RawImage, RawlerError};
use rayon::prelude::*;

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
    use super::{LoadError, Photo, load, orient};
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
    fn a_missing_file_is_a_read_error() {
        let error = load("does-not-exist.cr3".as_ref()).unwrap_err();
        assert!(matches!(error, LoadError::Read(_)), "{error:?}");
    }

    #[test]
    fn a_file_that_is_not_raw_is_a_decode_error() {
        let path = write_temporary_file("text.cr3", b"not a photo");
        let result = load(&path);
        std::fs::remove_file(&path).unwrap();
        let error = result.unwrap_err();
        assert!(matches!(error, LoadError::Decode(_)), "{error:?}");
        assert_eq!(
            error.to_string(),
            "The file is damaged or not from a supported camera"
        );
    }

    #[test]
    fn a_file_that_ends_after_its_header_is_a_decode_error() {
        let path = write_temporary_file("truncated.arw", b"II*\0\x08\0\0\0\x05\0");
        let result = load(&path);
        std::fs::remove_file(&path).unwrap();
        let error = result.unwrap_err();
        assert!(matches!(error, LoadError::Decode(_)), "{error:?}");
    }
}
