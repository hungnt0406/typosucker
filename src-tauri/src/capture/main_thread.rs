//! Sending keys from the main thread.
//!
//! On macOS `enigo` asks HIToolbox for the keyboard layout, and HIToolbox
//! aborts the process (libdispatch "expected to execute on queue
//! com.apple.main-thread") when that happens on any other thread. Capture
//! and Replace run on worker threads, so their key calls hop to the main
//! thread and wait. Everything else, the waits included, stays on the worker.

use super::Keys;
use crate::types::AppError;

/// Runs `f` on the main thread and returns when it is done.
pub trait MainThread: Send + Sync {
    fn run(&self, f: &mut (dyn FnMut() + Send));
}

/// `Keys` whose every call runs on the main thread (`M`).
pub struct OnMain<K, M>(pub K, pub M);

impl<K, M: MainThread> OnMain<K, M> {
    /// Runs `f` on the main thread and hands back what it returned.
    fn on_main(&self, f: impl Fn() -> Result<(), AppError> + Sync) -> Result<(), AppError> {
        let mut out = Ok(());
        self.1.run(&mut || out = f());
        out
    }
}

impl<K: Keys, M: MainThread> Keys for OnMain<K, M> {
    fn copy(&self) -> Result<(), AppError> {
        self.on_main(|| self.0.copy())
    }
    fn paste(&self) -> Result<(), AppError> {
        self.on_main(|| self.0.paste())
    }
}

/// The real main thread, through libdispatch (part of libSystem).
#[cfg(target_os = "macos")]
pub struct Gcd;

#[cfg(target_os = "macos")]
impl MainThread for Gcd {
    fn run(&self, f: &mut (dyn FnMut() + Send)) {
        use std::ffi::{c_int, c_void};

        extern "C" {
            static _dispatch_main_q: c_void;
            fn dispatch_sync_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
            fn pthread_main_np() -> c_int;
        }
        extern "C" fn call(context: *mut c_void) {
            // SAFETY: `context` is the `&mut &mut dyn FnMut` below, alive until
            // `dispatch_sync_f` returns.
            let f = unsafe { &mut *(context as *mut &mut (dyn FnMut() + Send)) };
            f();
        }

        // dispatch_sync_f to the queue we are on would deadlock.
        if unsafe { pthread_main_np() } != 0 {
            return f();
        }
        let mut f = f;
        unsafe { dispatch_sync_f(&raw const _dispatch_main_q, &mut f as *mut _ as *mut c_void, call) };
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;

    /// Name of the thread `ScopedThread` runs calls on.
    pub const FAKE_MAIN: &str = "fake-main";

    /// A stand-in for the main thread: each call runs on a new thread named
    /// `FAKE_MAIN` that the caller waits for, like `dispatch_sync` does.
    pub struct ScopedThread;

    impl MainThread for ScopedThread {
        fn run(&self, f: &mut (dyn FnMut() + Send)) {
            std::thread::scope(|s| {
                std::thread::Builder::new().name(FAKE_MAIN.into()).spawn_scoped(s, || f()).unwrap().join().unwrap();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::*;
    use super::*;
    use crate::types::AppError;
    use std::sync::Mutex;

    /// Records which thread each call arrived on.
    #[derive(Default)]
    struct Threads(Mutex<Vec<(&'static str, Option<String>)>>);

    impl Keys for Threads {
        fn copy(&self) -> Result<(), AppError> {
            self.0.lock().unwrap().push(("copy", std::thread::current().name().map(Into::into)));
            Ok(())
        }
        fn paste(&self) -> Result<(), AppError> {
            self.0.lock().unwrap().push(("paste", std::thread::current().name().map(Into::into)));
            Err(AppError::Other("paste failed".into()))
        }
    }

    #[test]
    fn copy_and_paste_run_on_the_main_thread_and_are_done_when_the_call_returns() {
        let keys = OnMain(Threads::default(), ScopedThread);
        let caller = std::thread::current().name().map(String::from);
        assert_eq!(keys.copy(), Ok(()));
        assert_eq!(keys.paste(), Err(AppError::Other("paste failed".into())), "the error crosses back from the main thread");
        let seen = keys.0 .0.lock().unwrap();
        let main = Some(FAKE_MAIN.to_string());
        assert_eq!(*seen, [("copy", main.clone()), ("paste", main)]);
        assert_ne!(caller.as_deref(), Some(FAKE_MAIN));
    }
}
