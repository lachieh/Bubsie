use super::{CONTROLS, JVM};
use crate::engine::Inbox;
use jni::{
    JNIEnv,
    objects::{GlobalRef, JClass, JString, JValue},
};
use std::{
    ffi::{CStr, c_char},
    sync::OnceLock,
};

static JOURNAL: OnceLock<GlobalRef> = OnceLock::new();

pub fn current_host(inbox: &Inbox) -> bool {
    CONTROLS
        .lock()
        .ok()
        .is_some_and(|slot| slot.as_ref().is_some_and(|host| host.same_host(inbox)))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bubsie_mobile_VoiceJournal_submit(
    mut env: JNIEnv,
    class: JClass,
    id: i64,
    action: JString,
    value: JString,
    guard: JString,
) -> jni::sys::jboolean {
    let Some(inbox) = CONTROLS.lock().ok().and_then(|slot| slot.clone()) else {
        return 0;
    };
    if JOURNAL.get().is_none() {
        let Ok(class) = env.new_global_ref(class) else {
            return 0;
        };
        let _ = JOURNAL.set(class);
    }
    let mut read = |text: &JString| env.get_string(text).ok().map(String::from);
    let (Some(action), Some(value), Some(guard)) = (read(&action), read(&value), read(&guard))
    else {
        return 0;
    };
    crate::app::submit_android(id as u64, action, value, guard, allowed);
    inbox.wake();
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_bubsie_mobile_VoiceJournal_cancel(_: JNIEnv, _: JClass, id: i64) {
    crate::app::bubsie_cancel(id as u64);
}

extern "C" fn allowed(id: u64) -> bool {
    let (Some(vm), Some(class)) = (JVM.get(), JOURNAL.get()) else {
        return false;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return false;
    };
    match env
        .call_static_method(class, "allowed", "(J)Z", &[JValue::Long(id as i64)])
        .and_then(|v| v.z())
    {
        Ok(value) => value,
        Err(_) => {
            let _ = env.exception_clear();
            false
        }
    }
}

pub extern "C" fn voice_reply(id: u64, message: *const c_char, _: *const c_char) {
    if id == 0 {
        return;
    }
    let (Some(vm), Some(class)) = (JVM.get(), JOURNAL.get()) else {
        return;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return;
    };
    // The shared bridge owns the message for the duration of this callback.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    let result = env.with_local_frame(4, |env| -> jni::errors::Result<()> {
        let value = env.new_string(text)?;
        env.call_static_method(
            class,
            "reply",
            "(JLjava/lang/String;)V",
            &[JValue::Long(id as i64), JValue::Object(&value)],
        )?;
        Ok(())
    });
    if result.is_err() {
        let _ = env.exception_clear();
    }
}
