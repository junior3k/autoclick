//! Persistent bounded `rayon::ThreadPool` for game-safe vision processing.

use autoclick_domain::vision_types::CpuProfile;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::{Arc, Mutex};

pub type ThreadInitHook = Arc<dyn Fn() + Send + Sync>;

struct PoolState {
    profile: CpuProfile,
    thread_init: Option<ThreadInitHook>,
    pool: Arc<ThreadPool>,
}

pub struct VisionPool {
    inner: Mutex<PoolState>,
}

impl VisionPool {
    #[must_use]
    pub fn new(profile: CpuProfile) -> Self {
        let pool = build_pool(profile, None);
        Self {
            inner: Mutex::new(PoolState {
                profile,
                thread_init: None,
                pool: Arc::new(pool),
            }),
        }
    }

    pub fn set_thread_init(&self, init: ThreadInitHook) {
        let mut guard = self.inner.lock().expect("vision pool mutex poisoned");
        guard.thread_init = Some(init.clone());
        guard.pool = Arc::new(build_pool(guard.profile, Some(init)));
    }

    pub fn set_profile(&self, profile: CpuProfile) {
        let mut guard = self.inner.lock().expect("vision pool mutex poisoned");
        if guard.profile != profile {
            guard.profile = profile;
            let hook = guard.thread_init.clone();
            guard.pool = Arc::new(build_pool(profile, hook));
        }
    }

    #[must_use]
    pub fn profile(&self) -> CpuProfile {
        self.inner
            .lock()
            .expect("vision pool mutex poisoned")
            .profile
    }

    #[must_use]
    pub fn current_threads(&self) -> usize {
        self.inner
            .lock()
            .expect("vision pool mutex poisoned")
            .pool
            .current_num_threads()
    }

    pub fn install<R: Send>(&self, f: impl FnOnce() -> R + Send) -> R {
        let pool = {
            let guard = self.inner.lock().expect("vision pool mutex poisoned");
            guard.pool.clone()
        };
        pool.install(f)
    }
}

impl Default for VisionPool {
    fn default() -> Self {
        Self::new(CpuProfile::Normal)
    }
}

fn build_pool(profile: CpuProfile, thread_init: Option<ThreadInitHook>) -> ThreadPool {
    let cores = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
    let threads = profile.max_threads(cores);
    let mut builder = ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|i| format!("autoclick-vision-{i}"));
    if let Some(init) = thread_init {
        builder = builder.start_handler(move |_| init());
    }
    builder.build().expect("failed to build rayon vision pool")
}
