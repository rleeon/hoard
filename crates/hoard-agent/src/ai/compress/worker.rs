//! Single persistent low-priority OS worker thread for compression and patching.
//!
//! Keeps heavy CPU work (zstd compression, HDF1/HDF2 inflation, preflate, and
//! Lepton JPEG recompression) off Tokio's blocking pool and strictly bounded to
//! one below-normal-priority OS thread so active games never lose frame time
//! and peak memory never multiplies across parallel workers.

use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, SyncSender};
use std::sync::OnceLock;
use std::time::Instant;

use anyhow::{anyhow, Result};
use tokio::sync::oneshot;

type Job = Box<dyn FnOnce() + Send + 'static>;

const QUEUE_CAPACITY: usize = 64;

static WORKER_TX: OnceLock<SyncSender<Job>> = OnceLock::new();

thread_local! {
    static JOB_STARTED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// How long the job on this thread has been going, `None` off the worker.
pub(crate) fn elapsed_ms() -> Option<u64> {
    JOB_STARTED.get().map(|at| at.elapsed().as_millis() as u64)
}

fn worker_tx() -> &'static SyncSender<Job> {
    WORKER_TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Job>(QUEUE_CAPACITY);
        let spawn = std::thread::Builder::new()
            .name("hoard-compress".to_string())
            .spawn(move || {
                lower_current_thread_priority();
                while let Ok(job) = rx.recv() {
                    let _ = catch_unwind(AssertUnwindSafe(job));
                }
            });
        if let Err(e) = spawn {
            tracing::error!(error = %e, "failed to spawn hoard-compress worker thread");
        }
        tx
    })
}

/// Lowers only the calling thread's OS scheduling priority.
fn lower_current_thread_priority() {
    #[cfg(target_os = "linux")]
    unsafe {
        // On Linux (NPTL), `PRIO_PROCESS` with `who = 0` adjusts only the
        // calling thread's nice value without changing the rest of the process.
        let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }

    #[cfg(target_os = "macos")]
    unsafe {
        // `QOS_CLASS_UTILITY` (0x11) schedules this thread on efficiency cores
        // when available and yields to interactive foreground apps and games.
        extern "C" {
            fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
        }
        const QOS_CLASS_UTILITY: u32 = 0x11;
        let _ = pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
    }

    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

/// Runs `f` on the single low-priority compression worker thread and awaits its result.
pub(crate) async fn run<F, R>(f: F) -> Result<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    let (res_tx, res_rx) = oneshot::channel();
    let job: Job = Box::new(move || {
        JOB_STARTED.set(Some(Instant::now()));
        let out = catch_unwind(AssertUnwindSafe(f));
        let _ = res_tx.send(out);
    });
    let tx = worker_tx().clone();
    // Enqueue without blocking an async reactor thread if the bounded queue is full.
    tokio::task::spawn_blocking(move || tx.send(job))
        .await
        .map_err(|e| anyhow!("compress worker enqueue failed: {e}"))?
        .map_err(|_| anyhow!("compress worker thread stopped"))?;

    match res_rx.await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(_)) => Err(anyhow!("compress worker job panicked")),
        Err(_) => Err(anyhow!("compress worker dropped job reply")),
    }
}
