use crate::Client;
use jni::errors::{Result, ThrowRuntimeExAndDefault};
use jni::objects::{JObject, JString};
use jni::refs::Global;
use jni::{EnvUnowned, jni_mangle};
use std::sync::OnceLock;

static CONTEXT: OnceLock<Global<JObject<'static>>> = OnceLock::new();
static CLIENT: OnceLock<Client> = OnceLock::new();

#[jni_mangle("io.github.saviartache.nightingale.Native")]
pub fn start<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    context: JObject<'local>,
    root: JString<'local>,
) -> bool {
    env.with_env(|env| -> Result<_> {
        let vm = env.get_java_vm()?;
        let global = env.new_global_ref(&context)?;
        rustls_platform_verifier::android::init_with_env(env, context)?;
        CONTEXT.get_or_init(|| {
            // SAFETY: the OnceLock owns the Application reference for the VM lifetime.
            // CPAL cannot run until this one-time initialization has completed.
            #[allow(unsafe_code)]
            unsafe {
                ndk_context::initialize_android_context(
                    vm.get_raw().cast(),
                    global.as_obj().as_raw().cast(),
                );
            }
            global
        });
        let path = root.try_to_string(env)?;
        Ok(Client::open(path.into()).is_ok_and(|client| CLIENT.set(client).is_ok()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[jni_mangle("io.github.saviartache.nightingale.Native")]
pub fn send<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    action: JString<'local>,
    value: JString<'local>,
    number: i64,
) -> bool {
    env.with_env(|env| -> Result<_> {
        let action = action.try_to_string(env)?;
        let value = value.try_to_string(env)?;
        Ok(CLIENT.get().is_some_and(|c| c.send(action, value, number)))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[jni_mangle("io.github.saviartache.nightingale.Native")]
pub fn receive<'local>(mut env: EnvUnowned<'local>, _: JObject<'local>) -> jni::sys::jstring {
    env.with_env(|env| -> Result<_> {
        let Some(event) = CLIENT.get().and_then(Client::receive) else {
            return Ok(std::ptr::null_mut());
        };
        Ok(env.new_string(event)?.into_raw())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[jni_mangle("io.github.saviartache.nightingale.Native")]
pub fn cover<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    key: JString<'local>,
) -> jni::sys::jbyteArray {
    env.with_env(|env| -> Result<_> {
        let key = key.try_to_string(env)?;
        let Some(bytes) = CLIENT.get().and_then(|client| client.cover(&key)) else {
            return Ok(std::ptr::null_mut());
        };
        Ok(env.byte_array_from_slice(&bytes)?.into_raw())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
