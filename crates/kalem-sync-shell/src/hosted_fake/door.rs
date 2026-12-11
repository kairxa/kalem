use kalem_sync_engine::model::Key;
use kalem_sync_engine::remote::{Cond, Fault, Prefix, RemoteExec, RemoteOp, Reply};
use serde_json::json;

use super::{Fake, Fx, T0, sealed_file};

const DOOR_FAKE: &str = r#"
import { createFake } from "./fake/index.ts";
import { matchRoute } from "./contract/schema.ts";

const fake = createFake(() => {});
const seen = [];
const armed = new Map();
const server = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  async fetch(req) {
    const url = new URL(req.url);
    const path = url.pathname;
    if (path === "/test/reset" && req.method === "POST") {
      await fake.reset(await req.json());
      seen.length = 0;
      armed.clear();
      return new Response(null, { status: 204 });
    }
    if (path === "/test/door" && req.method === "POST") {
      const { mode, value } = await req.json();
      armed.set(mode, value);
      return new Response(null, { status: 204 });
    }
    if (path === "/test/seen" && req.method === "GET") return Response.json(seen);
    let response = await fake.fetch(req);
    const route = matchRoute(req.method, path).route?.name ?? null;
    const code = response.status >= 400 ? (await response.clone().json()).error : null;
    seen.push({ method: req.method, route, status: response.status, code });
    const object = req.method === "GET" && /\/o\//.test(path);
    const take = mode => {
      const value = armed.get(mode);
      armed.delete(mode);
      return value;
    };
    if (object && response.status === 200 && armed.has("etag")) {
      const headers = new Headers(response.headers);
      headers.set("ETag", `"${take("etag")}"`);
      response = new Response(await response.arrayBuffer(), { status: response.status, headers });
    } else if (req.method === "GET" && path.endsWith("/objects") && armed.has("list")) {
      const body = await response.json();
      body.items[0].version = take("list");
      response = Response.json(body, { status: 200, headers: response.headers });
    } else if (req.method === "GET" && path.endsWith("/changes") && armed.has("feed")) {
      const body = await response.json();
      body.changes[0].version = take("feed");
      response = Response.json(body, { status: 200, headers: response.headers });
    } else if (req.method === "PUT" && response.status === 201 && armed.has("receipt")) {
      const body = await response.json();
      const lie = take("receipt");
      if (lie === "shape") body.object = {};
      else body.object[lie.field] = lie.value;
      response = Response.json(body, { status: 201, headers: response.headers });
    }
    return response;
  },
});
console.log(`port=${server.port}`);
process.stdin.resume();
process.stdin.on("end", () => server.stop(true));
"#;

fn arm(fx: &Fx, mode: &str, value: serde_json::Value) {
    fx.fake.control_204(
        "/test/door",
        &json!({ "mode": mode, "value": value }).to_string(),
    );
}

#[test]
fn l5_the_door_refuses_bad_versions_and_receipts_over_http() {
    let Some(fake) = Fake::up_with_script(T0, &json!({}), Some(DOOR_FAKE)) else {
        return;
    };
    let fx = Fx::with_fake(fake);
    let mut remote = fx.bind();
    let put = |key: &Key, sealed: &kalem_sync_engine::vault::Sealed| RemoteOp::Put {
        epoch: Some(fx.epoch.clone()),
        key: key.clone(),
        cond: Cond::IfNoneMatchAny,
        body: sealed.clone(),
    };
    let (key, sealed) = sealed_file(&fx.keys, "door/honest.md", b"the honest receipt");
    let sent = (*sealed.sha256(), sealed.bytes().len() as u64, 1);
    let Ok(Reply::Stored {
        version: Some(_),
        receipt: Some(receipt),
    }) = remote.exec(&put(&key, &sealed))
    else {
        panic!("an honest PUT lands with its receipt");
    };
    assert!(
        receipt.states(&key, sent),
        "the real receipt states the write"
    );

    let past = "7".repeat(65);
    for bad in [past.as_str(), "", "10\"43"] {
        arm(&fx, "etag", json!(bad));
        assert_eq!(
            remote.exec(&RemoteOp::Get { key: key.clone() }).err(),
            Some(Fault::Refused(200)),
            "GET ETag {bad:?}"
        );
        arm(&fx, "list", json!(bad));
        assert_eq!(
            remote
                .exec(&RemoteOp::List {
                    prefix: Prefix::All,
                    after: None,
                })
                .err(),
            Some(Fault::Refused(200)),
            "listing row {bad:?}"
        );
        arm(&fx, "feed", json!(bad));
        assert_eq!(
            remote
                .exec(&RemoteOp::Changes {
                    since: None,
                    prefix: Prefix::All,
                })
                .err(),
            Some(Fault::Refused(200)),
            "feed row {bad:?}"
        );
    }
    let longest = "7".repeat(64);
    arm(&fx, "etag", json!(longest));
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: key.clone() }),
            Ok(Reply::Object { version, .. }) if version.as_str() == longest
        ),
        "a 64-character ETag passes"
    );

    let (shape_key, shape) = sealed_file(&fx.keys, "door/shape.md", b"no receipt");
    arm(&fx, "receipt", json!("shape"));
    assert_eq!(
        remote.exec(&put(&shape_key, &shape)).err(),
        Some(Fault::UnusableResponse)
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: shape_key }),
            Ok(Reply::Object { .. })
        ),
        "the write behind the unusable receipt landed"
    );
    for (field, value) in [
        ("key", json!(key.as_str())),
        ("hash", json!("0".repeat(64))),
        ("size", json!(1)),
    ] {
        let path = format!("door/{field}.md");
        let (lie_key, lie) = sealed_file(&fx.keys, &path, field.as_bytes());
        arm(&fx, "receipt", json!({ "field": field, "value": value }));
        let Ok(Reply::Stored {
            receipt: Some(receipt),
            ..
        }) = remote.exec(&put(&lie_key, &lie))
        else {
            panic!("{field}: a lying receipt still parses");
        };
        let sent = (*lie.sha256(), lie.bytes().len() as u64, 1);
        assert!(
            !receipt.states(&lie_key, sent),
            "{field}: it states another write"
        );
    }
    println!(
        "L5 door over HTTP: 3 bad versions refused at GET, listing, and feed; receipts judged"
    );
}
