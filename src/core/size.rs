/// The largest size with the proportions of `content` that fits into `available`. It never enlarges
/// the content.
pub fn fit_within(content: (usize, usize), available: (usize, usize)) -> (usize, usize) {
    let scale = (available.0 as f64 / content.0 as f64)
        .min(available.1 as f64 / content.1 as f64)
        .min(1.0);
    let scaled = |length: usize| ((length as f64 * scale).round() as usize).max(1);
    (scaled(content.0), scaled(content.1))
}

#[cfg(test)]
mod tests {
    use super::fit_within;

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
}
