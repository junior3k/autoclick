//! Persistent bounded `rayon::ThreadPool` for game-safe vision processing.

use autoclick_domain::vision_types::CpuProfile;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::{Arc, Mutex};

pub type ThreadInitHook = Arc<dyn Fn() + Send + Sync>;

struct PoolState {
    profile: CpuProfile,
    thread_init: Option<ThreadInitHook>,
    pool: Option<Arc<ThreadPool>>,
}

pub struct VisionPool {
    inner: Mutex<PoolState>,
}

impl VisionPool {
    #[must_use]
    pub fn new(profile: CpuProfile) -> Self {
        Self {
            inner: Mutex::new(PoolState {
                profile,
                thread_init: None,
                pool: None,
            }),
        }
    }

    pub fn set_thread_init(&self, init: ThreadInitHook) {
        let mut guard = self.inner.lock().expect("vision pool mutex poisoned");
        guard.thread_init = Some(init.clone());
        if guard.pool.is_some() {
            guard.pool = Some(Arc::new(build_pool(guard.profile, Some(init))));
        }
    }

    pub fn set_profile(&self, profile: CpuProfile) {
        let mut guard = self.inner.lock().expect("vision pool mutex poisoned");
        if guard.profile != profile {
            guard.profile = profile;
            if guard.pool.is_some() {
                let hook = guard.thread_init.clone();
                guard.pool = Some(Arc::new(build_pool(profile, hook)));
            }
        }
    }

    #[must_use]
    pub fn profile(&self) -> CpuProfile {
        self.inner
            .lock()
            .expect("vision pool mutex poisoned")
            .profile
    }

    fn get_or_build(&self) -> Arc<ThreadPool> {
        let mut guard = self.inner.lock().expect("vision pool mutex poisoned");
        if let Some(ref p) = guard.pool {
            return Arc::clone(p);
        }
        let p = Arc::new(build_pool(guard.profile, guard.thread_init.clone()));
        guard.pool = Some(Arc::clone(&p));
        p
    }

    #[must_use]
    pub fn current_threads(&self) -> usize {
        self.get_or_build().current_num_threads()
    }

    pub fn install<R: Send>(&self, f: impl FnOnce() -> R + Send) -> R {
        self.get_or_build().install(f)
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
