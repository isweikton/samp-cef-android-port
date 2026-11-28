use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::path::PathBuf;

use crate::app::{self, GameState};
use crate::audio::Listener;
use crate::host::HostCallbacks;

fn with_manager<T>(default: T, f: impl FnOnce(&mut crate::manager::Manager) -> T) -> T {
    match app::manager() {
        Some(manager) => {
            let mut manager = manager.lock();
            f(&mut manager)
        }
        None => default,
    }
}

unsafe fn read_vec3(ptr: *const f32) -> Option<[f32; 3]> {
    if ptr.is_null() {
        return None;
    }

    let slice = unsafe { std::slice::from_raw_parts(ptr, 3) };
    Some([slice[0], slice[1], slice[2]])
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampcef_initialize(game_dir: *const c_char, host: *const HostCallbacks) -> c_int {
    crate::logging::initialize();

    if !game_dir.is_null() {
        let dir = unsafe { CStr::from_ptr(game_dir) }.to_string_lossy().into_owned();
        crate::utils::set_game_dir(PathBuf::from(dir));
    }

    if !host.is_null() {
        let mut callbacks = HostCallbacks {
            size: 0,
            object_position: None,
            input_blocked: None,
            browser_destroyed: None,
            browser_created: None,
        };

        let declared = unsafe { (*host).size } as usize;
        let count = declared.min(std::mem::size_of::<HostCallbacks>());

        unsafe {
            std::ptr::copy_nonoverlapping(
                host as *const u8,
                &mut callbacks as *mut HostCallbacks as *mut u8,
                count,
            );
        }

        callbacks.size = count as u32;
        crate::host::set(Some(callbacks));
    }

    crate::configure_from_disk();

    c_int::from(app::initialize())
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_shutdown() {
    app::uninitialize();
    crate::host::set(None);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampcef_connect(host: *const c_char, game_port: u16) {
    if host.is_null() {
        app::set_server(None);
        return;
    }

    let host = unsafe { CStr::from_ptr(host) }.to_string_lossy().trim().to_owned();

    if host.is_empty() || game_port == 0 {
        app::set_server(None);
    } else {
        app::set_server(Some((host, game_port)));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_disconnect() {
    app::request_disconnect();
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_process() {
    app::mainloop();
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_set_game_state(menu_active: c_int, sfx_volume: f32, input_active: c_int) {
    app::set_game_state(GameState {
        menu_active: menu_active != 0,
        sfx_volume: if sfx_volume.is_finite() {
            sfx_volume.clamp(0.0, 1.0)
        } else {
            1.0
        },
        input_active: input_active != 0,
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampcef_set_listener(
    position: *const f32, front: *const f32, up: *const f32, velocity: *const f32,
) {
    let Some(position) = (unsafe { read_vec3(position) }) else {
        return;
    };

    let listener = Listener {
        position,
        front: unsafe { read_vec3(front) }.unwrap_or([0.0, 1.0, 0.0]),
        up: unsafe { read_vec3(up) }.unwrap_or([0.0, 0.0, 1.0]),
        velocity: unsafe { read_vec3(velocity) }.unwrap_or([0.0; 3]),
    };

    app::set_listener(listener);
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_set_window_active(active: c_int) {
    app::send_event(app::Event::WindowActive(active != 0));
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_input_blocked() -> c_int {
    with_manager(0, |manager| c_int::from(manager.is_input_blocked()))
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_input_available(browser: u32) -> c_int {
    with_manager(0, |manager| c_int::from(manager.is_input_available(browser)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampcef_object_browsers(object_id: i32, out: *mut u32, capacity: c_int) -> c_int {
    let browsers = with_manager(Vec::new(), |manager| manager.object_browsers(object_id));

    if !out.is_null() && capacity > 0 {
        let count = browsers.len().min(capacity as usize);
        unsafe {
            std::ptr::copy_nonoverlapping(browsers.as_ptr(), out, count);
        }
    }

    browsers.len().min(c_int::MAX as usize) as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampcef_attached_objects(out: *mut i32, capacity: c_int) -> c_int {
    let objects = with_manager(Vec::new(), |manager| manager.attached_objects());

    if !out.is_null() && capacity > 0 {
        let count = objects.len().min(capacity as usize);
        unsafe {
            std::ptr::copy_nonoverlapping(objects.as_ptr(), out, count);
        }
    }

    objects.len().min(c_int::MAX as usize) as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampcef_browser_texture(
    browser: u32, out: *mut c_char, capacity: c_int, scale: *mut i32,
) -> c_int {
    let Some((texture, browser_scale)) = with_manager(None, |manager| {
        manager
            .external_client(browser)
            .map(|client| (client.texture.clone(), client.scale))
    }) else {
        return -1;
    };

    if !scale.is_null() {
        unsafe {
            *scale = browser_scale;
        }
    }

    let bytes = texture.as_bytes();

    if !out.is_null() && capacity > 0 {
        let count = bytes.len().min(capacity as usize - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, out, count);
            *out.add(count) = 0;
        }
    }

    bytes.len().min(c_int::MAX as usize) as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampcef_browser_attach_texture(
    browser: u32, raster_width: c_int, raster_height: c_int, out_width: *mut c_int,
    out_height: *mut c_int,
) -> c_int {
    if raster_width <= 0 || raster_height <= 0 {
        return 0;
    }

    let Some((width, height)) = with_manager(None, |manager| {
        manager.attach_texture(browser, raster_width, raster_height)
    }) else {
        return 0;
    };

    unsafe {
        if !out_width.is_null() {
            *out_width = width.min(c_int::MAX as usize) as c_int;
        }

        if !out_height.is_null() {
            *out_height = height.min(c_int::MAX as usize) as c_int;
        }
    }

    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampcef_browser_frame(
    browser: u32, dst: *mut c_void, dst_stride: c_int, width: c_int, height: c_int, flags: u32,
) -> c_int {
    if dst.is_null() || dst_stride <= 0 || width <= 0 || height <= 0 {
        return 0;
    }

    let (width, height, stride) = (width as usize, height as usize, dst_stride as usize);
    let Some(length) = stride.checked_mul(height) else {
        return 0;
    };

    let target = unsafe { std::slice::from_raw_parts_mut(dst as *mut u8, length) };

    c_int::from(crate::frames::copy_into(browser, target, stride, width, height, flags))
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_browser_visible(browser: u32) -> c_int {
    with_manager(0, |manager| {
        c_int::from(
            manager
                .client(browser)
                .is_some_and(|client| !client.is_hidden() && client.view_size().is_some()),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn sampcef_on_gl_reset() {
    crate::frames::invalidate_all();
    crate::external::call_dxreset();
}
