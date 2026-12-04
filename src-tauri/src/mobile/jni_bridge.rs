use jni::JNIEnv;
#[cfg(feature = "sync")]
use jni::JavaVM;
use jni::objects::JClass;
#[cfg(feature = "sync")]
use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::sys::jboolean;
#[cfg(feature = "sync")]
use kalem_sync_engine::crypto::secret::Zeroizing;
#[cfg(feature = "sync")]
use std::sync::OnceLock;

#[cfg(feature = "sync")]
struct BridgeClasses {
    bridge: GlobalRef,
    keystore: GlobalRef,
}

#[cfg(feature = "sync")]
static CLASSES: OnceLock<BridgeClasses> = OnceLock::new();

#[cfg(feature = "sync")]
fn clear_exception(env: &mut JNIEnv<'_>) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

#[cfg(feature = "sync")]
fn with_android_context<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce(&mut JNIEnv<'_>, &JObject<'_>, &BridgeClasses) -> Result<T, String>,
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
    let classes = resolve_classes(&mut env, &context)?;
    let result = env.with_local_frame(16, |env| {
        let outcome = f(env, &context, classes);
        clear_exception(env);
        Ok::<Result<T, String>, jni::errors::Error>(outcome)
    });
    clear_exception(&mut env);
    match result {
        Ok(inner) => inner,
        Err(_) => Err("jni_frame_failed".into()),
    }
}

#[cfg(feature = "sync")]
fn resolve_classes(
    env: &mut JNIEnv<'_>,
    context: &JObject<'_>,
) -> Result<&'static BridgeClasses, String> {
    if let Some(classes) = CLASSES.get() {
        return Ok(classes);
    }
    let loaded = env.with_local_frame(16, |env| {
        let outcome = (|| -> Result<BridgeClasses, String> {
            let loader = env
                .call_method(context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])
                .and_then(|v| v.l())
                .map_err(|_| "classloader_failed".to_owned())?;
            let bridge = load_global_class(env, &loader, "ink.kalem.KalemBridge")?;
            let keystore = load_global_class(env, &loader, "ink.kalem.KalemKeystore")?;
            Ok(BridgeClasses { bridge, keystore })
        })();
        clear_exception(env);
        Ok::<Result<BridgeClasses, String>, jni::errors::Error>(outcome)
    });
    clear_exception(env);
    let loaded = match loaded {
        Ok(inner) => inner?,
        Err(_) => return Err("classloader_frame_failed".into()),
    };
    let _ = CLASSES.set(loaded);
    CLASSES
        .get()
        .ok_or_else(|| "class_cache_unavailable".to_owned())
}

#[cfg(feature = "sync")]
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

#[cfg(feature = "sync")]
fn read_jstring(env: &mut JNIEnv<'_>, obj: JObject<'_>) -> Result<String, String> {
    if obj.is_null() {
        return Err("null_reply".into());
    }
    let jstr = JString::from(obj);
    env.get_string(&jstr)
        .map(Into::into)
        .map_err(|_| "utf8_decode_failed".into())
}

#[cfg(feature = "sync")]
pub(crate) fn open_in_browser(url: &str) -> Result<(), String> {
    with_android_context(|env, context, classes| {
        let jurl = env.new_string(url).map_err(|_| "the browser didn't open")?;
        let cls = <&JClass>::from(classes.bridge.as_obj());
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
    with_android_context(|env, context, classes| {
        let cls = <&JClass>::from(classes.bridge.as_obj());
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

#[cfg(feature = "sync")]
pub(crate) fn keystore_get(service: &str, user: &str) -> Result<Option<Zeroizing<String>>, String> {
    let reply = with_android_context(|env, context, classes| {
        let jservice = env
            .new_string(service)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let juser = env
            .new_string(user)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(classes.keystore.as_obj());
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

#[cfg(feature = "sync")]
pub(crate) fn keystore_set(service: &str, user: &str, secret: &str) -> Result<(), String> {
    let reply = with_android_context(|env, context, classes| {
        let jservice = env
            .new_string(service)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let juser = env
            .new_string(user)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let jsecret = env
            .new_string(secret)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(classes.keystore.as_obj());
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

#[cfg(feature = "sync")]
pub(crate) fn keystore_delete(service: &str, user: &str) -> Result<(), String> {
    let reply = with_android_context(|env, context, classes| {
        let jservice = env
            .new_string(service)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let juser = env
            .new_string(user)
            .map_err(|_| "jni_string_failed".to_owned())?;
        let cls = <&JClass>::from(classes.keystore.as_obj());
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

#[cfg(feature = "sync")]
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

#[cfg(feature = "sync")]
fn parse_unit_reply(reply: &str) -> Result<(), String> {
    if reply == "OK" {
        Ok(())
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
    crate::sync::connectivity::note_android(available != 0);
    #[cfg(not(feature = "sync"))]
    let _ = available;
}
