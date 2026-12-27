use std::collections::VecDeque;
use std::time::Duration;

use super::process::Usage;

pub(super) const SAMPLE_INTERVAL: Duration = Duration::from_millis(500);
/// Two minutes.
pub(super) const CAPACITY: usize = 240;

/// What happened since the sample before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sample {
    pub frames: Frames,
    pub usage: Usage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Frames {
    pub count: u64,
    /// `None` if no frame could be judged: nothing was drawn, or it isn't known when it was due.
    pub late: Option<u64>,
    /// Zero if nothing was drawn.
    pub slowest_draw: Duration,
}

/// The latest samples, oldest first.
#[derive(Default)]
pub(super) struct History {
    samples: VecDeque<Sample>,
}

impl History {
    pub(super) fn push(&mut self, sample: Sample) {
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub(super) fn latest(&self) -> Option<&Sample> {
        self.samples.back()
    }

    /// Leaves out the samples without a value.
    pub(super) fn values(&self, value: impl Fn(&Sample) -> Option<f64>) -> Vec<f64> {
        self.samples.iter().filter_map(value).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{CAPACITY, Frames, History, Sample};
    use crate::features::performance::process::Usage;

    #[test]
    fn a_full_history_drops_the_oldest_samples() {
        let mut history = History::default();
        assert_eq!(history.latest(), None);

        for count in 0..CAPACITY as u64 + 2 {
            history.push(Sample {
                frames: Frames {
                    count,
                    ..Frames::default()
                },
                usage: Usage::default(),
            });
        }

        let counts = history.values(|sample| Some(sample.frames.count as f64));
        assert_eq!(counts.len(), CAPACITY);
        assert_eq!(counts[0], 2.0);
        assert_eq!(
            history.latest().map(|sample| sample.frames.count),
            Some(CAPACITY as u64 + 1)
        );
    }
}
