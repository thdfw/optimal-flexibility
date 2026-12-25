//! Logging and the transition-matrix cache directory.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

pub const ROOT_LOGGER_NAME: &str = "optimal_flex";
const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Debug = 10,
    Info = 20,
    Warning = 30,
    Error = 40,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warning => "WARNING",
            Level::Error => "ERROR",
        }
    }
}

struct Sink {
    path: PathBuf,
    file: Option<File>,
}

static SINK: OnceLock<Mutex<Sink>> = OnceLock::new();
static LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);

fn log_level_from_env() -> Level {
    match std::env::var("OPTIMAL_FLEX_LOG_LEVEL")
        .unwrap_or_else(|_| "INFO".into())
        .to_uppercase()
        .as_str()
    {
        "DEBUG" => Level::Debug,
        "WARNING" | "WARN" => Level::Warning,
        "ERROR" | "CRITICAL" | "FATAL" => Level::Error,
        _ => Level::Info,
    }
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()))
}

fn resolve(path: PathBuf) -> PathBuf {
    fs::canonicalize(&path).unwrap_or(path)
}

/// Transition table cache: `~/.config/bruce/graph_optimizer`, under `BRUCE_BASE_PATH` when set.
pub fn config_dir() -> PathBuf {
    let root = std::env::var("BRUCE_BASE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home());
    resolve(root).join(".config").join("bruce").join("graph_optimizer")
}

fn default_log_dir() -> PathBuf {
    let base = std::env::var("OPTIMAL_FLEX_BASE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home());
    resolve(base)
        .join(".local")
        .join("state")
        .join("optimal-flexibility")
        .join("log")
}

/// Console and file logging at `log_level` (else `OPTIMAL_FLEX_LOG_LEVEL`) into `log_dir`.
pub fn setup_logging(log_level: Option<Level>, log_dir: Option<&Path>) {
    let level = log_level.unwrap_or_else(log_level_from_env);
    let directory = log_dir.map(Path::to_path_buf).unwrap_or_else(default_log_dir);
    let _ = fs::create_dir_all(&directory);
    let path = directory.join("optimal-flex.log");
    let file = OpenOptions::new().create(true).append(true).open(&path).ok();
    LEVEL.store(level as u8, Ordering::Relaxed);
    let sink = Sink { path, file };
    match SINK.get() {
        Some(existing) => *existing.lock().unwrap() = sink,
        None => {
            let _ = SINK.set(Mutex::new(sink));
        }
    }
}

#[derive(Clone)]
pub struct Logger {
    name: String,
}

pub fn get_logger(name: &str) -> Logger {
    if SINK.get().is_none() {
        setup_logging(None, None);
    }
    Logger {
        name: format!("{ROOT_LOGGER_NAME}.{name}"),
    }
}

impl Logger {
    pub fn root() -> Logger {
        if SINK.get().is_none() {
            setup_logging(None, None);
        }
        Logger {
            name: ROOT_LOGGER_NAME.into(),
        }
    }

    pub fn enabled(&self, level: Level) -> bool {
        SINK.get().is_some() && level as u8 >= LEVEL.load(Ordering::Relaxed)
    }

    fn log(&self, level: Level, message: &str) {
        if !self.enabled(level) {
            return;
        }
        let Some(sink) = SINK.get() else { return };
        let mut sink = sink.lock().unwrap();
        let asctime = chrono::Local::now().format("%Y-%m-%d %H:%M:%S,%3f");
        let line = format!("{asctime} [{}] {}: {message}\n", level.name(), self.name);
        eprint!("{line}");
        let too_big = sink
            .file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .is_some_and(|m| m.len() + line.len() as u64 >= MAX_LOG_BYTES);
        if too_big {
            sink.file = File::create(&sink.path).ok();
        }
        if let Some(file) = sink.file.as_mut() {
            let _ = file.write_all(line.as_bytes());
        }
    }

    pub fn debug(&self, message: &str) {
        self.log(Level::Debug, message)
    }
    pub fn info(&self, message: &str) {
        self.log(Level::Info, message)
    }
    pub fn warning(&self, message: &str) {
        self.log(Level::Warning, message)
    }
}
