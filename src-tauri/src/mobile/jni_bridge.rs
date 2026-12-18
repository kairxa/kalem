use std::sync::OnceLock;

use jni::JNIEnv;
use jni::JavaVM;
use jni::objects::JString;
use jni::objects::{GlobalRef, JClass, JObject, JValue};
use jni::sys::jboolean;
#[cfg(any(feature = "sync", feature = "publish"))]
use zeroize::Zeroizing;

static BRIDGE_CLASS: OnceLock<GlobalRef> = OnceLock::new();
#[cfg(any(feature = "sync", feature = "publish"))]
static KEYSTORE_CLASS: OnceLock<GlobalRef> = OnceLock::new();
fn clear_exception(env: &mut JNIEnv<'_>) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

fn with_android_context<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T, String>,
{
    let android = ndk_context::android_context();
    let vm_ptr = android.vm();
    let ctx_ptr = android.context();
    if vm_ptr.is_null() || ctx_ptr.is_null() {
        return Err("android_context_unavailable".into());
    }
    // SAFETY: tao initializes ndk_context with the live JavaVM pointer before setup runs.
    let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) }.map_err(|_| "jvm_unavailable")?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|_| "jni_attach_failed")?;
    // SAFETY: tao registers an applicationContext GlobalRef in ndk_context for the process lifetime.
    let context = unsafe { JObject::from_raw(ctx_ptr.cast()) };
    let result = env.with_local_frame(16, |env| {
        let outcome = f(env, &context);
        clear_exception(env);
        Ok::<Result<T, String>, jni::errors::Error>(outcome)
    });
    clear_exception(&mut env);
    match result {
        Ok(inner) => inner,
        Err(_) => Err("jni_frame_failed".into()),
    }
}

fn load_global_class(
    env: &mut JNIEnv<'_>,
    loader: &JObject<'_>,
    name: &str,
) -> Result<GlobalRef, String> {
    let jname = env
        .new_string(name)
        .map_err(|_| "jni_string_failed".to_owned())?;
    let cls = env
        .call_method(
            loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&jname)],
        )
        .and_then(|v| v.l())
        .map_err(|_| "class_not_found".to_owned())?;
    env.new_global_ref(cls)
        .map_err(|_| "global_ref_failed".to_owned())
}

fn resolve_cached_class(
    slot: &'static OnceLock<GlobalRef>,
    env: &mut JNIEnv<'_>,
    context: &JObject<'_>,
    name: &str,
) -> Result<&'static GlobalRef, String> {
    if let Some(cls) = slot.get() {
        return Ok(cls);
    }
    let loaded = env.with_local_frame(16, |env| {
        let outcome = (|| -> Result<GlobalRef, String> {
            let loader = env
                .call_method(context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])
                .and_then(|v| v.l())
                .map_err(|_| "classloader_failed".to_owned())?;
            load_global_class(env, &loader, name)
        })();
        clear_exception(env);
        Ok::<Result<GlobalRef, String>, jni::errors::Error>(outcome)
    });
    clear_exception(env);
    let loaded = match loaded {
        Ok(inner) => inner?,
        Err(_) => return Err("classloader_frame_failed".into()),
    };
    let _ = slot.set(loaded);
    slot.get()
        .ok_or_else(|| "class_cache_unavailable".to_owned())
}

fn resolve_bridge_class(
    env: &mut JNIEnv<'_>,
    context: &JObject<'_>,
) -> Result<&'static GlobalRef, String> {
    resolve_cached_class(&BRIDGE_CLASS, env, context, "ink.kalem.KalemBridge")
}

#[cfg(any(feature = "sync", feature = "publish"))]
fn resolve_keystore_class(
    env: &mut JNIEnv<'_>,
    context: &JObject<'_>,
) -> Result<&'static GlobalRef, String> {
    resolve_cached_class(&KEYSTORE_CLASS, env, context, "ink.kalem.KalemKeystore")
}

pub(crate) fn share_file(path: &str, mime: &str, title: &str) -> Result<(), String> {
    with_android_context(|env, context| {
        let bridge = resolve_bridge_class(env, context)?;
        let jpath = env
            .new_string(path)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let jmime = env
            .new_string(mime)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let jtitle = env
            .new_string(title)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(bridge.as_obj());
        let ok = env
            .call_static_method(
                cls,
                "shareFile",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z",
                &[
                    JValue::Object(context),
                    JValue::Object(&jpath),
                    JValue::Object(&jmime),
                    JValue::Object(&jtitle),
                ],
            )
            .and_then(|v| v.z())
            .map_err(|_| "share_failed".to_owned())?;
        if ok {
            Ok(())
        } else {
            Err("share_failed".into())
        }
    })
}

fn read_jstring(env: &mut JNIEnv<'_>, obj: JObject<'_>) -> Result<String, String> {
    if obj.is_null() {
        return Err("null_reply".into());
    }
    let jstr = JString::from(obj);
    env.get_string(&jstr)
        .map(Into::into)
        .map_err(|_| "utf8_decode_failed".into())
}

#[cfg(any(feature = "sync", feature = "publish"))]
pub(crate) fn open_in_browser(url: &str) -> Result<(), String> {
    with_android_context(|env, context| {
        let bridge = resolve_bridge_class(env, context)?;
        let jurl = env.new_string(url).map_err(|_| "the browser didn't open")?;
        let cls = <&JClass>::from(bridge.as_obj());
        let ok = env
            .call_static_method(
                cls,
                "openInBrowser",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(context), JValue::Object(&jurl)],
            )
            .and_then(|v| v.z())
            .map_err(|_| "the browser didn't open")?;
        if ok {
            Ok(())
        } else {
            Err("the browser didn't open".into())
        }
    })
}

#[cfg(feature = "sync")]
pub(crate) fn start_network_monitor() -> bool {
    with_android_context(|env, context| {
        let bridge = resolve_bridge_class(env, context)?;
        let cls = <&JClass>::from(bridge.as_obj());
        env.call_static_method(
            cls,
            "startNetworkMonitor",
            "(Landroid/content/Context;)Z",
            &[JValue::Object(context)],
        )
        .and_then(|v| v.z())
        .map_err(|_| "network_monitor_failed".to_owned())
    })
    .unwrap_or(false)
}

#[cfg(any(feature = "sync", feature = "publish"))]
pub(crate) fn keystore_get(service: &str, user: &str) -> Result<Option<Zeroizing<String>>, String> {
    let reply = with_android_context(|env, context| {
        let keystore = resolve_keystore_class(env, context)?;
        let jservice = env
            .new_string(service)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let juser = env
            .new_string(user)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(keystore.as_obj());
        let obj = env
            .call_static_method(
                cls,
                "get",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Object(context),
                    JValue::Object(&jservice),
                    JValue::Object(&juser),
                ],
            )
            .and_then(|v| v.l())
            .map_err(|_| "jni_call_failed".to_owned())?;
        read_jstring(env, obj).map(Zeroizing::new)
    })?;
    parse_get_reply(&reply)
}

#[cfg(any(feature = "sync", feature = "publish"))]
pub(crate) fn keystore_set(service: &str, user: &str, secret: &str) -> Result<(), String> {
    let reply = with_android_context(|env, context| {
        let keystore = resolve_keystore_class(env, context)?;
        let jservice = env
            .new_string(service)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let juser = env
            .new_string(user)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let jsecret = env
            .new_string(secret)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(keystore.as_obj());
        let obj = env
            .call_static_method(
                cls,
                "set",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Object(context),
                    JValue::Object(&jservice),
                    JValue::Object(&juser),
                    JValue::Object(&jsecret),
                ],
            )
            .and_then(|v| v.l())
            .map_err(|_| "jni_call_failed".to_owned())?;
        read_jstring(env, obj)
    })?;
    parse_unit_reply(&reply)
}

#[cfg(any(feature = "sync", feature = "publish"))]
pub(crate) fn keystore_delete(service: &str, user: &str) -> Result<(), String> {
    let reply = with_android_context(|env, context| {
        let keystore = resolve_keystore_class(env, context)?;
        let jservice = env
            .new_string(service)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let juser = env
            .new_string(user)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(keystore.as_obj());
        let obj = env
            .call_static_method(
                cls,
                "delete",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Object(context),
                    JValue::Object(&jservice),
                    JValue::Object(&juser),
                ],
            )
            .and_then(|v| v.l())
            .map_err(|_| "jni_call_failed".to_owned())?;
        read_jstring(env, obj)
    })?;
    parse_unit_reply(&reply)
}

#[cfg(any(feature = "sync", feature = "publish"))]
fn parse_get_reply(reply: &str) -> Result<Option<Zeroizing<String>>, String> {
    if reply == "N" {
        Ok(None)
    } else if let Some(value) = reply.strip_prefix("V:") {
        Ok(Some(Zeroizing::new(value.to_owned())))
    } else if let Some(code) = reply.strip_prefix("E:") {
        Err(code.to_owned())
    } else {
        Err("unexpected_reply".into())
    }
}

fn parse_unit_reply(reply: &str) -> Result<(), String> {
    if reply == "OK" {
        Ok(())
    } else if let Some(code) = reply.strip_prefix("E:") {
        Err(code.to_owned())
    } else {
        Err("unexpected_reply".into())
    }
}

pub(crate) fn pick_backup_save_uri(suggested_name: &str) -> Result<Option<String>, String> {
    let reply = with_android_context(|env, context| {
        let bridge = resolve_bridge_class(env, context)?;
        let jname = env
            .new_string(suggested_name)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(bridge.as_obj());
        let obj = env
            .call_static_method(
                cls,
                "pickBackupSaveUri",
                "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(context), JValue::Object(&jname)],
            )
            .and_then(|v| v.l())
            .map_err(|_| "jni_call_failed".to_owned())?;
        read_jstring(env, obj)
    })?;
    if reply == "CANCELLED" {
        Ok(None)
    } else if let Some(token) = reply.strip_prefix("OK:") {
        Ok(Some(token.to_owned()))
    } else if let Some(code) = reply.strip_prefix("E:") {
        Err(code.to_owned())
    } else {
        Err("unexpected_reply".into())
    }
}

pub(crate) fn discard_save_token(token: &str) {
    let _ = with_android_context(|env, context| {
        let bridge = resolve_bridge_class(env, context)?;
        let jtoken = env
            .new_string(token)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(bridge.as_obj());
        let _ = env.call_static_method(
            cls,
            "discardSaveToken",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&jtoken)],
        );
        Ok(())
    });
}

pub(crate) fn write_staged_backup_to_token(
    token: &str,
    staged_zip_path: &str,
) -> Result<(), String> {
    let reply = with_android_context(|env, context| {
        let bridge = resolve_bridge_class(env, context)?;
        let jtoken = env
            .new_string(token)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let jpath = env
            .new_string(staged_zip_path)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(bridge.as_obj());
        let obj = env
            .call_static_method(
                cls,
                "writeStagedBackupToToken",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Object(context),
                    JValue::Object(&jtoken),
                    JValue::Object(&jpath),
                ],
            )
            .and_then(|v| v.l())
            .map_err(|_| "jni_call_failed".to_owned())?;
        read_jstring(env, obj)
    })?;
    parse_unit_reply(&reply)
}

pub(crate) fn pick_and_stage_backup_import(
    dest_path: &str,
    max_bytes: u64,
) -> Result<bool, String> {
    let reply = with_android_context(|env, context| {
        let bridge = resolve_bridge_class(env, context)?;
        let jpath = env
            .new_string(dest_path)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(bridge.as_obj());
        let obj = env
            .call_static_method(
                cls,
                "pickAndStageBackupImport",
                "(Landroid/content/Context;Ljava/lang/String;J)Ljava/lang/String;",
                &[
                    JValue::Object(context),
                    JValue::Object(&jpath),
                    JValue::Long(i64::try_from(max_bytes).unwrap_or(i64::MAX)),
                ],
            )
            .and_then(|v| v.l())
            .map_err(|_| "jni_call_failed".to_owned())?;
        read_jstring(env, obj)
    })?;
    if reply == "CANCELLED" {
        Ok(false)
    } else if reply == "OK" {
        Ok(true)
    } else if let Some(code) = reply.strip_prefix("E:") {
        Err(code.to_owned())
    } else {
        Err("unexpected_reply".into())
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_ink_kalem_KalemBridge_nativeOnNetworkChanged(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    available: jboolean,
) {
    #[cfg(feature = "sync")]
    kalem_sync_shell::connectivity::note_android(available != 0);
    #[cfg(not(feature = "sync"))]
    let _ = available;
}
