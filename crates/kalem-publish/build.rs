fn main() {
    println!("cargo:rerun-if-env-changed=KALEM_SYNC_STAGING");
    println!("cargo:rustc-check-cfg=cfg(kalem_staging)");
    if std::env::var("KALEM_SYNC_STAGING").as_deref() == Ok("1") {
        println!("cargo:rustc-cfg=kalem_staging");
    }
}
