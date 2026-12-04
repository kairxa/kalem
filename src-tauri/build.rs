use std::env;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=KALEM_SYNC_STAGING");
    println!("cargo:rustc-check-cfg=cfg(kalem_staging)");
    let staging = env::var("KALEM_SYNC_STAGING").as_deref() == Ok("1");
    let target = tauri_utils::platform::Target::from_triple(&env::var("TARGET").unwrap());
    let (mut config, _) = tauri_utils::config::parse::read_from(target, Path::new("."))
        .expect("read effective Tauri config");
    if let Ok(overlay) = env::var("TAURI_CONFIG") {
        json_patch::merge(
            &mut config,
            &serde_json::from_str(&overlay).expect("parse Tauri overlay"),
        );
    }
    let identifier = config["identifier"].as_str().expect("Tauri identifier");
    assert!(
        identifier == "ink.kalem.staging-order" || staging == (identifier == "ink.kalem.staging"),
        "the Sync staging flag and staging identifier must be used together"
    );
    if staging {
        assert!(
            env::var_os("CARGO_FEATURE_SYNC").is_some(),
            "the local Sync build requires the sync feature"
        );
        println!("cargo:rustc-cfg=kalem_staging");
    }
    println!("cargo:rerun-if-env-changed=TAURI_ANDROID_PROJECT_PATH");
    if let Some(dir) = env::var_os("TAURI_ANDROID_PROJECT_PATH") {
        let dir = Path::new(&dir);
        for output in [
            "tauri.settings.gradle",
            "app/tauri.build.gradle.kts",
            "app/proguard-tauri.pro",
        ] {
            println!("cargo:rerun-if-changed={}", dir.join(output).display());
        }
    }
    if matches!(target, tauri_utils::platform::Target::Android) {
        println!("cargo:rerun-if-changed=target/android-dist.manifest");
    }
    tauri_build::build();
    if staging && matches!(target, tauri_utils::platform::Target::Android) {
        println!("cargo:rustc-env=TAURI_ANDROID_PACKAGE_NAME_PREFIX=ink");
        println!("cargo:rustc-env=TAURI_ANDROID_PACKAGE_NAME_APP_NAME=kalem");
    }
}
