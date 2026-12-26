use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use sysinfo::{Error, Gpus, Pid, ProcessRefreshKind, ProcessesToUpdate, System, get_current_pid};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Usage {
    /// Of one core, so several busy cores are more than 100.
    pub cpu_percent: f32,
    /// Resident memory.
    pub memory_bytes: u64,
    /// Of the busiest GPU, by all apps: finding out our own share takes 190 ms on macOS, which would
    /// distort the CPU use. `None` if the graphics driver doesn't report it.
    pub gpu_percent: Option<f32>,
}

/// Reads the usage on a thread of its own: `Gpus` can't move between threads on every system, so a
/// background task can't hold it.
pub(super) struct ProcessMonitor {
    requests: Sender<()>,
    readings: Receiver<Result<Usage, Error>>,
}

impl ProcessMonitor {
    pub(super) fn start() -> Self {
        let (requests, received_requests) = channel();
        let (sent_readings, readings) = channel();
        thread::spawn(move || {
            let mut meter = match Meter::new() {
                Ok(meter) => meter,
                Err(error) => {
                    // It fails only when the monitor is gone, and then nobody waits for it.
                    let _ = sent_readings.send(Err(error));
                    return;
                }
            };
            for () in received_requests {
                if sent_readings.send(Ok(meter.read())).is_err() {
                    return;
                }
            }
        });
        Self { requests, readings }
    }

    /// Blocks until the usage since the last call, or since the start, is known.
    pub(super) fn read(&self) -> Result<Usage, Error> {
        // It fails when the thread stopped because of an error, which is received below.
        let _ = self.requests.send(());
        self.readings
            .recv()
            .expect("the thread answers with a reading or an error")
    }
}

struct Meter {
    system: System,
    gpus: Gpus,
    process_id: Pid,
}

impl Meter {
    /// CPU and GPU use are measured from one reading to the next, so this already takes the first.
    fn new() -> Result<Self, Error> {
        let mut meter = Self {
            system: System::new()?,
            gpus: Gpus::new()?,
            process_id: get_current_pid()?,
        };
        meter.refresh();
        Ok(meter)
    }

    fn read(&mut self) -> Usage {
        self.refresh();
        let process = self
            .system
            .process(self.process_id)
            .expect("the process that asks is running");
        Usage {
            cpu_percent: process.cpu_usage(),
            memory_bytes: process.memory(),
            gpu_percent: self
                .gpus
                .iter()
                .filter_map(|gpu| gpu.usage())
                .max_by(f32::total_cmp),
        }
    }

    fn refresh(&mut self) {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[self.process_id]),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        self.gpus.refresh(true);
    }
}

#[cfg(test)]
mod tests {
    use super::Meter;
    use std::hint::black_box;
    use std::time::Instant;

    #[test]
    fn a_busy_process_uses_memory_and_cpu() {
        let mut meter = Meter::new().expect("the system reports processes");
        let start = Instant::now();
        while start.elapsed() < sysinfo::MINIMUM_CPU_UPDATE_INTERVAL * 2 {
            black_box(start);
        }

        let usage = meter.read();
        assert!(usage.memory_bytes > 0, "{usage:?}");
        assert!(usage.cpu_percent > 10.0, "{usage:?}");
    }
}
