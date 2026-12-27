use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{
    Error, Gpus, Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System, get_current_pid,
};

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
    /// When the CPU time was read last, and what it was.
    last_cpu_time: (Instant, Duration),
}

impl Meter {
    /// CPU and GPU use are measured from one reading to the next, so this already takes the first.
    ///
    /// The CPU use is calculated here, because on Windows the first one from `sysinfo` counts since
    /// the computer started.
    fn new() -> Result<Self, Error> {
        let mut meter = Self {
            system: System::new()?,
            gpus: Gpus::new()?,
            process_id: get_current_pid()?,
            last_cpu_time: (Instant::now(), Duration::ZERO),
        };
        meter.refresh();
        meter.last_cpu_time = (Instant::now(), cpu_time(meter.process()));
        Ok(meter)
    }

    fn read(&mut self) -> Usage {
        self.refresh();
        let now = Instant::now();
        let process = self.process();
        let cpu_time = cpu_time(process);
        let memory_bytes = process.memory();
        let (last_read, last_cpu_time) = self.last_cpu_time;
        let used = cpu_time.saturating_sub(last_cpu_time);
        self.last_cpu_time = (now, cpu_time);
        Usage {
            cpu_percent: 100.0 * used.as_secs_f32() / (now - last_read).as_secs_f32(),
            memory_bytes,
            gpu_percent: self
                .gpus
                .iter()
                .filter_map(|gpu| gpu.usage())
                .max_by(f32::total_cmp),
        }
    }

    fn process(&self) -> &Process {
        self.system
            .process(self.process_id)
            .expect("the process that asks is running")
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

/// Of all threads together, so it can grow faster than the clock.
fn cpu_time(process: &Process) -> Duration {
    Duration::from_millis(process.accumulated_cpu_time())
}

#[cfg(test)]
mod tests {
    use super::Meter;
    use std::hint::black_box;
    use std::time::{Duration, Instant};

    #[test]
    fn a_busy_process_uses_memory_and_cpu() {
        let mut meter = Meter::new().expect("the system reports processes");
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(400) {
            black_box(start);
        }

        let usage = meter.read();
        assert!(usage.memory_bytes > 0, "{usage:?}");
        assert!(usage.cpu_percent > 10.0, "{usage:?}");
    }
}
