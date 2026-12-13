//! The machine's CPU load and free memory, for `[resources] source = "host"`. A thread samples
//! them every few seconds; adverts read the latest figures without waiting.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

use sysinfo::System;
use tokio_util::sync::CancellationToken;

const SAMPLE_EVERY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(crate) struct HostLoad {
    cpu_percent: AtomicU8,
    memory_available_mb: AtomicU64,
}

impl HostLoad {
    /// Takes a first sample (so the first advert is real) and keeps sampling until `shutdown`.
    pub fn start(shutdown: CancellationToken) -> Result<Arc<Self>, String> {
        let mut system = System::new().map_err(|e| format!("cannot read this machine's load: {e}"))?;
        let load = Arc::new(Self::default());
        load.sample(&mut system);
        let sampler = load.clone();
        std::thread::Builder::new()
            .name("host-load".into())
            .spawn(move || {
                while !shutdown.is_cancelled() {
                    std::thread::sleep(SAMPLE_EVERY);
                    sampler.sample(&mut system);
                }
            })
            .map_err(|e| format!("cannot start the load sampler: {e}"))?;
        Ok(load)
    }

    fn sample(&self, system: &mut System) {
        system.refresh_cpu_usage();
        system.refresh_memory();
        let cpu = system.global_cpu_usage().round().clamp(0.0, 100.0) as u8;
        self.cpu_percent.store(cpu, Ordering::Relaxed);
        let free_mb = system.available_memory() / (1024 * 1024);
        self.memory_available_mb.store(free_mb, Ordering::Relaxed);
    }

    pub fn cpu_percent(&self) -> u8 {
        self.cpu_percent.load(Ordering::Relaxed)
    }

    pub fn memory_available_mb(&self) -> u64 {
        self.memory_available_mb.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_machine() {
        let shutdown = CancellationToken::new();
        let load = HostLoad::start(shutdown.clone()).unwrap();
        assert!(load.memory_available_mb() > 0);
        assert!(load.cpu_percent() <= 100);
        shutdown.cancel();
    }
}
