//! Runs real raw files through loading and developing, and compares the results with the images in
//! `samples/reference`.

use std::path::Path;

use image::RgbImage;

use super::develop::{Edits, develop, shrink};
use super::raw;
use super::size::fit_within;

struct Sample {
    file: &'static str,
    width: usize,
    height: usize,
}

const SAMPLES: [Sample; 6] = [
    Sample {
        file: "canon_r6.cr3",
        width: 5472,
        height: 3648,
    },
    Sample {
        file: "sony_a7iv.arw",
        width: 7008,
        height: 4672,
    },
    Sample {
        file: "sony_a7v.arw",
        width: 7008,
        height: 4672,
    },
    Sample {
        file: "nikon_z6.nef",
        width: 6048,
        height: 4024,
    },
    Sample {
        file: "nikon_z6ii.nef",
        width: 6048,
        height: 4024,
    },
    Sample {
        file: "leica_m10r.dng",
        width: 7864,
        height: 5200,
    },
];

const REFERENCE_SIZE: usize = 120;

/// Allows for processors that round differently.
const TOLERANCE: u8 = 2;

/// One test for all samples, because several full-size photos at once could use up the memory of a
/// CI machine.
#[test]
#[ignore = "needs the files from samples/fetch.sh"]
fn samples_look_like_their_references() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples");
    let update_references = std::env::var_os("UPDATE_REFERENCES").is_some();
    let failures: Vec<String> = SAMPLES
        .iter()
        .filter_map(|sample| {
            check(sample, &directory, update_references)
                .err()
                .map(|reason| format!("{}: {reason}", sample.file))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
#[ignore = "needs the files from samples/fetch.sh"]
fn samples_have_a_preview() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/raw");
    let failures: Vec<String> = SAMPLES
        .iter()
        .filter_map(|sample| {
            check_preview(sample, &directory)
                .err()
                .map(|reason| format!("{}: {reason}", sample.file))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn check_preview(sample: &Sample, directory: &Path) -> Result<(), String> {
    let preview = raw::load_preview(&directory.join(sample.file), REFERENCE_SIZE)
        .map_err(|error| error.to_string())?;
    let (width, height) = preview.dimensions();
    let expected = fit_within(
        (sample.width, sample.height),
        (REFERENCE_SIZE, REFERENCE_SIZE),
    );
    // The camera may crop the preview slightly differently.
    let is_close = |actual: u32, expected: usize| (actual as usize).abs_diff(expected) <= 1;
    if is_close(width, expected.0) && is_close(height, expected.1) {
        return Ok(());
    }
    Err(format!(
        "the preview is {width}x{height} instead of {}x{}",
        expected.0, expected.1
    ))
}

fn check(sample: &Sample, directory: &Path, update_reference: bool) -> Result<(), String> {
    let raw_path = directory.join("raw").join(sample.file);
    if !raw_path.exists() {
        return Err("the file is missing, run samples/fetch.sh".into());
    }
    let photo = raw::load(&raw_path).map_err(|error| error.to_string())?;
    if (photo.width, photo.height) != (sample.width, sample.height) {
        return Err(format!(
            "it is {}x{} instead of {}x{}",
            photo.width, photo.height, sample.width, sample.height
        ));
    }

    let size = fit_within(
        (photo.width, photo.height),
        (REFERENCE_SIZE, REFERENCE_SIZE),
    );
    let bgra = develop(&shrink(&photo, size), &Edits::default());
    let rgb = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[blue, green, red, _]| [*red, *green, *blue])
        .collect();
    let developed = RgbImage::from_raw(size.0 as u32, size.1 as u32, rgb)
        .expect("the image has three bytes for each pixel");

    let reference_path = directory
        .join("reference")
        .join(sample.file)
        .with_extension("png");
    if update_reference {
        return developed
            .save(&reference_path)
            .map_err(|error| error.to_string());
    }
    let reference = image::open(&reference_path)
        .map_err(|error| format!("the reference can't be opened: {error}"))?
        .to_rgb8();
    compare(&developed, &reference)
}

fn compare(developed: &RgbImage, reference: &RgbImage) -> Result<(), String> {
    if developed.dimensions() != reference.dimensions() {
        return Err(format!(
            "the result is {:?}, the reference {:?}",
            developed.dimensions(),
            reference.dimensions()
        ));
    }
    let differences = || {
        developed
            .iter()
            .zip(reference.iter())
            .map(|(left, right)| left.abs_diff(*right))
    };
    let largest = differences().max().unwrap_or(0);
    if largest <= TOLERANCE {
        return Ok(());
    }
    let differing = differences()
        .filter(|difference| *difference > TOLERANCE)
        .count();
    Err(format!(
        "{:.1}% of the values differ from the reference, by up to {largest} of 255",
        100.0 * differing as f64 / developed.len() as f64
    ))
}
