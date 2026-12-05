#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::super::cache::render_raster;
    use super::super::*;
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
    use std::sync::{Condvar, Mutex, MutexGuard};

    pub(in crate::render::math) struct Scheduler {
        shared: Arc<Shared>,
        started: Cell<bool>,
    }

    impl Default for Scheduler {
        fn default() -> Self {
            Self {
                shared: Arc::new(Shared::default()),
                started: Cell::new(false),
            }
        }
    }

    struct Shared {
        queue: Mutex<BinaryHeap<QueuedJob>>,
        wake: Condvar,
        results: Mutex<Vec<Finished>>,
        next_seq: AtomicU64,
        closed: AtomicBool,
    }

    impl Default for Shared {
        fn default() -> Self {
            Self {
                queue: Mutex::new(BinaryHeap::new()),
                wake: Condvar::new(),
                results: Mutex::new(Vec::new()),
                next_seq: AtomicU64::new(0),
                closed: AtomicBool::new(false),
            }
        }
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    impl Scheduler {
        pub(in crate::render::math) fn enqueue(
            &self,
            key: RasterKey,
            layout: Arc<formulary::Layout>,
            rgba: [u8; 4],
            ppp: f32,
            priority: MathPriority,
        ) {
            let seq = self.shared.next_seq.fetch_add(1, AtomicOrdering::Relaxed);
            lock(&self.shared.queue).push(QueuedJob {
                priority,
                seq,
                key,
                layout,
                rgba,
                ppp,
            });
            // Workers park on this condition variable after draining the queue;
            // without a notification every later formula would wait forever.
            self.shared.wake.notify_all();
            if !self.started.replace(true) {
                let workers = std::thread::available_parallelism()
                    .map_or(2, |count| (count.get() / 2).clamp(1, NATIVE_WORKER_MAX));
                for index in 0..workers {
                    let shared = Arc::clone(&self.shared);
                    let _ = std::thread::Builder::new()
                        .name(format!("ziel-math-{index}"))
                        .spawn(move || worker(shared));
                }
            }
        }

        pub(in crate::render::math) fn take_finished(&self) -> Vec<Finished> {
            std::mem::take(&mut *lock(&self.shared.results))
        }

        /// Raises a still-queued job to the caller's priority. Jobs already in
        /// a worker cannot be preempted, but they finish one formula at a time.
        pub(in crate::render::math) fn promote(&self, key: &RasterKey, priority: MathPriority) {
            let mut queue = lock(&self.shared.queue);
            if !queue
                .iter()
                .any(|job| job.key == *key && job.priority < priority)
            {
                return;
            }
            let mut jobs = std::mem::take(&mut *queue).into_vec();
            for job in &mut jobs {
                if job.key == *key {
                    job.priority = job.priority.max(priority);
                }
            }
            *queue = jobs.into();
        }

        pub(in crate::render::math) fn step(&self) {}
    }

    impl Drop for Scheduler {
        fn drop(&mut self) {
            self.shared.closed.store(true, AtomicOrdering::SeqCst);
            self.shared.wake.notify_all();
        }
    }

    fn worker(shared: Arc<Shared>) {
        loop {
            let job = {
                let mut queue = lock(&shared.queue);
                loop {
                    if shared.closed.load(AtomicOrdering::SeqCst) {
                        return;
                    }
                    if let Some(job) = queue.pop() {
                        break job;
                    }
                    queue = match shared.wake.wait(queue) {
                        Ok(queue) => queue,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                }
            };
            let result = render_raster(&job.layout, job.rgba, job.ppp);
            lock(&shared.results).push(Finished {
                key: job.key,
                result,
            });
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::super::cache::render_raster;
    use super::super::*;
    use std::cell::Cell;

    #[derive(Default)]
    pub(in crate::render::math) struct Scheduler {
        queue: RefCell<BinaryHeap<QueuedJob>>,
        results: RefCell<Vec<Finished>>,
        seq: Cell<u64>,
    }

    impl Scheduler {
        pub(in crate::render::math) fn enqueue(
            &self,
            key: RasterKey,
            layout: Arc<formulary::Layout>,
            rgba: [u8; 4],
            ppp: f32,
            priority: MathPriority,
        ) {
            let seq = self.seq.get();
            self.seq.set(seq + 1);
            self.queue.borrow_mut().push(QueuedJob {
                priority,
                seq,
                key,
                layout,
                rgba,
                ppp,
            });
        }

        pub(in crate::render::math) fn take_finished(&self) -> Vec<Finished> {
            self.results.borrow_mut().drain(..).collect()
        }

        pub(in crate::render::math) fn promote(&self, key: &RasterKey, priority: MathPriority) {
            let mut queue = self.queue.borrow_mut();
            if !queue
                .iter()
                .any(|job| job.key == *key && job.priority < priority)
            {
                return;
            }
            let mut jobs = std::mem::take(&mut *queue).into_vec();
            for job in &mut jobs {
                if job.key == *key {
                    job.priority = job.priority.max(priority);
                }
            }
            *queue = jobs.into();
        }

        /// The browser has no worker threads; render at most one formula per
        /// frame so a long session can never block the event loop.
        pub(in crate::render::math) fn step(&self) {
            let Some(job) = self.queue.borrow_mut().pop() else {
                return;
            };
            let result = render_raster(&job.layout, job.rgba, job.ppp);
            self.results.borrow_mut().push(Finished {
                key: job.key,
                result,
            });
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) use native::Scheduler;
#[cfg(target_arch = "wasm32")]
pub(super) use wasm::Scheduler;
