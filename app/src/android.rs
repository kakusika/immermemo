//! Android platform entry point and JNI callbacks.

use std::sync::Arc;

use immermemo_core::{AppData, TokenStore};
use immermemo_platform::android::keystore::AndroidKeystoreTokenStore;
use immermemo_platform::android::{activity, fonts, read_launch_import_uri};
use immermemo_platform::widget;
use immermemo_shell::{StartVault, TokenStoreFactory, handle_incoming_import_uri, run};

/// Android starts the app here (the activity loads this library), not at
/// `main`. Everything -- notes, the private gitdir, the encrypted token --
/// lives under the app's private storage; Android has no `HOME` or
/// `XDG_DATA_HOME` for the desktop paths to fall back on.
#[unsafe(no_mangle)]
pub fn android_main(app: slint::android::AndroidApp) {
    let base = app
        .internal_data_path()
        .expect("the app has private storage");
    let start = StartVault {
        first_run: base.join("notes"),
        open: None,
    };
    let app_data = AppData::new(base.clone());
    let vm_ptr = app.vm_as_ptr();
    let activity_ptr = app.activity_as_ptr();
    let token_store_for: TokenStoreFactory = Box::new(move |vault_dir| {
        let path = app_data.token_path(vault_dir)?;
        let store = AndroidKeystoreTokenStore::new(path);
        Ok(Arc::new(store) as Arc<dyn TokenStore>)
    });
    slint::android::init(app).expect("initialize the Android backend");
    fonts::repair_fallbacks();
    unsafe { activity::init(vm_ptr, activity_ptr) };
    widget::init_android_widget_bridge(&base);
    let (initial_note_path, initial_import_uri) =
        (widget::read_launch_note_path(), read_launch_import_uri());
    run(
        start,
        base,
        token_store_for,
        initial_note_path,
        initial_import_uri,
    )
    .expect("run the app");
}

/// Called from `MainActivity.onNewIntent` when the user opens a deep-link while the app is running.
#[unsafe(no_mangle)]
pub extern "C" fn Java_dev_immermemo_app_MainActivity_notifyDeepLink<'caller>(
    mut env: jni::EnvUnowned<'caller>,
    _activity: jni::objects::JObject<'caller>,
    uri: jni::objects::JString<'caller>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let uri_str = uri.try_to_string(env)?;
        let _ = slint::invoke_from_event_loop(move || {
            handle_incoming_import_uri(&uri_str);
        });
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>()
}

/// Called from `MainActivity.onActivityResult` with the tree URI the folder
/// picker returned.
#[unsafe(no_mangle)]
pub extern "C" fn Java_dev_immermemo_app_MainActivity_notifyFolderPicked<'caller>(
    mut env: jni::EnvUnowned<'caller>,
    _activity: jni::objects::JObject<'caller>,
    uri: jni::objects::JString<'caller>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let uri = uri.try_to_string(env)?;
        let _ = slint::invoke_from_event_loop(move || {
            immermemo_shell::callbacks::vault_setup::folder_picked(&uri);
        });
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>()
}
