//! Measures how long the slow steps take. Without the `performance` feature it only runs them.

#[cfg(feature = "performance")]
use std::sync::{Mutex, PoisonError};
#[cfg(feature = "performance")]
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    LoadRaw,
    Shrink,
    Develop,
    LoadThumbnail,
}

#[cfg(not(feature = "performance"))]
pub fn timed<T>(_: Step, work: impl FnOnce() -> T) -> T {
    work()
}

#[cfg(feature = "performance")]
pub fn timed<T>(step: Step, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = work();
    let duration = start.elapsed();
    SUMMARIES.lock().unwrap_or_else(PoisonError::into_inner)[step as usize].record(duration);
    result
}

/// All runs of a step since the app started.
#[cfg(feature = "performance")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub count: u32,
    pub latest: Duration,
    pub slowest: Duration,
    pub total: Duration,
}

/// Global, because the steps run on background threads that share nothing else.
#[cfg(feature = "performance")]
static SUMMARIES: Mutex<[Summary; Step::ALL.len()]> = Mutex::new(
    [Summary {
        count: 0,
        latest: Duration::ZERO,
        slowest: Duration::ZERO,
        total: Duration::ZERO,
    }; Step::ALL.len()],
);

#[cfg(feature = "performance")]
impl Step {
    /// In the order of the variants, which index the summaries.
    pub const ALL: [Self; 4] = [
        Self::LoadRaw,
        Self::Shrink,
        Self::Develop,
        Self::LoadThumbnail,
    ];

    pub fn summary(self) -> Summary {
        SUMMARIES.lock().unwrap_or_else(PoisonError::into_inner)[self as usize]
    }
}

#[cfg(feature = "performance")]
impl Summary {
    fn record(&mut self, duration: Duration) {
        self.count += 1;
        self.latest = duration;
        self.slowest = self.slowest.max(duration);
        self.total += duration;
    }

    pub fn average(&self) -> Option<Duration> {
        self.total.checked_div(self.count)
    }
}

#[cfg(all(test, feature = "performance"))]
mod tests {
    use super::{Step, Summary, timed};
    use std::time::Duration;

    #[test]
    fn a_summary_keeps_the_latest_the_slowest_and_the_average() {
        let mut summary = Summary::default();
        assert_eq!(summary.average(), None);

        for milliseconds in [10, 40, 25] {
            summary.record(Duration::from_millis(milliseconds));
        }

        assert_eq!(summary.count, 3);
        assert_eq!(summary.latest, Duration::from_millis(25));
        assert_eq!(summary.slowest, Duration::from_millis(40));
        assert_eq!(summary.average(), Some(Duration::from_millis(25)));
    }

    #[test]
    fn each_step_has_its_own_summary() {
        for (index, step) in Step::ALL.into_iter().enumerate() {
            assert_eq!(step as usize, index);
        }
    }

    #[test]
    fn timing_a_step_returns_its_result_and_counts_it() {
        // Other tests may run the same step at the same time.
        let before = Step::LoadRaw.summary().count;
        assert_eq!(timed(Step::LoadRaw, || "photo"), "photo");
        assert!(Step::LoadRaw.summary().count > before);
    }
}
