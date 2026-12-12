//! Persistent bounded `rayon::ThreadPool` for game-safe vision processing.

use autoclick_domain::vision_types::CpuProfile;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::{Arc, Mutex};

pub struct VisionPool {
    inner: Mutex<(CpuProfile, Arc<ThreadPool>)>,
}

impl VisionPool {
    #[must_use]
    pub fn new(profile: CpuProfile) -> Self {
        let pool = build_pool(profile);
        Self {
            inner: Mutex::new((profile, Arc::new(pool))),
        }
    }

    pub fn set_profile(&self, profile: CpuProfile) {
        let mut guard = self.inner.lock().expect("vision pool mutex poisoned");
        if guard.0 != profile {
            guard.0 = profile;
            guard.1 = Arc::new(build_pool(profile));
        }
    }

    #[must_use]
    pub fn profile(&self) -> CpuProfile {
        self.inner.lock().expect("vision pool mutex poisoned").0
    }

    #[must_use]
    pub fn current_threads(&self) -> usize {
        self.inner
            .lock()
            .expect("vision pool mutex poisoned")
            .1
            .current_num_threads()
    }

    pub fn install<R: Send>(&self, f: impl FnOnce() -> R + Send) -> R {
        let pool = {
            let guard = self.inner.lock().expect("vision pool mutex poisoned");
            guard.1.clone()
        };
        pool.install(f)
    }
}

impl Default for VisionPool {
    fn default() -> Self {
        Self::new(CpuProfile::Normal)
    }
}

fn build_pool(profile: CpuProfile) -> ThreadPool {
    let cores = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
    let threads = profile.max_threads(cores);
    ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|i| format!("autoclick-vision-{i}"))
        .build()
        .expect("failed to build rayon vision pool")
}
