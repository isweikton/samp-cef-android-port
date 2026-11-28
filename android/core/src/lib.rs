#![allow(non_snake_case)]
#![allow(clippy::missing_safety_doc)]

use std::path::PathBuf;

use jni::JNIEnv;
use jni::objects::{JByteBuffer, JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jstring};
use parking_lot::RwLock;

pub mod app;
pub mod assets;
pub mod audio;
pub mod config;
pub mod external;
pub mod ffi;
pub mod frames;
pub mod host;
pub mod java;
pub mod list;
pub mod logging;
pub mod manager;
pub mod network;
pub mod static_cell;
pub mod utils;

use crate::app::Event;
use crate::config::ClientConfig;
use crate::list::{List, Value};

static CONFIG: RwLock<Option<ClientConfig>> = RwLock::new(None);

pub fn configure_from_disk() {
    if !utils::has_game_dir() {
        return;
    }

    let config_path = utils::cef_dir().join("config.json");
    let (config, warning) = config::read_config(&config_path);
    let level = config::parse_log_level(&config.log_level)
        .unwrap_or(tracing_subscriber::filter::LevelFilter::INFO);

    logging::set_level(level);

    let first = CONFIG.read().is_none();

    if first {
        let log_path = utils::game_dir().join("cef_client.log");
        logging::open_file(&log_path);

        tracing::info!(
            level = %level,
            config = %config_path.display(),
            log = %log_path.display(),
            "logging initialized"
        );
    }

    if let Some(warning) = warning {
        tracing::warn!(reason = %warning, "configuration fallback applied");
    }

    java::configure(&config.to_json());
    *CONFIG.write() = Some(config);
}

pub fn current_config() -> ClientConfig {
    CONFIG.read().clone().unwrap_or_default()
}

fn read_jstring(env: &mut JNIEnv, value: &JString) -> Option<String> {
    if value.is_null() {
        return None;
    }

    env.get_string(value).ok().map(Into::into)
}

fn make_jstring(env: &mut JNIEnv, value: &str) -> jstring {
    env.new_string(value)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn flag_argument(json: &str) -> Option<bool> {
    let list = List::from_js_json(json)?;

    if list.len() != 1 {
        return None;
    }

    Some(match list.get(0) {
        Some(Value::Integer(value)) => *value == 1,
        Some(Value::Bool(value)) => *value,
        _ => false,
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeAttach(
    mut env: JNIEnv, class: JClass, game_dir: JString, internal_dir: JString,
    native_lib_dir: JString,
) -> jboolean {
    logging::initialize();

    let game_dir = read_jstring(&mut env, &game_dir);
    let internal_dir = read_jstring(&mut env, &internal_dir);
    let native_lib_dir = read_jstring(&mut env, &native_lib_dir);

    if let (Some(internal_dir), Some(native_lib_dir)) = (internal_dir, native_lib_dir) {
        utils::set_runtime_dirs(PathBuf::from(internal_dir), PathBuf::from(native_lib_dir));
    }

    if !utils::has_game_dir()
        && let Some(game_dir) = game_dir
    {
        utils::set_game_dir(PathBuf::from(game_dir));
    }

    if !java::attach(&mut env, &class) {
        return JNI_FALSE;
    }

    if CONFIG.read().is_none() {
        configure_from_disk();
    } else {
        java::configure(&current_config().to_json());
    }

    tracing::debug!("java runtime attached");
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeDetach(_env: JNIEnv, _class: JClass) {
    java::detach();
    app::send_event(Event::RuntimeDetached);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeOnPageStarted(
    _env: JNIEnv, _class: JClass, id: jint,
) {
    app::send_event(Event::PageStarted(id as u32));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeOnPageFinished(
    _env: JNIEnv, _class: JClass, id: jint, status_code: jint,
) {
    app::send_event(Event::PageFinished(id as u32, status_code));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeOnJsMessage(
    mut env: JNIEnv, _class: JClass, id: jint, kind: jint, json: JString,
) {
    let Some(json) = read_jstring(&mut env, &json) else {
        return;
    };

    let id = id as u32;

    match kind {
        0 => {
            if let Some(list) = List::from_js_json(&json)
                && !list.is_empty()
            {
                app::send_event(Event::JsEmit(id, list));
            }
        }

        1 => {
            if let Some(focus) = flag_argument(&json) {
                app::send_event(Event::FocusBrowser(id, focus));
            }
        }

        2 => {
            if let Some(hide) = flag_argument(&json) {
                app::send_event(Event::HideBrowser(id, hide));
            }
        }

        _ => (),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeOnFrame(
    env: JNIEnv, _class: JClass, id: jint, buffer: JByteBuffer, width: jint, height: jint,
    row_stride: jint, pixel_stride: jint,
) {
    if width <= 0 || height <= 0 || row_stride <= 0 || pixel_stride <= 0 {
        return;
    }

    let Ok(address) = env.get_direct_buffer_address(&buffer) else {
        return;
    };

    let Ok(capacity) = env.get_direct_buffer_capacity(&buffer) else {
        return;
    };

    if address.is_null() {
        return;
    }

    let source = unsafe { std::slice::from_raw_parts(address, capacity) };

    frames::store(
        id as u32,
        source,
        width as usize,
        height as usize,
        row_stride as usize,
        pixel_stride as usize,
    );
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeResolveUrl(
    mut env: JNIEnv, _class: JClass, url: JString,
) -> jstring {
    let url = read_jstring(&mut env, &url).unwrap_or_default();
    let resolved = assets::resolve_webview_url(&url);

    make_jstring(&mut env, &resolved)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeIsAssetUrl(
    mut env: JNIEnv, _class: JClass, url: JString,
) -> jboolean {
    let url = read_jstring(&mut env, &url).unwrap_or_default();

    if assets::is_asset_request(&url) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeResolveAsset(
    mut env: JNIEnv, _class: JClass, method: JString, url: JString,
) -> jstring {
    let method = read_jstring(&mut env, &method).unwrap_or_else(|| "GET".to_owned());
    let url = read_jstring(&mut env, &url).unwrap_or_default();
    let response = assets::resolve_asset_request(&method, &url);

    tracing::trace!(
        status = response.status_code,
        mime_type = response.content_type.mime_type,
        url = %url,
        "asset response prepared"
    );

    make_jstring(&mut env, &response.encode())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeSetWindowActive(
    _env: JNIEnv, _class: JClass, active: jboolean,
) {
    let active = active != JNI_FALSE;
    external::window_active(active);
    app::send_event(Event::WindowActive(active));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sampcef_SampCef_nativeLog(
    mut env: JNIEnv, _class: JClass, level: jint, message: JString,
) {
    if let Some(message) = read_jstring(&mut env, &message) {
        logging::java_log(level, &message);
    }
}
