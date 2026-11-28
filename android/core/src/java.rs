use std::sync::Arc;

use jni::objects::{GlobalRef, JClass, JValue};
use jni::{JNIEnv, JavaVM};
use parking_lot::RwLock;

struct JavaRuntime {
    vm: JavaVM,
    class: GlobalRef,
}

static RUNTIME: RwLock<Option<Arc<JavaRuntime>>> = RwLock::new(None);

pub fn attach(env: &mut JNIEnv, class: &JClass) -> bool {
    let Ok(vm) = env.get_java_vm() else {
        return false;
    };

    let Ok(class) = env.new_global_ref(class) else {
        return false;
    };

    *RUNTIME.write() = Some(Arc::new(JavaRuntime { vm, class }));
    true
}

pub fn detach() {
    RUNTIME.write().take();
}

pub fn is_attached() -> bool {
    RUNTIME.read().is_some()
}

fn call<F>(name: &'static str, f: F) -> bool
where
    F: FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<()>,
{
    let Some(runtime) = RUNTIME.read().clone() else {
        tracing::trace!(method = name, "java runtime is not attached");
        return false;
    };

    let Ok(mut env) = runtime.vm.attach_current_thread_permanently() else {
        tracing::error!(method = name, "cannot attach thread to the java vm");
        return false;
    };

    let class: &JClass = runtime.class.as_obj().into();

    let result = env.with_local_frame(16, |env| f(env, class));

    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        tracing::error!(method = name, "java exception while calling the runtime");
        return false;
    }

    if let Err(error) = result {
        tracing::error!(method = name, %error, "java call failed");
        return false;
    }

    true
}

fn jbool(value: bool) -> JValue<'static, 'static> {
    JValue::Bool(u8::from(value))
}

fn jid(id: u32) -> JValue<'static, 'static> {
    JValue::Int(id as i32)
}

pub fn configure(config_json: &str) -> bool {
    call("configure", |env, class| {
        let config = env.new_string(config_json)?;
        env.call_static_method(class, "configure", "(Ljava/lang/String;)V", &[
            JValue::Object(&config),
        ])?;
        Ok(())
    })
}

pub fn create_browser(id: u32, url: &str, hidden: bool, external: bool) -> bool {
    call("createBrowser", |env, class| {
        let url = env.new_string(url)?;
        env.call_static_method(class, "createBrowser", "(ILjava/lang/String;ZZ)V", &[
            jid(id),
            JValue::Object(&url),
            jbool(hidden),
            jbool(external),
        ])?;
        Ok(())
    })
}

pub fn destroy_browser(id: u32) -> bool {
    call("destroyBrowser", |env, class| {
        env.call_static_method(class, "destroyBrowser", "(I)V", &[jid(id)])?;
        Ok(())
    })
}

pub fn set_hidden(id: u32, hidden: bool) -> bool {
    call("setHidden", |env, class| {
        env.call_static_method(class, "setHidden", "(IZ)V", &[jid(id), jbool(hidden)])?;
        Ok(())
    })
}

pub fn set_muted(id: u32, muted: bool) -> bool {
    call("setMuted", |env, class| {
        env.call_static_method(class, "setMuted", "(IZ)V", &[jid(id), jbool(muted)])?;
        Ok(())
    })
}

pub fn set_focus_state(focused: Option<u32>, input_corrupted: bool) -> bool {
    call("setFocusState", |env, class| {
        let focused = focused.map(|id| id as i64).unwrap_or(-1);
        env.call_static_method(class, "setFocusState", "(JZ)V", &[
            JValue::Long(focused),
            jbool(input_corrupted),
        ])?;
        Ok(())
    })
}

pub fn set_listen_keys(id: u32, listen: bool) -> bool {
    call("setListenKeys", |env, class| {
        env.call_static_method(class, "setListenKeys", "(IZ)V", &[jid(id), jbool(listen)])?;
        Ok(())
    })
}

pub fn emit_event_all(name: &str, arguments_json: &str) -> bool {
    call("emitEventAll", |env, class| {
        let name = env.new_string(name)?;
        let arguments = env.new_string(arguments_json)?;
        env.call_static_method(
            class,
            "emitEventAll",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&name), JValue::Object(&arguments)],
        )?;
        Ok(())
    })
}

pub fn load_url(id: u32, url: &str) -> bool {
    call("loadUrl", |env, class| {
        let url = env.new_string(url)?;
        env.call_static_method(class, "loadUrl", "(ILjava/lang/String;)V", &[
            jid(id),
            JValue::Object(&url),
        ])?;
        Ok(())
    })
}

pub fn set_dev_tools(id: u32, enabled: bool) -> bool {
    call("setDevTools", |env, class| {
        env.call_static_method(class, "setDevTools", "(IZ)V", &[jid(id), jbool(enabled)])?;
        Ok(())
    })
}

pub fn resize_browser(id: u32, width: usize, height: usize) -> bool {
    call("resizeBrowser", |env, class| {
        env.call_static_method(class, "resizeBrowser", "(III)V", &[
            jid(id),
            JValue::Int(width.min(i32::MAX as usize) as i32),
            JValue::Int(height.min(i32::MAX as usize) as i32),
        ])?;
        Ok(())
    })
}

pub fn set_spatial_audio(id: u32, payload_json: &str) -> bool {
    call("setSpatialAudio", |env, class| {
        let payload = env.new_string(payload_json)?;
        env.call_static_method(class, "setSpatialAudio", "(ILjava/lang/String;)V", &[
            jid(id),
            JValue::Object(&payload),
        ])?;
        Ok(())
    })
}

pub fn set_master_audio(gain: f32, paused: bool) -> bool {
    call("setMasterAudio", |env, class| {
        env.call_static_method(class, "setMasterAudio", "(FZ)V", &[
            JValue::Float(gain),
            jbool(paused),
        ])?;
        Ok(())
    })
}

pub fn set_frame_rate(fps: i32) -> bool {
    call("setFrameRate", |env, class| {
        env.call_static_method(class, "setFrameRate", "(I)V", &[JValue::Int(fps)])?;
        Ok(())
    })
}

pub fn set_game_input_active(active: bool) -> bool {
    call("setGameInputActive", |env, class| {
        env.call_static_method(class, "setGameInputActive", "(Z)V", &[jbool(active)])?;
        Ok(())
    })
}

pub fn show_error(title: &str, message: &str) -> bool {
    call("showError", |env, class| {
        let title = env.new_string(title)?;
        let message = env.new_string(message)?;
        env.call_static_method(
            class,
            "showError",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&title), JValue::Object(&message)],
        )?;
        Ok(())
    })
}
