use kalem_sync_engine::hosted::Platform;
use kalem_sync_engine::hosted::auth::Signup;
use kalem_sync_engine::meta::ProjectMeta;
use kalem_sync_engine::model::Key;
use kalem_sync_engine::remote::{Cond, RemoteExec, RemoteOp, Reply};
use kalem_sync_engine::vault::open;

use crate::sync::hosted::{SignupOut, challenge, signup};

use super::{DUMMY_TOKEN, Fx, account_key, auth_key, kdf, project_key, recovery_auth, sealed_file};

#[test]
fn hosted_traffic_canary() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    fx.http.set_tap();
    let marker = "e35canary-marker";
    let path = format!("canary/{marker}.md");
    let content = format!("the {marker} stands here");
    let (key, sealed) = sealed_file(&fx.keys, &path, content.as_bytes());
    let mut remote = fx.bind();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key.clone(),
                cond: Cond::IfNoneMatchAny,
                body: sealed,
            }),
            Ok(Reply::Stored { .. })
        ),
        "the marked PUT lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: key.clone() }),
            Ok(Reply::Object { .. })
        ),
        "the marked GET lands"
    );
    let asked = challenge(&fx.http, &fx.gov, fx.now).expect("the challenge issues");
    assert_eq!(
        fx.fake.solve(&asked.id, DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    let salt = [11u8; 16];
    let kd = kdf();
    let auth = auth_key();
    let rec = recovery_auth();
    let args = Signup {
        challenge: &asked.id,
        login: "e35canarywriter",
        salt: &salt,
        kdf: &kd,
        auth_key: &auth,
        recovery_auth: &rec,
        wrap_pw: b"wrap-pw-envelope-bytes",
        wrap_rec: b"wrap-rec-envelope-bytes",
        platform: Platform::Linux,
    };
    assert!(
        matches!(
            signup(&fx.http, &fx.gov, fx.now, &args).expect("sign-up answers"),
            SignupOut::SignedUp(_, _)
        ),
        "the canary login signs up"
    );
    let account = account_key();
    let meta = ProjectMeta {
        pk: project_key(),
        project_id: "proj-canary".to_owned(),
        title: format!("The {marker} Book"),
    };
    remote
        .write_kproject(fx.now, &account, &meta, &Cond::IfNoneMatchAny)
        .expect("k/project writes");
    let mut objects = 0;
    for tapped in fx.http.take_tap() {
        assert!(
            !tapped.path.contains(marker),
            "no marker in any URL: {}",
            tapped.path
        );
        assert!(
            !tapped.path.contains("e35canarywriter") && !tapped.path.contains(Fx::LOGIN),
            "no login in any URL: {}",
            tapped.path
        );
        let body = String::from_utf8_lossy(&tapped.body);
        let is_auth =
            tapped.path.starts_with("/v1/auth/") || tapped.path.starts_with("/v1/challenge");
        if !is_auth {
            assert!(
                !body.contains("e35canarywriter") && !body.contains(Fx::LOGIN),
                "a login only in the /auth bodies that take it: {}",
                tapped.path
            );
        }
        if tapped.method == "PUT" && tapped.path.contains("/o/") {
            objects += 1;
            assert!(!body.contains(marker), "no marker in any object body");
            assert!(!body.contains(&path), "no path in any object body");
            assert!(!body.contains(&meta.title), "no title in any object body");
            let at = tapped.path.find("/o/").expect("an object path") + 3;
            let key_text = &tapped.path[at..];
            if key_text.starts_with("k/") {
                let back =
                    kalem_sync_engine::vault::open_project(&account, &fx.vault, &tapped.body)
                        .expect("k/project opens");
                assert!(
                    back.title.contains(marker),
                    "the opened title holds the marker"
                );
            } else {
                let key = Key::parse(key_text).expect("the tapped key parses");
                match open(&fx.keys, &key, &tapped.body) {
                    Ok(kalem_sync_engine::vault::Opened::File(opened)) => {
                        assert!(
                            opened
                                .content
                                .windows(marker.len())
                                .any(|w| w == marker.as_bytes()),
                            "the opened content holds the marker"
                        );
                    }
                    _ => panic!("every object body opens"),
                }
            }
        } else {
            assert!(
                !body.contains(marker),
                "no marker in any body: {}",
                tapped.path
            );
        }
    }
    assert!(objects >= 2, "the tap saw the object bodies");
}

static PANICS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn capture_panics() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            PANICS
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(info.to_string());
            previous(info);
        }));
    });
}

pub(crate) fn assert_panics_clean(check: impl Fn(&str)) {
    let captured = PANICS.lock().unwrap_or_else(|p| p.into_inner()).clone();
    for message in &captured {
        check(message);
    }
}

pub(super) fn check_ipc_fixture() {
    let rows: Vec<_> = super::two_profile::MARKERS
        .iter()
        .map(|(source, marker)| {
            let patterns: Vec<String> = super::two_profile::spellings(marker)
                .into_iter()
                .filter(|bytes| bytes.len() >= 6)
                .map(|bytes| bytes.into_iter().map(char::from).collect())
                .collect();
            serde_json::json!({ "source": source, "marker": marker, "patterns": patterns })
        })
        .collect();
    let expected = serde_json::Value::Array(rows);
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/contract/sync-redaction-canary.json");
    if std::env::var("KALEM_SYNC_FIXTURES_WRITE").as_deref() == Ok("1") {
        let json = serde_json::to_string_pretty(&expected).unwrap();
        std::fs::write(&fixture, format!("{json}\n")).unwrap();
    }
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture).unwrap()).unwrap();
    assert_eq!(saved, expected);
}
