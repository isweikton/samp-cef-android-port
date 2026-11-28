use std::os::raw::c_int;

use parking_lot::RwLock;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostCallbacks {
    pub size: u32,
    pub object_position: Option<unsafe extern "C" fn(object_id: i32, xyz: *mut f32) -> c_int>,
    pub input_blocked: Option<unsafe extern "C" fn(blocked: c_int)>,
    pub browser_destroyed: Option<unsafe extern "C" fn(browser_id: u32)>,
    pub browser_created: Option<unsafe extern "C" fn(browser_id: u32, status_code: i32)>,
}

static HOST: RwLock<Option<HostCallbacks>> = RwLock::new(None);

pub fn set(host: Option<HostCallbacks>) {
    *HOST.write() = host;
}

fn get() -> Option<HostCallbacks> {
    *HOST.read()
}

pub fn object_position(object_id: i32) -> Option<[f32; 3]> {
    let callback = get()?.object_position?;
    let mut position = [0.0f32; 3];

    let found = unsafe { callback(object_id, position.as_mut_ptr()) };

    if found != 0 && position.iter().all(|value| value.is_finite()) {
        Some(position)
    } else {
        None
    }
}

pub fn input_blocked(blocked: bool) {
    if let Some(callback) = get().and_then(|host| host.input_blocked) {
        unsafe { callback(c_int::from(blocked)) }
    }
}

pub fn browser_destroyed(browser_id: u32) {
    if let Some(callback) = get().and_then(|host| host.browser_destroyed) {
        unsafe { callback(browser_id) }
    }
}

pub fn browser_created(browser_id: u32, status_code: i32) {
    if let Some(callback) = get().and_then(|host| host.browser_created) {
        unsafe { callback(browser_id, status_code) }
    }
}
