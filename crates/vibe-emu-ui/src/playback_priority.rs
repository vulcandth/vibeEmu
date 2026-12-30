//! On a busy Windows host, an unfocused player can wait several frames
//! for a time slice. Raise only the threads with playback deadlines by one
//! step. Leave process priority, affinity and timer resolution alone.

use std::cell::Cell;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
    THREAD_PRIORITY_NORMAL,
};

#[derive(Clone, Copy)]
enum State {
    Idle,
    Raised,
    Inherited,
}

/// The worker, window and WASAPI callback run on separate threads. Cache
/// transitions on the OS thread itself, even if another thread owns the
/// audio stream. No system calls are needed during steady playback.
pub(super) fn set_active(active: bool) {
    thread_local! {
        static STATE: Cell<State> = const { Cell::new(State::Idle) };
    }
    STATE.with(|state| match (state.get(), active) {
        (State::Idle, true) => {
            // Respect a host-set priority. If the OS declines, leave it alone
            // until the next transition instead of retrying on every callback.
            let raised = change(THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_ABOVE_NORMAL);
            state.set(if raised {
                State::Raised
            } else {
                State::Inherited
            });
        }
        (State::Raised, false) => {
            change(THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_NORMAL);
            state.set(State::Idle);
        }
        (State::Inherited, false) => state.set(State::Idle),
        _ => {}
    });
}

fn change(from: i32, to: i32) -> bool {
    // SAFETY: the current-thread pseudo-handle stays on this thread and
    // never needs closing. Both levels are documented thread priorities.
    unsafe {
        let thread = GetCurrentThread();
        GetThreadPriority(thread) == from && SetThreadPriority(thread, to) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Threading::THREAD_PRIORITY_BELOW_NORMAL;

    fn current() -> i32 {
        // SAFETY: the pseudo-handle is valid on the calling thread.
        unsafe { GetThreadPriority(GetCurrentThread()) }
    }

    #[test]
    fn playback_changes_only_the_calling_thread_and_restores_its_priority() {
        let original = current();
        std::thread::spawn(|| {
            assert_eq!(current(), THREAD_PRIORITY_NORMAL);
            for active in [true, true, false, false, true, false] {
                set_active(active);
                let expected = if active {
                    THREAD_PRIORITY_ABOVE_NORMAL
                } else {
                    THREAD_PRIORITY_NORMAL
                };
                assert_eq!(current(), expected);
            }
        })
        .join()
        .unwrap();
        assert_eq!(current(), original);
    }

    #[test]
    fn playback_respects_an_existing_priority_and_changes_by_the_host() {
        std::thread::spawn(|| {
            assert!(change(THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_BELOW_NORMAL));
            set_active(true);
            assert_eq!(current(), THREAD_PRIORITY_BELOW_NORMAL);
            set_active(false);
            assert_eq!(current(), THREAD_PRIORITY_BELOW_NORMAL);

            assert!(change(THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL));
            set_active(true);
            assert!(change(
                THREAD_PRIORITY_ABOVE_NORMAL,
                THREAD_PRIORITY_BELOW_NORMAL
            ));
            set_active(false);
            assert_eq!(current(), THREAD_PRIORITY_BELOW_NORMAL);
        })
        .join()
        .unwrap();
    }
}
