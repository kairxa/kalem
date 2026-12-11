use semver::Version;
use serde_json::Value;

const CHANNEL: &str = "alpha";

#[test]
fn the_shipped_endpoints_per_flavour() {
    let plain: Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    let ai: Value = serde_json::from_str(include_str!("../../../tauri.ai.conf.json")).unwrap();
    assert_eq!(
        plain["plugins"]["updater"]["endpoints"],
        serde_json::json!(["https://updates.kalem.ink/alpha.json"])
    );
    assert_eq!(
        ai["plugins"]["updater"]["endpoints"],
        serde_json::json!(["https://updates.kalem.ink/alpha-ai.json"])
    );
    assert_eq!(plain["plugins"]["updater"]["requireSignedVersion"], true);
    assert_eq!(CHANNEL, "alpha");
    for (endpoints, suffix) in [
        (
            &plain["plugins"]["updater"]["endpoints"],
            format!("/{CHANNEL}.json"),
        ),
        (
            &ai["plugins"]["updater"]["endpoints"],
            format!("/{CHANNEL}-ai.json"),
        ),
    ] {
        assert!(
            endpoints[0].as_str().unwrap().ends_with(&suffix),
            "{endpoints}"
        );
    }
}

#[test]
fn versions_agree() {
    let pkg: Value = serde_json::from_str(include_str!("../../../../package.json")).unwrap();
    let conf: Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    let cargo = env!("CARGO_PKG_VERSION");
    assert_eq!(pkg["version"], cargo);
    assert_eq!(conf["version"], cargo);
    assert!(Version::parse(cargo).is_ok());
}

#[test]
fn no_update_log_line_formats_a_url_a_signature_or_a_path() {
    let root = kalem_core::workspace_root();
    let files = [
        "crates/kalem-core/src/update.rs",
        "src-tauri/src/update_source.rs",
        "src-tauri/src/commands/update.rs",
    ];
    let mut lines = 0;
    for f in files {
        let src = std::fs::read_to_string(root.join(f)).unwrap();
        let mut rest = src.as_str();
        while let Some(i) = rest.find("log(") {
            let call = &rest[i..];
            let end = call.find(';').unwrap_or(call.len());
            let call = &call[..end];
            lines += 1;
            for bad in [
                "url",
                "signature",
                "reopen",
                "path",
                "dir",
                "root",
                "{e}",
                "{e:?}",
                ".body",
            ] {
                assert!(
                    !call.contains(bad),
                    "{f}: a log line formats `{bad}`: {call}"
                );
            }
            rest = &rest[i + 4..];
        }
    }
    assert!(
        lines >= 8,
        "found only {lines} log lines: the scan is broken"
    );
}
