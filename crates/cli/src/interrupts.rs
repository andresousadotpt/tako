use libc::{SIGINT, SIGQUIT, c_int, sighandler_t};

const SIGNALS: [c_int; 2] = [SIGINT, SIGQUIT];

pub struct IgnoredInterrupts {
    previous: [sighandler_t; 2],
}

impl IgnoredInterrupts {
    pub fn new() -> IgnoredInterrupts {
        IgnoredInterrupts {
            previous: SIGNALS
                .map(|signal| set_handler(signal, do_nothing as *const () as sighandler_t)),
        }
    }
}

impl Drop for IgnoredInterrupts {
    fn drop(&mut self) {
        for (signal, handler) in SIGNALS.into_iter().zip(self.previous) {
            set_handler(signal, handler);
        }
    }
}

extern "C" fn do_nothing(_signal: c_int) {}

fn set_handler(signal: c_int, handler: sighandler_t) -> sighandler_t {
    unsafe { libc::signal(signal, handler) }
}
