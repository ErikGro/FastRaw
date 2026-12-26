use std::array;
use std::ops::Range;

use rawler::dng::profile_render::ToneCurve;
use rawler::imgop::color::OutputSpace;
use rawler::imgop::highlights::HighlightShoulder;
use rayon::prelude::*;

use super::raw::Photo;

/// How much brighter than the sensor data a photo starts. Cameras do the same to their JPEGs, by
/// 0.54 EV on average according to rawler, whose default curve leaves it out.
const BASE_BRIGHTNESS: f32 = 0.54;

/// The points that the tone curve is sampled at, spaced evenly for the eye.
const TONE_CURVE_INTERVALS: usize = 256;

/// The changes to a photo. By default there are none, and the photo gets the standard look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edits {
    /// In EV.
    pub exposure: f32,
    /// From -100, cold, to 100, warm.
    pub temperature: f32,
    /// From -100, green, to 100, magenta.
    pub tint: f32,
    /// From -100 to 100.
    pub contrast: f32,
}

/// The largest size with the proportions of `content` that fits into `available`. It never enlarges
/// the content.
pub fn fit_within(content: (usize, usize), available: (usize, usize)) -> (usize, usize) {
    let scale = (available.0 as f64 / content.0 as f64)
        .min(available.1 as f64 / content.1 as f64)
        .min(1.0);
    let scaled = |length: usize| ((length as f64 * scale).round() as usize).max(1);
    (scaled(content.0), scaled(content.1))
}

/// Averages the area that each output pixel covers. Neither side may be larger than the photo's.
pub fn shrink(photo: &Photo, (width, height): (usize, usize)) -> Photo {
    assert!(
        (1..=photo.width).contains(&width) && (1..=photo.height).contains(&height),
        "a {}x{} photo can't shrink to {width}x{height}",
        photo.width,
        photo.height
    );
    if (width, height) == (photo.width, photo.height) {
        return photo.clone();
    }

    let columns: Vec<_> = (0..width)
        .map(|column| coverage(column, photo.width, width))
        .collect();
    let source_stride = photo.width * 3;
    let mut samples = vec![0.0; width * height * 3];
    samples.par_chunks_mut(width * 3).enumerate().for_each_init(
        || vec![0.0; source_stride],
        |row_average, (row, output)| {
            row_average.fill(0.0);
            let rows = coverage(row, photo.height, height);
            for (source_row, weight) in rows.range.clone().zip(rows.weights()) {
                let source = &photo.samples[source_row * source_stride..][..source_stride];
                for (average, sample) in row_average.iter_mut().zip(source) {
                    *average += sample * weight;
                }
            }
            let row_average = row_average.as_chunks::<3>().0;
            for (pixel, columns) in output.as_chunks_mut::<3>().0.iter_mut().zip(&columns) {
                for (source, weight) in row_average[columns.range.clone()]
                    .iter()
                    .zip(columns.weights())
                {
                    *pixel = array::from_fn(|channel| pixel[channel] + source[channel] * weight);
                }
            }
        },
    );
    Photo {
        width,
        height,
        samples,
    }
}

/// The source pixels under one output pixel along one axis. Only the first and the last can be
/// covered partly.
struct Coverage {
    range: Range<usize>,
    first_weight: f32,
    inner_weight: f32,
    last_weight: f32,
}

impl Coverage {
    fn weights(&self) -> impl Iterator<Item = f32> {
        let last = self.range.len() - 1;
        (0..=last).map(move |index| match index {
            0 => self.first_weight,
            _ if index == last => self.last_weight,
            _ => self.inner_weight,
        })
    }
}

fn coverage(index: usize, source_length: usize, output_length: usize) -> Coverage {
    // In units of 1 / output_length source pixels, every boundary is an integer.
    let start = index * source_length;
    let end = start + source_length;
    let range = start / output_length..end.div_ceil(output_length);
    let weight = |covered: usize| covered as f32 / source_length as f32;
    Coverage {
        first_weight: weight(((range.start + 1) * output_length).min(end) - start),
        inner_weight: weight(output_length),
        last_weight: weight(end - ((range.end - 1) * output_length).max(start)),
        range,
    }
}

/// Applies the edits and converts to 8-bit sRGB in the order blue, green, red, alpha, which is what
/// GPUI draws.
pub fn develop(photo: &Photo, edits: &Edits) -> Vec<u8> {
    let gains = channel_gains(edits);
    let tone_curve = tone_curve(edits.contrast);
    let display_space = OutputSpace::Srgb;
    let to_display = multiply(display_space.xyz_to_rgb(), Photo::COLOR_SPACE.rgb_to_xyz());
    let transfer_function = display_space.transfer_function();
    let encode =
        |value: f32| (transfer_function.encode(value.clamp(0.0, 1.0)) * 255.0).round() as u8;

    let mut bytes = vec![0; photo.pixels().len() * 4];
    bytes
        .par_chunks_mut(photo.width * 4)
        .zip(photo.pixels().par_chunks(photo.width))
        .for_each(|(output, input)| {
            for (output, pixel) in output.as_chunks_mut().0.iter_mut().zip(input) {
                let exposed = array::from_fn(|channel| pixel[channel] * gains[channel]);
                let toned = tone_curve.apply_rgb(exposed);
                let [red, green, blue] = to_display.map(|row| encode(dot(row, toned)));
                *output = [blue, green, red, u8::MAX];
            }
        });
    bytes
}

/// Exposure and white balance as one factor for each channel. The white balance alone doesn't change
/// how bright a gray is.
fn channel_gains(edits: &Edits) -> [f32; 3] {
    let warmth = edits.temperature / 200.0;
    let magenta = edits.tint / 200.0;
    let white_balance = [warmth, -magenta, -warmth].map(f32::exp2);
    let luminance_weights = Photo::COLOR_SPACE.rgb_to_xyz()[1];
    let gain = edits.exposure.exp2() / dot(luminance_weights, white_balance);
    white_balance.map(|factor| factor * gain)
}

/// The standard look and the contrast in one curve for linear values from 0.0 to 1.0.
fn tone_curve(contrast: f32) -> ToneCurve {
    let base_gain = BASE_BRIGHTNESS.exp2();
    // Compresses the highlights that the brightening would clip.
    let shoulder = HighlightShoulder::new(base_gain).expect("the base brightness is above zero");
    let look = ToneCurve::default_render();
    let steepness = (contrast / 100.0).exp2();
    let perceptual = OutputSpace::Srgb.transfer_function();
    let points: Vec<f32> = (0..=TONE_CURVE_INTERVALS)
        .flat_map(|index| {
            let input = perceptual.decode(index as f32 / TONE_CURVE_INTERVALS as f32);
            let toned = perceptual.encode(look.eval(shoulder.eval(input * base_gain)));
            [input, perceptual.decode(s_curve(toned, steepness))]
        })
        .collect();
    ToneCurve::new(&points).expect("the inputs increase")
}

/// Keeps 0.0, 0.5 and 1.0. A steepness of 1.0 changes nothing.
fn s_curve(value: f32, steepness: f32) -> f32 {
    let rising = value.powf(steepness);
    rising / (rising + (1.0 - value).powf(steepness))
}

fn dot(left: [f32; 3], right: [f32; 3]) -> f32 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn multiply(left: [[f32; 3]; 3], right: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    left.map(|row| array::from_fn(|column| dot(row, right.map(|right_row| right_row[column]))))
}

#[cfg(test)]
mod tests {
    use super::{Edits, develop, dot, fit_within, multiply, s_curve, shrink, tone_curve};
    use crate::core::raw::Photo;
    use rawler::imgop::color::OutputSpace;

    fn flat_photo(width: usize, height: usize, color: [f32; 3]) -> Photo {
        Photo {
            width,
            height,
            samples: color.repeat(width * height),
        }
    }

    fn from_srgb(color: [f32; 3]) -> [f32; 3] {
        multiply(
            Photo::COLOR_SPACE.xyz_to_rgb(),
            OutputSpace::Srgb.rgb_to_xyz(),
        )
        .map(|row| dot(row, color))
    }

    #[test]
    fn fitting_keeps_the_proportions() {
        assert_eq!(fit_within((6000, 4000), (1200, 1200)), (1200, 800));
        assert_eq!(fit_within((4000, 6000), (1200, 1200)), (800, 1200));
    }

    #[test]
    fn fitting_never_enlarges_or_vanishes() {
        assert_eq!(fit_within((30, 20), (1200, 1200)), (30, 20));
        assert_eq!(fit_within((6000, 2), (100, 100)), (100, 1));
    }

    #[test]
    fn shrinking_keeps_a_flat_color() {
        let color = [0.2, 0.5, 1.5];
        let shrunk = shrink(&flat_photo(101, 67, color), (37, 23));
        assert_eq!((shrunk.width, shrunk.height), (37, 23));
        for pixel in shrunk.pixels() {
            for (actual, expected) in pixel.iter().zip(color) {
                assert!((actual - expected).abs() < 1e-5, "{pixel:?}");
            }
        }
    }

    #[test]
    fn shrinking_weights_partly_covered_pixels() {
        let photo = Photo {
            width: 3,
            height: 1,
            samples: [0.0, 3.0, 6.0]
                .iter()
                .flat_map(|value| [*value; 3])
                .collect(),
        };
        let shrunk = shrink(&photo, (2, 1));
        assert_eq!(shrunk.pixels(), [[1.0; 3], [5.0; 3]]);
    }

    fn developed_pixel(color: [f32; 3], edits: Edits) -> [u8; 4] {
        develop(&flat_photo(1, 1, color), &edits)
            .try_into()
            .expect("one pixel has four bytes")
    }

    #[test]
    fn the_standard_look_keeps_black_white_and_neutral_grays() {
        assert_eq!(developed_pixel([-0.1; 3], Edits::default()), [0, 0, 0, 255]);
        assert_eq!(developed_pixel([0.0; 3], Edits::default()), [0, 0, 0, 255]);
        assert_eq!(developed_pixel([1.0; 3], Edits::default()), [255; 4]);
        for value in [0.01, 0.1, 0.18, 0.5, 0.9] {
            let [blue, green, red, _] = developed_pixel([value; 3], Edits::default());
            assert!(
                blue == green && green == red,
                "{value}: {blue} {green} {red}"
            );
        }
    }

    #[test]
    fn one_more_ev_of_exposure_doubles_the_light() {
        let brighter = Edits {
            exposure: 1.0,
            ..Edits::default()
        };
        assert_eq!(
            developed_pixel([0.1, 0.2, 0.05], brighter),
            developed_pixel([0.2, 0.4, 0.1], Edits::default())
        );
    }

    #[test]
    fn a_higher_temperature_is_warmer() {
        let warm = Edits {
            temperature: 50.0,
            ..Edits::default()
        };
        let [blue, _, red, _] = developed_pixel([0.2; 3], warm);
        assert!(red > blue, "red {red}, blue {blue}");
    }

    #[test]
    fn a_higher_tint_has_less_green() {
        let magenta = Edits {
            tint: 50.0,
            ..Edits::default()
        };
        let [blue, green, red, _] = developed_pixel([0.2; 3], magenta);
        assert!(green < red && green < blue, "{red} {green} {blue}");
    }

    #[test]
    fn contrast_spreads_the_values_around_the_middle() {
        assert_eq!(
            [0.0, 0.5, 1.0].map(|value| s_curve(value, 2.0)),
            [0.0, 0.5, 1.0]
        );
        let (flat, contrasty) = (tone_curve(0.0), tone_curve(50.0));
        assert!(contrasty.eval(0.02) < flat.eval(0.02));
        assert!(contrasty.eval(0.6) > flat.eval(0.6));
    }

    #[test]
    fn brighter_input_never_gets_darker() {
        for contrast in [-100.0, 0.0, 100.0] {
            let curve = tone_curve(contrast);
            let values: Vec<f32> = (0..=10_000)
                .map(|index| curve.eval(index as f32 / 10_000.0))
                .collect();
            assert!(values.is_sorted(), "with a contrast of {contrast}");
        }
    }

    #[test]
    fn channels_are_in_the_order_gpui_draws() {
        let [blue, green, red, alpha] =
            developed_pixel(from_srgb([0.5, 0.05, 0.01]), Edits::default());
        assert!(red > green && green > blue, "{red} {green} {blue}");
        assert_eq!(alpha, 255);
    }
}
