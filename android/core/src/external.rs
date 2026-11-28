use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crossbeam_channel::Sender;
use libloading::{Library, Symbol};
use parking_lot::{Mutex, RwLock};

use crate::app::{Event, ExternalBrowser};
use crate::list::{List, Value, ValueType};
use crate::manager::Manager;

pub type BrowserReadyCallback = extern "C" fn(u32);
pub type EventCallback = extern "C" fn(*const c_char, *mut CefList) -> c_int;
pub type CallbackList = Arc<Mutex<HashMap<String, EventCallback>>>;

pub const EXTERNAL_CONTINUE: c_int = 0;
pub const EXTERNAL_BREAK: c_int = 1;
pub const PLUGIN_API_VERSION: u32 = 2;

enum CefValue {
    Null,
    Bool(bool),
    Integer(i32),
    Double(f64),
    String(CString),
    List(Box<CefList>),
}

pub struct CefList {
    values: Vec<CefValue>,
}

fn to_cstring(value: &str) -> CString {
    CString::new(value.replace('\0', "")).unwrap_or_default()
}

impl CefList {
    fn new() -> CefList {
        CefList { values: Vec::new() }
    }

    pub fn from_list(list: &List) -> CefList {
        CefList {
            values: list
                .iter()
                .map(|value| match value {
                    Value::Null => CefValue::Null,
                    Value::Bool(value) => CefValue::Bool(*value),
                    Value::Integer(value) => CefValue::Integer(*value),
                    Value::Double(value) => CefValue::Double(*value),
                    Value::String(value) => CefValue::String(to_cstring(value)),
                    Value::List(list) => CefValue::List(Box::new(CefList::from_list(list))),
                })
                .collect(),
        }
    }

    pub fn to_list(&self) -> List {
        let mut list = List::new();

        for value in &self.values {
            list.push(match value {
                CefValue::Null => Value::Null,
                CefValue::Bool(value) => Value::Bool(*value),
                CefValue::Integer(value) => Value::Integer(*value),
                CefValue::Double(value) => Value::Double(*value),
                CefValue::String(value) => Value::String(value.to_string_lossy().into_owned()),
                CefValue::List(list) => Value::List(list.to_list()),
            });
        }

        list
    }

    fn set(&mut self, index: usize, value: CefValue) {
        if index >= self.values.len() {
            self.values.resize_with(index + 1, || CefValue::Null);
        }

        self.values[index] = value;
    }

    fn value_type(&self, index: usize) -> ValueType {
        match self.values.get(index) {
            None => ValueType::Invalid,
            Some(CefValue::Null) => ValueType::Null,
            Some(CefValue::Bool(_)) => ValueType::Bool,
            Some(CefValue::Integer(_)) => ValueType::Integer,
            Some(CefValue::Double(_)) => ValueType::Double,
            Some(CefValue::String(_)) => ValueType::String,
            Some(CefValue::List(_)) => ValueType::List,
        }
    }
}

struct ExternalManager {
    manager: Arc<Mutex<Manager>>,
    event_tx: Sender<Event>,
    callbacks: CallbackList,
    plugins: RwLock<Arc<Vec<ExtPlugin>>>,
    window_active: AtomicBool,
    ready: AtomicBool,
    plugins_loaded: AtomicBool,
}

static PLUGINS: RwLock<Option<Arc<ExternalManager>>> = RwLock::new(None);
static LIVE_LISTS: Mutex<Option<HashSet<usize>>> = Mutex::new(None);

fn register_list(list: *mut CefList) -> *mut CefList {
    LIVE_LISTS
        .lock()
        .get_or_insert_with(HashSet::new)
        .insert(list as usize);
    list
}

fn unregister_list(list: *mut CefList) -> bool {
    LIVE_LISTS
        .lock()
        .as_mut()
        .is_some_and(|lists| lists.remove(&(list as usize)))
}

unsafe fn take_list(list: *mut CefList) -> List {
    if list.is_null() {
        return List::new();
    }

    let copy = unsafe { (*list).to_list() };

    if unregister_list(list) {
        unsafe {
            drop(Box::from_raw(list));
        }
    }

    copy
}

struct ExtPlugin {
    #[allow(dead_code)]
    library: Library,
    initialize: Option<extern "C" fn(*mut InternalApi)>,
    mainloop: Option<extern "C" fn()>,
    dxreset: Option<extern "C" fn()>,
    connect: Option<extern "C" fn()>,
    disconnect: Option<extern "C" fn()>,
    quit: Option<extern "C" fn()>,
    browser_created: Option<extern "C" fn(u32, i32)>,
}

#[repr(C)]
pub struct InternalApi {
    cef_create_browser:
        unsafe extern "C" fn(id: u32, url: *const c_char, hidden: bool, focused: bool),
    cef_destroy_browser: unsafe extern "C" fn(id: u32),
    cef_hide_browser: unsafe extern "C" fn(id: u32, hide: bool),
    cef_focus_browser: unsafe extern "C" fn(id: u32, focus: bool),
    cef_create_list: unsafe extern "C" fn() -> *mut CefList,
    cef_emit_event: unsafe extern "C" fn(event: *const c_char, list: *mut CefList),
    cef_subscribe: unsafe extern "C" fn(event: *const c_char, callback: Option<EventCallback>),
    cef_input_available: unsafe extern "C" fn(browser: u32) -> bool,
    cef_ready: unsafe extern "C" fn() -> bool,
    cef_try_focus_browser: unsafe extern "C" fn(browser: u32) -> bool,
    cef_browser_exists: unsafe extern "C" fn(browser: u32) -> bool,
    cef_browser_ready: unsafe extern "C" fn(browser: u32) -> bool,
    cef_on_browser_ready:
        unsafe extern "C" fn(browser: u32, callback: Option<BrowserReadyCallback>),
    cef_gta_window_active: unsafe extern "C" fn() -> bool,

    api_version: u32,
    cef_list_size: unsafe extern "C" fn(list: *const CefList) -> usize,
    cef_list_get_type: unsafe extern "C" fn(list: *const CefList, index: usize) -> c_int,
    cef_list_get_bool: unsafe extern "C" fn(list: *const CefList, index: usize) -> bool,
    cef_list_get_integer: unsafe extern "C" fn(list: *const CefList, index: usize) -> i32,
    cef_list_get_double: unsafe extern "C" fn(list: *const CefList, index: usize) -> f64,
    cef_list_get_string:
        unsafe extern "C" fn(list: *const CefList, index: usize) -> *const c_char,
    cef_list_get_list: unsafe extern "C" fn(list: *mut CefList, index: usize) -> *mut CefList,
    cef_list_set_null: unsafe extern "C" fn(list: *mut CefList, index: usize),
    cef_list_set_bool: unsafe extern "C" fn(list: *mut CefList, index: usize, value: bool),
    cef_list_set_integer: unsafe extern "C" fn(list: *mut CefList, index: usize, value: i32),
    cef_list_set_double: unsafe extern "C" fn(list: *mut CefList, index: usize, value: f64),
    cef_list_set_string:
        unsafe extern "C" fn(list: *mut CefList, index: usize, value: *const c_char),
    cef_list_set_list:
        unsafe extern "C" fn(list: *mut CefList, index: usize, value: *mut CefList),
    cef_list_destroy: unsafe extern "C" fn(list: *mut CefList),
    cef_create_ext_browser: unsafe extern "C" fn(
        id: u32,
        texture: *const c_char,
        url: *const c_char,
        scale: i32,
    ),
    cef_append_to_object: unsafe extern "C" fn(id: u32, object_id: i32),
    cef_remove_from_object: unsafe extern "C" fn(id: u32, object_id: i32),
    cef_load_url: unsafe extern "C" fn(id: u32, url: *const c_char),
    cef_toggle_dev_tools: unsafe extern "C" fn(id: u32, enabled: bool),
    cef_always_listen_keys: unsafe extern "C" fn(id: u32, listen: bool),
    cef_set_audio_settings:
        unsafe extern "C" fn(id: u32, max_distance: f32, reference_distance: f32),
    cef_emit_server_event: unsafe extern "C" fn(event: *const c_char, list: *mut CefList),
}

fn make_api_struct() -> InternalApi {
    InternalApi {
        cef_create_browser,
        cef_destroy_browser,
        cef_hide_browser,
        cef_focus_browser,
        cef_create_list,
        cef_emit_event,
        cef_subscribe,
        cef_input_available,
        cef_ready,
        cef_try_focus_browser,
        cef_browser_exists,
        cef_browser_ready,
        cef_on_browser_ready,
        cef_gta_window_active,

        api_version: PLUGIN_API_VERSION,
        cef_list_size,
        cef_list_get_type,
        cef_list_get_bool,
        cef_list_get_integer,
        cef_list_get_double,
        cef_list_get_string,
        cef_list_get_list,
        cef_list_set_null,
        cef_list_set_bool,
        cef_list_set_integer,
        cef_list_set_double,
        cef_list_set_string,
        cef_list_set_list,
        cef_list_destroy,
        cef_create_ext_browser,
        cef_append_to_object,
        cef_remove_from_object,
        cef_load_url,
        cef_toggle_dev_tools,
        cef_always_listen_keys,
        cef_set_audio_settings,
        cef_emit_server_event,
    }
}

fn external() -> Option<Arc<ExternalManager>> {
    PLUGINS.read().clone()
}

pub fn initialize(event_tx: Sender<Event>, manager: Arc<Mutex<Manager>>) -> CallbackList {
    let callbacks = Arc::new(Mutex::new(HashMap::new()));

    let external = Arc::new(ExternalManager {
        manager,
        event_tx,
        callbacks: callbacks.clone(),
        plugins: RwLock::new(Arc::new(Vec::new())),
        window_active: AtomicBool::new(true),
        ready: AtomicBool::new(false),
        plugins_loaded: AtomicBool::new(false),
    });

    *PLUGINS.write() = Some(external);

    callbacks
}

pub fn load_plugins() {
    let Some(external) = external() else {
        return;
    };

    if external.plugins_loaded.swap(true, Ordering::SeqCst) {
        return;
    }

    let mut plugins = Vec::new();

    for path in plugin_candidates() {
        if let Some(plugin) = load_plugin(&path) {
            plugins.push(plugin);
        }
    }

    tracing::debug!(count = plugins.len(), "client plugins discovered");

    *external.plugins.write() = Arc::new(plugins);
}

fn plugin_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(native_dir) = crate::utils::native_lib_dir()
        && let Ok(entries) = std::fs::read_dir(&native_dir)
    {
        let mut found: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("libsampcef_plugin_") && name.ends_with(".so"))
            })
            .collect();

        found.sort();
        candidates.extend(found);
    }

    let plugins_dir = crate::utils::cef_dir().join("plugins");

    if !crate::current_config().external_plugins {
        if plugins_dir.is_dir() {
            tracing::warn!(
                path = %plugins_dir.display(),
                "plugins on external storage are ignored; set external_plugins in config.json to load them"
            );
        }

        return candidates;
    }

    if let Ok(entries) = std::fs::read_dir(&plugins_dir) {
        let mut found: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.to_string_lossy() == "so")
            })
            .collect();

        found.sort();

        for path in found {
            match stage_plugin(&path) {
                Some(staged) => candidates.push(staged),
                None => tracing::warn!(path = %path.display(), "cannot stage client plugin"),
            }
        }
    }

    candidates
}

fn stage_plugin(path: &Path) -> Option<PathBuf> {
    let internal = crate::utils::internal_dir()?;
    let target_dir = internal.join("sampcef").join("plugins");
    std::fs::create_dir_all(&target_dir).ok()?;

    let target = target_dir.join(path.file_name()?);
    let source_meta = std::fs::metadata(path).ok()?;
    let up_to_date = std::fs::metadata(&target)
        .ok()
        .zip(source_meta.modified().ok())
        .is_some_and(|(target_meta, source_time)| {
            target_meta.len() == source_meta.len()
                && target_meta.modified().ok().is_some_and(|time| time >= source_time)
        });

    if !up_to_date {
        std::fs::copy(path, &target).ok()?;
    }

    Some(target)
}

fn load_plugin(path: &Path) -> Option<ExtPlugin> {
    let library = match unsafe { Library::new(path.as_os_str()) } {
        Ok(library) => library,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "cannot load client plugin");
            return None;
        }
    };

    fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Option<T> {
        unsafe { library.get::<T>(name).ok().map(|symbol: Symbol<T>| *symbol) }
    }

    let plugin = ExtPlugin {
        initialize: symbol(&library, b"cef_initialize"),
        mainloop: symbol(&library, b"cef_samp_mainloop"),
        dxreset: symbol(&library, b"cef_dxreset"),
        connect: symbol(&library, b"cef_connect"),
        disconnect: symbol(&library, b"cef_disconnect"),
        quit: symbol(&library, b"cef_quit"),
        browser_created: symbol(&library, b"cef_browser_created"),
        library,
    };

    tracing::info!(path = %path.display(), "client plugin loaded");

    Some(plugin)
}

fn for_each_plugin(mut f: impl FnMut(&ExtPlugin)) {
    if let Some(ext) = external() {
        let plugins = ext.plugins.read().clone();

        for plugin in plugins.iter() {
            f(plugin);
        }
    }
}

pub fn call_mainloop() {
    for_each_plugin(|plugin| {
        if let Some(func) = plugin.mainloop {
            func();
        }
    });
}

pub fn call_dxreset() {
    for_each_plugin(|plugin| {
        if let Some(func) = plugin.dxreset {
            func();
        }
    });
}

pub fn call_initialize() {
    if let Some(ext) = external() {
        ext.ready.store(true, Ordering::SeqCst);
    }

    static API: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

    let api = *API.get_or_init(|| Box::into_raw(Box::new(make_api_struct())) as usize) as *mut InternalApi;

    for_each_plugin(|plugin| {
        if let Some(func) = plugin.initialize {
            func(api);
        }
    });
}

pub fn call_connect() {
    for_each_plugin(|plugin| {
        if let Some(func) = plugin.connect {
            func();
        }
    });
}

pub fn call_disconnect() {
    for_each_plugin(|plugin| {
        if let Some(func) = plugin.disconnect {
            func();
        }
    });
}

pub fn window_active(active: bool) {
    if let Some(ext) = external() {
        ext.window_active.store(active, Ordering::SeqCst);
    }
}

pub fn quit() {
    let Some(ext) = external() else {
        return;
    };

    let plugins = std::mem::take(&mut *ext.plugins.write());

    for plugin in plugins.iter() {
        if let Some(quit) = plugin.quit {
            quit();
        }
    }

    ext.ready.store(false, Ordering::SeqCst);
    PLUGINS.write().take();
}

pub fn browser_created(browser_id: u32, status_code: i32) {
    for_each_plugin(|plugin| {
        if let Some(func) = plugin.browser_created {
            func(browser_id, status_code);
        }
    });
}

pub fn dispatch_event(callbacks: &CallbackList, event_name: &str, args: &List) -> bool {
    let callback = callbacks.lock().get(event_name).copied();

    let Some(callback) = callback else {
        return false;
    };

    let name = to_cstring(event_name);
    let list = Box::into_raw(Box::new(CefList::from_list(args)));
    let result = callback(name.as_ptr(), list);

    unsafe {
        drop(Box::from_raw(list));
    }

    result == EXTERNAL_BREAK
}

unsafe fn read_str(value: *const c_char) -> Option<String> {
    if value.is_null() {
        return None;
    }

    Some(unsafe { CStr::from_ptr(value) }.to_string_lossy().into_owned())
}

unsafe extern "C" fn cef_create_browser(id: u32, url: *const c_char, hidden: bool, focused: bool) {
    let Some(url) = (unsafe { read_str(url) }) else {
        return;
    };

    if let Some(external) = external() {
        let event = Event::CreateBrowser {
            id,
            hidden,
            focused,
            url,
        };

        let _ = external.event_tx.send(event);
    }
}

unsafe extern "C" fn cef_destroy_browser(id: u32) {
    if let Some(external) = external() {
        external.manager.lock().close_browser(id);
    }
}

unsafe extern "C" fn cef_hide_browser(id: u32, hide: bool) {
    if let Some(external) = external() {
        let _ = external.event_tx.send(Event::HideBrowser(id, hide));
    }
}

unsafe extern "C" fn cef_focus_browser(id: u32, focus: bool) {
    if let Some(external) = external() {
        let _ = external.event_tx.send(Event::FocusBrowser(id, focus));
    }
}

unsafe extern "C" fn cef_create_list() -> *mut CefList {
    register_list(Box::into_raw(Box::new(CefList::new())))
}

unsafe extern "C" fn cef_emit_event(event: *const c_char, list: *mut CefList) {
    let Some(event) = (unsafe { read_str(event) }) else {
        return;
    };

    let list = unsafe { take_list(list) };

    if let Some(external) = external() {
        let _ = external.event_tx.send(Event::EmitEvent(event, list));
    }
}

unsafe extern "C" fn cef_emit_server_event(event: *const c_char, list: *mut CefList) {
    let Some(event) = (unsafe { read_str(event) }) else {
        return;
    };

    let list = unsafe { take_list(list) };

    if let Some(external) = external() {
        let arguments = crate::app::server_arguments(&list, 0);
        let _ = external
            .event_tx
            .send(Event::EmitEventOnServer(event, arguments));
    }
}

unsafe extern "C" fn cef_subscribe(event: *const c_char, callback: Option<EventCallback>) {
    let Some(callback) = callback else {
        return;
    };

    let Some(event) = (unsafe { read_str(event) }) else {
        return;
    };

    if let Some(external) = external() {
        external.callbacks.lock().insert(event, callback);
    }
}

unsafe extern "C" fn cef_input_available(browser: u32) -> bool {
    external()
        .map(|ext| ext.manager.lock().is_input_available(browser))
        .unwrap_or(false)
}

unsafe extern "C" fn cef_ready() -> bool {
    external()
        .map(|ext| ext.ready.load(Ordering::SeqCst))
        .unwrap_or(false)
}

unsafe extern "C" fn cef_try_focus_browser(browser: u32) -> bool {
    external()
        .map(|ext| {
            let mut manager = ext.manager.lock();

            if manager.is_input_available(browser) && manager.browser_exists(browser) {
                manager.browser_focus(browser, true);
                manager.focused() == Some(browser)
            } else {
                false
            }
        })
        .unwrap_or(false)
}

unsafe extern "C" fn cef_browser_exists(browser: u32) -> bool {
    external()
        .map(|ext| ext.manager.lock().browser_exists(browser))
        .unwrap_or(false)
}

unsafe extern "C" fn cef_browser_ready(browser: u32) -> bool {
    external()
        .map(|ext| ext.manager.lock().browser_ready(browser))
        .unwrap_or(false)
}

unsafe extern "C" fn cef_on_browser_ready(browser: u32, callback: Option<BrowserReadyCallback>) {
    let Some(callback) = callback else {
        return;
    };

    if let Some(ext) = external() {
        let call_now = ext.manager.lock().add_browser_ready(browser, callback);

        if call_now {
            callback(browser);
        }
    }
}

unsafe extern "C" fn cef_gta_window_active() -> bool {
    external()
        .map(|ext| ext.window_active.load(Ordering::SeqCst))
        .unwrap_or(false)
}

unsafe extern "C" fn cef_create_ext_browser(
    id: u32, texture: *const c_char, url: *const c_char, scale: i32,
) {
    let (Some(texture), Some(url)) = (unsafe { read_str(texture) }, unsafe { read_str(url) })
    else {
        return;
    };

    if let Some(external) = external() {
        let event = Event::CreateExternBrowser(ExternalBrowser {
            id,
            texture,
            url,
            scale,
        });

        let _ = external.event_tx.send(event);
    }
}

unsafe extern "C" fn cef_append_to_object(id: u32, object_id: i32) {
    if let Some(external) = external() {
        let _ = external.event_tx.send(Event::AppendToObject(id, object_id));
    }
}

unsafe extern "C" fn cef_remove_from_object(id: u32, object_id: i32) {
    if let Some(external) = external() {
        let _ = external.event_tx.send(Event::RemoveFromObject(id, object_id));
    }
}

unsafe extern "C" fn cef_load_url(id: u32, url: *const c_char) {
    let Some(url) = (unsafe { read_str(url) }) else {
        return;
    };

    if let Some(external) = external() {
        let _ = external.event_tx.send(Event::LoadUrl(id, url));
    }
}

unsafe extern "C" fn cef_toggle_dev_tools(id: u32, enabled: bool) {
    if let Some(external) = external() {
        let _ = external.event_tx.send(Event::ToggleDevTools(id, enabled));
    }
}

unsafe extern "C" fn cef_always_listen_keys(id: u32, listen: bool) {
    if let Some(external) = external() {
        let _ = external.event_tx.send(Event::AlwaysListenKeys(id, listen));
    }
}

unsafe extern "C" fn cef_set_audio_settings(id: u32, max_distance: f32, reference_distance: f32) {
    if let Some(external) = external() {
        let settings = crate::audio::BrowserAudioSettings {
            max_distance,
            reference_distance,
        };
        let _ = external.event_tx.send(Event::SetAudioSettings(id, settings));
    }
}

unsafe fn list_ref<'a>(list: *const CefList) -> Option<&'a CefList> {
    unsafe { list.as_ref() }
}

unsafe fn list_mut<'a>(list: *mut CefList) -> Option<&'a mut CefList> {
    unsafe { list.as_mut() }
}

unsafe extern "C" fn cef_list_size(list: *const CefList) -> usize {
    unsafe { list_ref(list) }.map(|list| list.values.len()).unwrap_or(0)
}

unsafe extern "C" fn cef_list_get_type(list: *const CefList, index: usize) -> c_int {
    unsafe { list_ref(list) }
        .map(|list| list.value_type(index) as c_int)
        .unwrap_or(ValueType::Invalid as c_int)
}

unsafe extern "C" fn cef_list_get_bool(list: *const CefList, index: usize) -> bool {
    match unsafe { list_ref(list) }.and_then(|list| list.values.get(index)) {
        Some(CefValue::Bool(value)) => *value,
        Some(CefValue::Integer(value)) => *value != 0,
        _ => false,
    }
}

unsafe extern "C" fn cef_list_get_integer(list: *const CefList, index: usize) -> i32 {
    match unsafe { list_ref(list) }.and_then(|list| list.values.get(index)) {
        Some(CefValue::Integer(value)) => *value,
        Some(CefValue::Bool(value)) => i32::from(*value),
        Some(CefValue::Double(value)) => *value as i32,
        _ => 0,
    }
}

unsafe extern "C" fn cef_list_get_double(list: *const CefList, index: usize) -> f64 {
    match unsafe { list_ref(list) }.and_then(|list| list.values.get(index)) {
        Some(CefValue::Double(value)) => *value,
        Some(CefValue::Integer(value)) => f64::from(*value),
        _ => 0.0,
    }
}

unsafe extern "C" fn cef_list_get_string(list: *const CefList, index: usize) -> *const c_char {
    static EMPTY: &[u8] = b"\0";

    match unsafe { list_ref(list) }.and_then(|list| list.values.get(index)) {
        Some(CefValue::String(value)) => value.as_ptr(),
        _ => EMPTY.as_ptr() as *const c_char,
    }
}

unsafe extern "C" fn cef_list_get_list(list: *mut CefList, index: usize) -> *mut CefList {
    match unsafe { list_mut(list) }.and_then(|list| list.values.get_mut(index)) {
        Some(CefValue::List(value)) => value.as_mut() as *mut CefList,
        _ => std::ptr::null_mut(),
    }
}

unsafe extern "C" fn cef_list_set_null(list: *mut CefList, index: usize) {
    if let Some(list) = unsafe { list_mut(list) } {
        list.set(index, CefValue::Null);
    }
}

unsafe extern "C" fn cef_list_set_bool(list: *mut CefList, index: usize, value: bool) {
    if let Some(list) = unsafe { list_mut(list) } {
        list.set(index, CefValue::Bool(value));
    }
}

unsafe extern "C" fn cef_list_set_integer(list: *mut CefList, index: usize, value: i32) {
    if let Some(list) = unsafe { list_mut(list) } {
        list.set(index, CefValue::Integer(value));
    }
}

unsafe extern "C" fn cef_list_set_double(list: *mut CefList, index: usize, value: f64) {
    if let Some(list) = unsafe { list_mut(list) } {
        list.set(index, CefValue::Double(value));
    }
}

unsafe extern "C" fn cef_list_set_string(list: *mut CefList, index: usize, value: *const c_char) {
    if let Some(list) = unsafe { list_mut(list) } {
        let value = if value.is_null() {
            CString::default()
        } else {
            unsafe { CStr::from_ptr(value) }.to_owned()
        };

        list.set(index, CefValue::String(value));
    }
}

unsafe extern "C" fn cef_list_set_list(list: *mut CefList, index: usize, value: *mut CefList) {
    if value.is_null() || value == list {
        return;
    }

    let child = Box::new(CefList::from_list(&unsafe { (*value).to_list() }));

    if let Some(target) = unsafe { list_mut(list) } {
        target.set(index, CefValue::List(child));
    }

    if unregister_list(value) {
        unsafe {
            drop(Box::from_raw(value));
        }
    }
}

unsafe extern "C" fn cef_list_destroy(list: *mut CefList) {
    if !list.is_null() && unregister_list(list) {
        unsafe {
            drop(Box::from_raw(list));
        }
    }
}
