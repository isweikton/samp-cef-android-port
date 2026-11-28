use std::ffi::CString;
use std::fs::File;
use std::io::{self, Write};
use std::os::raw::{c_char, c_int};
use std::path::Path;
use std::sync::Once;
use std::sync::atomic::{AtomicU8, Ordering};

use parking_lot::Mutex;
use tracing::{Level, Metadata};
use tracing_subscriber::filter::{LevelFilter, filter_fn};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const TAG: &[u8] = b"sampcef\0";

const ANDROID_LOG_VERBOSE: c_int = 2;
const ANDROID_LOG_DEBUG: c_int = 3;
const ANDROID_LOG_INFO: c_int = 4;
const ANDROID_LOG_WARN: c_int = 5;
const ANDROID_LOG_ERROR: c_int = 6;

#[cfg(target_os = "android")]
#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

#[cfg(not(target_os = "android"))]
unsafe fn __android_log_write(_prio: c_int, _tag: *const c_char, _text: *const c_char) -> c_int {
    0
}

static INIT: Once = Once::new();
static MAX_LEVEL: AtomicU8 = AtomicU8::new(3);
static LOG_FILE: Mutex<Option<File>> = Mutex::new(None);

fn level_rank(level: &Level) -> u8 {
    match *level {
        Level::ERROR => 1,
        Level::WARN => 2,
        Level::INFO => 3,
        Level::DEBUG => 4,
        Level::TRACE => 5,
    }
}

fn filter_rank(filter: LevelFilter) -> u8 {
    match filter.into_level() {
        None => 0,
        Some(level) => level_rank(&level),
    }
}

fn enabled(metadata: &Metadata) -> bool {
    let target = metadata.target();
    let ours = target.starts_with("sampcef") || target.starts_with("cef_network");
    let rank = level_rank(metadata.level());

    if ours {
        rank <= MAX_LEVEL.load(Ordering::Relaxed)
    } else {
        rank <= 2
    }
}

pub struct LogWriter {
    priority: c_int,
    buffer: Vec<u8>,
}

impl Write for LogWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for LogWriter {
    fn drop(&mut self) {
        if self.buffer.is_empty() {
            return;
        }

        if let Some(file) = LOG_FILE.lock().as_mut() {
            let _ = file.write_all(&self.buffer);
        }

        while self.buffer.last().is_some_and(|byte| *byte == b'\n' || *byte == b'\r') {
            self.buffer.pop();
        }

        self.buffer.retain(|byte| *byte != 0);

        if let Ok(text) = CString::new(std::mem::take(&mut self.buffer)) {
            unsafe {
                __android_log_write(self.priority, TAG.as_ptr() as *const c_char, text.as_ptr());
            }
        }
    }
}

pub struct LogMakeWriter;

impl<'a> MakeWriter<'a> for LogMakeWriter {
    type Writer = LogWriter;

    fn make_writer(&'a self) -> Self::Writer {
        LogWriter {
            priority: ANDROID_LOG_INFO,
            buffer: Vec::new(),
        }
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Self::Writer {
        let priority = match *meta.level() {
            Level::ERROR => ANDROID_LOG_ERROR,
            Level::WARN => ANDROID_LOG_WARN,
            Level::INFO => ANDROID_LOG_INFO,
            Level::DEBUG => ANDROID_LOG_DEBUG,
            Level::TRACE => ANDROID_LOG_VERBOSE,
        };

        LogWriter {
            priority,
            buffer: Vec::new(),
        }
    }
}

pub fn initialize() {
    INIT.call_once(|| {
        let format = tracing_subscriber::fmt::layer()
            .compact()
            .with_ansi(false)
            .with_file(true)
            .with_line_number(true)
            .with_thread_ids(true)
            .with_thread_names(true)
            .with_writer(LogMakeWriter);

        let _ = tracing_subscriber::registry()
            .with(filter_fn(enabled))
            .with(format)
            .try_init();
    });
}

pub fn set_level(level: LevelFilter) {
    MAX_LEVEL.store(filter_rank(level), Ordering::Relaxed);
}

pub fn open_file(path: &Path) {
    match File::create(path) {
        Ok(file) => *LOG_FILE.lock() = Some(file),
        Err(error) => tracing::warn!(path = %path.display(), %error, "cannot create log file"),
    }
}

pub fn java_log(level: i32, message: &str) {
    match level {
        1 => tracing::error!(target: "sampcef::java", "{message}"),
        2 => tracing::warn!(target: "sampcef::java", "{message}"),
        3 => tracing::info!(target: "sampcef::java", "{message}"),
        4 => tracing::debug!(target: "sampcef::java", "{message}"),
        _ => tracing::trace!(target: "sampcef::java", "{message}"),
    }
}
