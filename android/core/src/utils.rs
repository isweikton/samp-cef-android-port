use std::path::PathBuf;

use parking_lot::RwLock;

#[derive(Debug, Clone, Default)]
struct Paths {
    game_dir: Option<PathBuf>,
    internal_dir: Option<PathBuf>,
    native_lib_dir: Option<PathBuf>,
}

static PATHS: RwLock<Paths> = RwLock::new(Paths {
    game_dir: None,
    internal_dir: None,
    native_lib_dir: None,
});

pub fn set_game_dir(path: PathBuf) {
    PATHS.write().game_dir = Some(path);
}

pub fn set_runtime_dirs(internal_dir: PathBuf, native_lib_dir: PathBuf) {
    let mut paths = PATHS.write();
    paths.internal_dir = Some(internal_dir);
    paths.native_lib_dir = Some(native_lib_dir);
}

pub fn game_dir() -> PathBuf {
    PATHS
        .read()
        .game_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn has_game_dir() -> bool {
    PATHS.read().game_dir.is_some()
}

pub fn cef_dir() -> PathBuf {
    game_dir().join("cef")
}

pub fn assets_dir() -> PathBuf {
    cef_dir().join("assets")
}

pub fn internal_dir() -> Option<PathBuf> {
    PATHS.read().internal_dir.clone()
}

pub fn native_lib_dir() -> Option<PathBuf> {
    PATHS.read().native_lib_dir.clone()
}

pub fn handle_result<T, E: std::fmt::Display>(result: Result<T, E>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::error!(%error, "operation failed");
            None
        }
    }
}

pub fn distance(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];

    (dx * dx + dy * dy + dz * dz).sqrt()
}
