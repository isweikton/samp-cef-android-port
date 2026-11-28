#![allow(clippy::missing_safety_doc)]

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::sync::atomic::{AtomicPtr, Ordering};

pub const CEF_EVENT_CONTINUE: c_int = 0;
pub const CEF_EVENT_BREAK: c_int = 1;

#[repr(C)]
pub struct cef_list_value_t {
    _private: [u8; 0],
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    Invalid = 0,
    Null = 1,
    Bool = 2,
    Integer = 3,
    Double = 4,
    String = 5,
    List = 8,
}

impl ValueType {
    fn from_raw(value: c_int) -> ValueType {
        match value {
            1 => ValueType::Null,
            2 => ValueType::Bool,
            3 => ValueType::Integer,
            4 => ValueType::Double,
            5 => ValueType::String,
            8 => ValueType::List,
            _ => ValueType::Invalid,
        }
    }
}

pub type BrowserReadyCallback = extern "C" fn(u32);
pub type EventCallback = extern "C" fn(*const c_char, *mut cef_list_value_t) -> c_int;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InternalApi {
    cef_create_browser:
        unsafe extern "C" fn(id: u32, url: *const c_char, hidden: bool, focused: bool),
    cef_destroy_browser: unsafe extern "C" fn(id: u32),
    cef_hide_browser: unsafe extern "C" fn(id: u32, hide: bool),
    cef_focus_browser: unsafe extern "C" fn(id: u32, focus: bool),
    cef_create_list: unsafe extern "C" fn() -> *mut cef_list_value_t,
    cef_emit_event: unsafe extern "C" fn(event: *const c_char, list: *mut cef_list_value_t),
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
    cef_list_size: unsafe extern "C" fn(list: *const cef_list_value_t) -> usize,
    cef_list_get_type: unsafe extern "C" fn(list: *const cef_list_value_t, index: usize) -> c_int,
    cef_list_get_bool: unsafe extern "C" fn(list: *const cef_list_value_t, index: usize) -> bool,
    cef_list_get_integer: unsafe extern "C" fn(list: *const cef_list_value_t, index: usize) -> i32,
    cef_list_get_double: unsafe extern "C" fn(list: *const cef_list_value_t, index: usize) -> f64,
    cef_list_get_string:
        unsafe extern "C" fn(list: *const cef_list_value_t, index: usize) -> *const c_char,
    cef_list_get_list:
        unsafe extern "C" fn(list: *mut cef_list_value_t, index: usize) -> *mut cef_list_value_t,
    cef_list_set_null: unsafe extern "C" fn(list: *mut cef_list_value_t, index: usize),
    cef_list_set_bool: unsafe extern "C" fn(list: *mut cef_list_value_t, index: usize, value: bool),
    cef_list_set_integer:
        unsafe extern "C" fn(list: *mut cef_list_value_t, index: usize, value: i32),
    cef_list_set_double:
        unsafe extern "C" fn(list: *mut cef_list_value_t, index: usize, value: f64),
    cef_list_set_string:
        unsafe extern "C" fn(list: *mut cef_list_value_t, index: usize, value: *const c_char),
    cef_list_set_list: unsafe extern "C" fn(
        list: *mut cef_list_value_t,
        index: usize,
        value: *mut cef_list_value_t,
    ),
    cef_list_destroy: unsafe extern "C" fn(list: *mut cef_list_value_t),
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
    cef_emit_server_event:
        unsafe extern "C" fn(event: *const c_char, list: *mut cef_list_value_t),
}

static API: AtomicPtr<InternalApi> = AtomicPtr::new(std::ptr::null_mut());

fn api() -> Option<&'static InternalApi> {
    let ptr = API.load(Ordering::Acquire);

    if ptr.is_null() {
        None
    } else {
        Some(unsafe { &*ptr })
    }
}

fn to_cstring(value: &str) -> CString {
    CString::new(value.replace('\0', "")).unwrap_or_default()
}

pub enum Value {
    Null,
    Bool(bool),
    Integer(i32),
    Double(f64),
    String(String),
    List(List),
}

pub struct ListRef {
    raw: *mut cef_list_value_t,
}

impl ListRef {
    pub unsafe fn from_raw(raw: *mut cef_list_value_t) -> Option<ListRef> {
        if raw.is_null() {
            None
        } else {
            Some(ListRef { raw })
        }
    }

    pub fn len(&self) -> usize {
        api()
            .map(|api| unsafe { (api.cef_list_size)(self.raw) })
            .unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get_type(&self, index: usize) -> ValueType {
        api()
            .map(|api| ValueType::from_raw(unsafe { (api.cef_list_get_type)(self.raw, index) }))
            .unwrap_or(ValueType::Invalid)
    }

    pub fn bool(&self, index: usize) -> bool {
        api()
            .map(|api| unsafe { (api.cef_list_get_bool)(self.raw, index) })
            .unwrap_or(false)
    }

    pub fn integer(&self, index: usize) -> i32 {
        api()
            .map(|api| unsafe { (api.cef_list_get_integer)(self.raw, index) })
            .unwrap_or(0)
    }

    pub fn double(&self, index: usize) -> f64 {
        api()
            .map(|api| unsafe { (api.cef_list_get_double)(self.raw, index) })
            .unwrap_or(0.0)
    }

    pub fn string(&self, index: usize) -> String {
        api()
            .map(|api| unsafe {
                let ptr = (api.cef_list_get_string)(self.raw, index);

                if ptr.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(ptr).to_string_lossy().into_owned()
                }
            })
            .unwrap_or_default()
    }

    pub fn list(&self, index: usize) -> Option<ListRef> {
        let api = api()?;
        let raw = unsafe { (api.cef_list_get_list)(self.raw, index) };
        unsafe { ListRef::from_raw(raw) }
    }

    pub fn value(&self, index: usize) -> Value {
        match self.get_type(index) {
            ValueType::Bool => Value::Bool(self.bool(index)),
            ValueType::Integer => Value::Integer(self.integer(index)),
            ValueType::Double => Value::Double(self.double(index)),
            ValueType::String => Value::String(self.string(index)),
            ValueType::List => match self.list(index) {
                Some(list) => {
                    let mut owned = List::new();

                    if let Some(owned) = owned.as_mut() {
                        for child in 0..list.len() {
                            owned.set(child, list.value(child));
                        }
                    }

                    owned.map(Value::List).unwrap_or(Value::Null)
                }
                None => Value::Null,
            },
            _ => Value::Null,
        }
    }

    pub fn as_raw(&self) -> *mut cef_list_value_t {
        self.raw
    }
}

pub struct List {
    raw: *mut cef_list_value_t,
}

impl List {
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> Option<List> {
        let api = api()?;
        let raw = unsafe { (api.cef_create_list)() };

        if raw.is_null() {
            None
        } else {
            Some(List { raw })
        }
    }

    pub fn view(&self) -> ListRef {
        ListRef { raw: self.raw }
    }

    pub fn set(&mut self, index: usize, value: Value) {
        let Some(api) = api() else {
            return;
        };

        unsafe {
            match value {
                Value::Null => (api.cef_list_set_null)(self.raw, index),
                Value::Bool(value) => (api.cef_list_set_bool)(self.raw, index, value),
                Value::Integer(value) => (api.cef_list_set_integer)(self.raw, index, value),
                Value::Double(value) => (api.cef_list_set_double)(self.raw, index, value),
                Value::String(value) => {
                    let value = to_cstring(&value);
                    (api.cef_list_set_string)(self.raw, index, value.as_ptr());
                }
                Value::List(list) => {
                    (api.cef_list_set_list)(self.raw, index, list.into_raw());
                }
            }
        }
    }

    pub fn push(&mut self, value: Value) {
        let index = self.view().len();
        self.set(index, value);
    }

    pub fn into_raw(self) -> *mut cef_list_value_t {
        let raw = self.raw;
        std::mem::forget(self);
        raw
    }
}

impl Drop for List {
    fn drop(&mut self) {
        if let Some(api) = api() {
            unsafe { (api.cef_list_destroy)(self.raw) }
        }
    }
}

pub struct CefApi;

impl CefApi {
    pub unsafe fn initialize(api: *mut InternalApi) {
        if api.is_null() {
            return;
        }

        let boxed = Box::new(unsafe { *api });
        let previous = API.swap(Box::into_raw(boxed), Ordering::AcqRel);

        if !previous.is_null() {
            unsafe {
                drop(Box::from_raw(previous));
            }
        }
    }

    pub fn uninitialize() {
        let previous = API.swap(std::ptr::null_mut(), Ordering::AcqRel);

        if !previous.is_null() {
            unsafe {
                drop(Box::from_raw(previous));
            }
        }
    }

    pub fn api_version() -> u32 {
        api().map(|api| api.api_version).unwrap_or(0)
    }

    pub fn create_browser(id: u32, url: &str, hidden: bool, focused: bool) {
        if let Some(api) = api() {
            let url = to_cstring(url);
            unsafe { (api.cef_create_browser)(id, url.as_ptr(), hidden, focused) }
        }
    }

    pub fn create_ext_browser(id: u32, texture: &str, url: &str, scale: i32) {
        if let Some(api) = api() {
            let texture = to_cstring(texture);
            let url = to_cstring(url);
            unsafe { (api.cef_create_ext_browser)(id, texture.as_ptr(), url.as_ptr(), scale) }
        }
    }

    pub fn destroy_browser(id: u32) {
        if let Some(api) = api() {
            unsafe { (api.cef_destroy_browser)(id) }
        }
    }

    pub fn hide_browser(id: u32, hide: bool) {
        if let Some(api) = api() {
            unsafe { (api.cef_hide_browser)(id, hide) }
        }
    }

    pub fn focus_browser(id: u32, focus: bool) {
        if let Some(api) = api() {
            unsafe { (api.cef_focus_browser)(id, focus) }
        }
    }

    pub fn create_list() -> Option<List> {
        List::new()
    }

    pub fn emit_event(event: &str, args: List) {
        if let Some(api) = api() {
            let event = to_cstring(event);
            unsafe { (api.cef_emit_event)(event.as_ptr(), args.into_raw()) }
        }
    }

    pub fn emit_server_event(event: &str, args: List) {
        if let Some(api) = api() {
            let event = to_cstring(event);
            unsafe { (api.cef_emit_server_event)(event.as_ptr(), args.into_raw()) }
        }
    }

    pub fn subscribe(event: &str, callback: EventCallback) {
        if let Some(api) = api() {
            let event = to_cstring(event);
            unsafe { (api.cef_subscribe)(event.as_ptr(), Some(callback)) }
        }
    }

    pub fn is_input_available(browser: u32) -> bool {
        api()
            .map(|api| unsafe { (api.cef_input_available)(browser) })
            .unwrap_or(false)
    }

    pub fn is_ready() -> bool {
        api().map(|api| unsafe { (api.cef_ready)() }).unwrap_or(false)
    }

    pub fn try_focus_browser(browser: u32) -> bool {
        api()
            .map(|api| unsafe { (api.cef_try_focus_browser)(browser) })
            .unwrap_or(false)
    }

    pub fn browser_exists(browser: u32) -> bool {
        api()
            .map(|api| unsafe { (api.cef_browser_exists)(browser) })
            .unwrap_or(false)
    }

    pub fn browser_ready(browser: u32) -> bool {
        api()
            .map(|api| unsafe { (api.cef_browser_ready)(browser) })
            .unwrap_or(false)
    }

    pub fn on_browser_ready(browser: u32, callback: BrowserReadyCallback) {
        if let Some(api) = api() {
            unsafe { (api.cef_on_browser_ready)(browser, Some(callback)) }
        }
    }

    pub fn is_window_active() -> bool {
        api()
            .map(|api| unsafe { (api.cef_gta_window_active)() })
            .unwrap_or(false)
    }

    pub fn append_to_object(browser: u32, object_id: i32) {
        if let Some(api) = api() {
            unsafe { (api.cef_append_to_object)(browser, object_id) }
        }
    }

    pub fn remove_from_object(browser: u32, object_id: i32) {
        if let Some(api) = api() {
            unsafe { (api.cef_remove_from_object)(browser, object_id) }
        }
    }

    pub fn load_url(browser: u32, url: &str) {
        if let Some(api) = api() {
            let url = to_cstring(url);
            unsafe { (api.cef_load_url)(browser, url.as_ptr()) }
        }
    }

    pub fn toggle_dev_tools(browser: u32, enabled: bool) {
        if let Some(api) = api() {
            unsafe { (api.cef_toggle_dev_tools)(browser, enabled) }
        }
    }

    pub fn always_listen_keys(browser: u32, listen: bool) {
        if let Some(api) = api() {
            unsafe { (api.cef_always_listen_keys)(browser, listen) }
        }
    }

    pub fn set_audio_settings(browser: u32, max_distance: f32, reference_distance: f32) {
        if let Some(api) = api() {
            unsafe { (api.cef_set_audio_settings)(browser, max_distance, reference_distance) }
        }
    }
}
