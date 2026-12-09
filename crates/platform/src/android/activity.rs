//! The process-wide handle to the running `MainActivity`, and the one place
//! that attaches a thread to call into it.
//!
//! Every JNI bridge in this app (haptics, splash, status bar, the widget,
//! launch intents) used to keep its own copy of the activity; they share it
//! now. The JVM itself is the `jni` crate's process-wide singleton, which
//! [`init`] registers.

use std::sync::OnceLock;

use jni::errors::Result as JniResult;
use jni::objects::{JObject, JString};
use jni::refs::Global;
use jni::{Env, JavaVM};

static ACTIVITY: OnceLock<Global<JObject<'static>>> = OnceLock::new();

/// Registers the JVM and captures the activity for the process's lifetime.
/// Must run once, from `android_main`, before any other function here (or
/// the Keystore token store) is useful.
///
/// # Safety
/// `vm_ptr` must be a valid `JavaVM*` and `activity_ptr` a valid `jobject`
/// for the process.
pub unsafe fn init(vm_ptr: *mut std::ffi::c_void, activity_ptr: *mut std::ffi::c_void) {
    let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) };
    let Ok(activity) = vm.attach_current_thread(|env| -> JniResult<_> {
        let activity = unsafe { JObject::from_raw(env, activity_ptr.cast()) };
        env.new_global_ref(activity)
    }) else {
        return;
    };
    let _ = ACTIVITY.set(activity);
}

/// Runs `f` with a JNI environment attached to the current thread and the
/// activity. `None` if [`init`] has not succeeded, the thread cannot be
/// attached, or `f` failed -- callers that only want a best-effort answer
/// (a getter with a sensible default) use this.
pub fn call<R>(f: impl FnOnce(&mut Env, &JObject) -> JniResult<R>) -> Option<R> {
    let activity = ACTIVITY.get()?;
    JavaVM::singleton()
        .ok()?
        .attach_current_thread(|env| f(env, activity))
        .ok()
}

/// Like [`call`], but reports a failure of `f` on stderr as
/// "failed to {what}" -- for fire-and-forget actions where silence would
/// hide a broken bridge.
pub fn call_logged<R>(what: &str, f: impl FnOnce(&mut Env, &JObject) -> JniResult<R>) -> Option<R> {
    let activity = ACTIVITY.get()?;
    match JavaVM::singleton()
        .ok()?
        .attach_current_thread(|env| f(env, activity))
    {
        Ok(value) => Some(value),
        Err(e) => {
            eprintln!("immermemo: failed to {what}: {e}");
            None
        }
    }
}

/// Reads a `String` out of a possibly-null `java.lang.String` object.
pub fn optional_string(env: &mut Env, value: JObject) -> JniResult<Option<String>> {
    if value.is_null() {
        return Ok(None);
    }
    let string = env.cast_local::<JString>(value)?;
    Ok(Some(string.try_to_string(env)?))
}
