use std::fmt;
use std::sync::OnceLock;

/// Log severity level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Verbose tracing output for fine-grained emulation details.
    Trace,
    /// Informational messages about normal emulator operation.
    Info,
    /// Warnings about unexpected or potentially incorrect conditions.
    Warn,
}

/// Process-wide receiver for messages from every machine.
///
/// The core calls the sink synchronously on the emitting thread. Copy or
/// format the borrowed arguments inside [`Self::log`] if you need them later.
///
/// # Examples
///
/// ```
/// use std::fmt;
/// use vibe_emu_core::diagnostics::{Level, LogSink, has_log_sink, try_set_log_sink};
///
/// struct PrintSink;
///
/// impl LogSink for PrintSink {
///     fn log(&self, level: Level, target: &'static str, args: fmt::Arguments) {
///         eprintln!("[{target}] {level:?}: {args}");
///     }
/// }
///
/// assert!(try_set_log_sink(Box::new(PrintSink)).is_ok());
/// assert!(has_log_sink());
/// assert!(try_set_log_sink(Box::new(PrintSink)).is_err());
/// ```
pub trait LogSink: Send + Sync + 'static {
    /// Receive a single log message at the given severity `level` from `target`.
    fn log(&self, level: Level, target: &'static str, args: fmt::Arguments);
}

static LOG_SINK: OnceLock<Box<dyn LogSink>> = OnceLock::new();

/// Install a [`LogSink`] for the lifetime of the process.
///
/// # Errors
///
/// Returns the supplied sink unchanged if another sink is already installed.
pub fn try_set_log_sink(sink: Box<dyn LogSink>) -> Result<(), Box<dyn LogSink>> {
    LOG_SINK.set(sink)
}

/// Returns `true` if a global log sink has been installed.
pub fn has_log_sink() -> bool {
    log_sink().is_some()
}

pub(crate) fn log_sink() -> Option<&'static dyn LogSink> {
    LOG_SINK.get().map(Box::as_ref)
}
