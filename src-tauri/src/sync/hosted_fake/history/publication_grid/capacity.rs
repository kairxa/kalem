use std::collections::BTreeMap;

use kalem_sync_engine::hosted::account::{AccountState, AccountView, parse_account};
use kalem_sync_engine::hosted::{QuotaKind, Response, StopKind};
use kalem_sync_engine::model::Lane;
use serde_json::{Value, json};

use super::book::{Book, edit, noise, notice_edits, publisher, settle, writer};
use super::*;
use crate::sync::hosted::{account_request, random_rpid, vault_create_proven};

const TEXT: &[u8] = b"---\nid: s1scene1\n---\nAn ordinary edit for the next chapter.\n";
const PATH: &str = "manuscript/new-scene.md";
const DAY: u64 = 86_400_000;

pub(super) fn account_view(fx: &Fx) -> AccountView {
    let response = fx.http.send(&account_request(), Some(fx.token())).unwrap();
    parse_account(&response).unwrap_or_else(|error| panic!("account parse failed: {error}"))
}

fn another_vault(fx: &Fx) -> String {
    let name = random_rpid().unwrap();
    let (vault, _) = vault_create_proven(&fx.http, &fx.gov, fx.now, fx.token(), &name, &|| {
        random_rpid().unwrap()
    })
    .unwrap();
    vault
}

fn profile_b(fx: &Fx, vault: &str) -> Publisher {
    let SigninOut::SignedIn(signed, _) = fx.signin_here(Fx::LOGIN, &fx.auth, None) else {
        panic!("the second profile signs in");
    };
    publisher(fx, vault, "dccccccc", signed.token.expose())
}

fn put_ballast(fx: &Fx, vault: &str, key: &str, bytes: &[u8]) -> Version {
    let response = ballast_response(fx, vault, key, bytes);
    assert_eq!(response.status(), 201, "ballast PUT {key}");
    crate::sync::hosted::other_key_version(&response).unwrap()
}

pub(super) fn ballast_response(fx: &Fx, vault: &str, key: &str, bytes: &[u8]) -> Response {
    let req = Request::new(Method::Put, format!("/v1/vaults/{vault}/o/{key}"))
        .header("If-None-Match", "*".to_owned())
        .header("Content-Length", bytes.len().to_string())
        .header("Kalem-Hash", crate::sync::hosted::hex256(&part_hash(bytes)))
        .bytes(bytes.to_vec());
    fx.http.send(&req, Some(fx.token())).unwrap()
}

fn fill_bytes(fx: &Fx, total: usize) {
    let vault = another_vault(fx);
    let data = vec![0; 5_000_000];
    let mut left = total;
    for index in 0..total.div_ceil(data.len()) {
        let size = left.min(data.len());
        put_ballast(fx, &vault, &format!("x/bytes-{index}"), &data[..size]);
        left -= size;
    }
    assert_eq!(account_view(fx).usage.bytes, total as u64);
}

fn start_checkpoint(rig: &mut Publisher, book: &Book, trial: bool) -> (CaptureReader, String) {
    let reader = book.reader();
    let front = book.discover(None)[0];
    stage_capture(&reader, rig, front, trial);
    let oid = front.oid.0.to_string();
    persist_intent(rig, &oid);
    (reader, oid)
}

fn text_book() -> Book {
    let mut book = Book::new();
    book.checkpoint(&[(STORY.to_owned(), book.blob(VERSIONS[0]))].into());
    book
}

fn refusal(
    rig: &mut Publisher,
    reader: &CaptureReader,
    want: HistoryReserveResource,
) -> Option<u64> {
    for _ in 0..2048 {
        supply_history_blob(reader, rig.now, &mut rig.engine);
        let mut reserve = None;
        let wait = rig.step_with(|remote, op| {
            let reply = remote.exec_proven(&op);
            if let Err(Fault::HistoryReserve { resource, wait }) = &reply.result {
                assert!(matches!(
                    op,
                    RemoteOp::HistoryAppend { .. } | RemoteOp::HistoryBlobCreate { .. }
                ));
                assert_eq!(*resource, want);
                reserve = Some(*wait);
            }
            reply
        });
        if let Some(until) = reserve {
            return until;
        }
        continue_publication(rig, wait);
    }
    panic!("History did not hit the expected {want:?} reserve")
}

fn pending(rig: &Publisher, fx: &Fx, oid: &str, resource: HistoryReserveResource) {
    let gov = fx.gov.lock();
    let status = rig.engine.status(&gov);
    assert!(status.history_publication.pending);
    assert!(status.history_publication.first_blocked);
    assert!(!status.history_inventory.confirmed);
    assert_eq!(
        status.history_publication.reserve.unwrap().resource,
        resource
    );
    assert_eq!(rig.engine.history_pending_oid(), Some(oid));
    assert!(rig.engine.history_confirmed_oid(1).is_none());
    assert_eq!(saved_outbox(rig)["oid"], oid);
    assert!(!gov.quota_holds());
    assert!(gov.admits(rig.now, Lane::Writes));
    assert!(gov.wait_until(rig.now, Lane::Writes).is_none());
}

fn live_create(rig: &mut Publisher) -> Result<Version, Fault> {
    edit(rig, PATH, TEXT);
    notice_edits(rig);
    for _ in 0..4096 {
        let mut result = None;
        let wait = rig.step_with(|remote, op| {
            let reply = remote.exec_proven(&op);
            if matches!(&op, RemoteOp::Put { key, cond: Cond::IfNoneMatchAny, .. } if key.as_str().starts_with("f/")) {
                result = Some(match &reply.result {
                    Ok(Reply::Stored { version: Some(version), .. }) => Ok(version.clone()),
                    Err(fault) => Err(fault.clone()),
                    _ => panic!("unexpected result for the priority create"),
                });
            }
            reply
        });
        if let Some(result) = result {
            return result;
        }
        if let Some(Some(at)) = wait {
            assert!(at > rig.now, "live create got a nonfuture wake");
            rig.now = at;
        } else {
            assert!(wait.is_none(), "live create became idle");
        }
    }
    panic!("live text did not reach its PUT")
}

fn check_priority(fx: &Fx, a: &mut Publisher, b: &mut Publisher) {
    let before = account_view(fx).usage;
    live_create(b).unwrap();
    settle(b);
    let after = account_view(fx);
    assert_eq!(after.usage.objects, before.objects + 1);
    assert!(after.usage.bytes > before.bytes && after.paused.is_empty());
    a.refresh();
    assert_eq!(a.local.get(PATH), Some(TEXT));
}

fn assert_seen(fx: &Fx, status: u16, code: &str) {
    assert!(
        fx.fake.seen().iter().any(|row| {
            row.method == "PUT" && row.status == status && row.code.as_deref() == Some(code)
        }),
        "the fake must serve HTTP {status} {code}"
    );
}

fn byte_boundary(fx: &Fx, storage: usize, trial: bool) {
    let ceiling = storage - 5_000_000.max(storage / 20);
    fill_bytes(fx, ceiling);
    let mut a = writer(fx);
    let mut b = profile_b(fx, &fx.vault);
    settle(&mut a);
    settle(&mut b);
    let book = text_book();
    let (reader, oid) = start_checkpoint(&mut a, &book, trial);
    assert_eq!(
        refusal(&mut a, &reader, HistoryReserveResource::Bytes),
        None
    );
    pending(&a, fx, &oid, HistoryReserveResource::Bytes);
    let response = put_history(
        fx,
        &fx.vault,
        &fx.epoch,
        &history_key(1).wire_key(),
        b"manifest admission probe",
        "*",
        None,
    );
    assert_eq!(response.status(), 429);
    assert_eq!(
        serde_json::from_slice::<Value>(response.body()).unwrap()["resource"],
        "bytes"
    );
    check_priority(fx, &mut a, &mut b);
    assert!(account_view(fx).usage.bytes > ceiling as u64);
    assert_seen(fx, 429, "history_reserve");
    assert!(
        fx.fake
            .seen()
            .iter()
            .all(|row| row.route.as_deref() != Some("upload-create"))
    );
    println!(
        "L4 capacity bytes {}: ceiling={ceiling}; pending and priority committed",
        if trial { "trial" } else { "paid scaled" }
    );
}

#[test]
fn l4_capacity_trial_bytes_keep_priority_text() {
    let Some(fx) = Fx::setup(json!({})) else {
        return;
    };
    assert_eq!(account_view(&fx).limits.storage, 100_000_000);
    byte_boundary(&fx, 100_000_000, true);
}

#[test]
fn l4_capacity_paid_bytes_keep_priority_text() {
    let storage = 120_000_000;
    let Some(fx) = Fx::setup(json!({"limits": {"paid": {"storage": storage}}})) else {
        return;
    };
    fx.fake
        .subscription(fx.account_id(), "paid-fixture", "active", T0 + 30 * DAY);
    let view = account_view(&fx);
    assert_eq!(view.state, AccountState::Active);
    assert_eq!(view.limits.storage, storage as u64);
    byte_boundary(&fx, storage, false);
}

#[test]
fn l4_capacity_object_slots_keep_priority_text() {
    let Some(fx) = Fx::setup(json!({})) else {
        return;
    };
    let vault = another_vault(&fx);
    let cap = account_view(&fx).limits.objects;
    let ceiling = cap - 1000.max(cap.div_ceil(20));
    for index in 0..ceiling {
        put_ballast(&fx, &vault, &format!("x/slot-{index}"), b"x");
    }
    assert_eq!(account_view(&fx).usage.objects, ceiling);
    let mut a = writer(&fx);
    let mut b = profile_b(&fx, &fx.vault);
    settle(&mut a);
    settle(&mut b);
    let book = text_book();
    let (reader, oid) = start_checkpoint(&mut a, &book, true);
    assert_eq!(
        refusal(&mut a, &reader, HistoryReserveResource::Objects),
        None
    );
    pending(&a, &fx, &oid, HistoryReserveResource::Objects);
    check_priority(&fx, &mut a, &mut b);
    assert_eq!(account_view(&fx).usage.objects, ceiling + 1);
    assert_seen(&fx, 429, "history_reserve");
    println!(
        "L4 capacity object slots: ceiling={ceiling}; priority committed slot {}",
        ceiling + 1
    );
}

#[test]
fn l4_capacity_write_meter_keeps_priority_text_and_honors_deadline() {
    let Some(fx) = Fx::setup(json!({"meters": {"writes": {"hold": 2882, "refillPerDay": 1440}}}))
    else {
        return;
    };
    fx.put_scratch(vec![1]);
    let mut a = writer(&fx);
    let mut b = profile_b(&fx, &fx.vault);
    settle(&mut a);
    settle(&mut b);
    let book = text_book();
    let (reader, oid) = start_checkpoint(&mut a, &book, true);
    let until = Millis::from_u64(a.now.as_u64() + 60_000);
    assert_eq!(
        refusal(&mut a, &reader, HistoryReserveResource::Writes),
        Some(60_000)
    );
    pending(&a, &fx, &oid, HistoryReserveResource::Writes);
    assert_eq!(
        a.engine
            .status(&fx.gov.lock())
            .history_publication
            .reserve
            .unwrap()
            .retry_at,
        until
    );
    let wire = put_history(
        &fx,
        &fx.vault,
        &fx.epoch,
        &history_key(1).wire_key(),
        b"write floor probe",
        "*",
        None,
    );
    assert_eq!(wire.status(), 429);
    assert_eq!(wire.header("Retry-After"), Some("60"));
    let body: Value = serde_json::from_slice(wire.body()).unwrap();
    assert_eq!(body["resource"], "writes");
    assert_eq!(body["until"], T0 + 60_000);
    check_priority(&fx, &mut a, &mut b);
    a.now = Millis::from_u64(until.as_u64() - 1);
    for _ in 0..32 {
        assert!(!supply_history_blob(&reader, a.now, &mut a.engine));
        if a.step_with(|remote, op| {
            assert!(!matches!(
                op,
                RemoteOp::HistoryBlobCreate { .. } | RemoteOp::HistoryAppend { .. }
            ));
            remote.exec_proven(&op)
        })
        .is_some()
        {
            break;
        }
    }
    assert_seen(&fx, 429, "history_reserve");
    fx.fake.advance(60_000);
    a.now = until;
    a.settle();
    assert!(
        a.engine
            .status(&fx.gov.lock())
            .history_publication
            .reserve
            .is_none()
    );
    assert_eq!(a.engine.history_pending_oid(), Some(oid.as_str()));
    assert!(account_view(&fx).paused.is_empty());
    println!(
        "L4 capacity write floor: until={} Retry-After=60; no account pause; priority committed; History hold expired",
        until.as_u64()
    );
}

fn plant_inline_book(fx: &Fx) -> Book {
    let mut remote = fx.bind();
    let keys = Publisher::keys(fx);
    let mut book = Book::new();
    let mut paths = BTreeMap::new();
    let mut left = 50_000_000;
    for index in 1..=12 {
        let size = left.min(4_200_000);
        let bytes = noise(size, index);
        let name = format!("scene-{index:02}.md");
        let path = format!("manuscript/{name}");
        let (key, body) = sealed_file(&keys, &path, &bytes);
        stored(
            remote
                .exec_proven(&RemoteOp::Put {
                    epoch: Some(fx.epoch.clone()),
                    key,
                    cond: Cond::IfNoneMatchAny,
                    body,
                })
                .result,
        );
        paths.insert(path, book.blob(&bytes));
        left -= size;
    }
    assert_eq!(left, 0);
    book.checkpoint(&paths);
    assert_eq!(account_view(fx).usage.objects, 12, "only inline live rows");
    book
}

#[test]
fn l4_capacity_first_full_can_pause_with_zero_confirmed_versions() {
    let Some(fx) = Fx::setup(json!({})) else {
        return;
    };
    let book = plant_inline_book(&fx);
    let mut a = writer(&fx);
    let mut b = profile_b(&fx, &fx.vault);
    settle(&mut a);
    settle(&mut b);
    let (reader, oid) = start_checkpoint(&mut a, &book, true);
    assert_eq!(
        refusal(&mut a, &reader, HistoryReserveResource::Bytes),
        None
    );
    pending(&a, &fx, &oid, HistoryReserveResource::Bytes);
    assert_eq!(a.history_appends, 0);
    let before = account_view(&fx).usage;
    assert!((90_000_000..=95_000_000).contains(&before.bytes));
    check_priority(&fx, &mut a, &mut b);
    assert_seen(&fx, 429, "history_reserve");
    println!(
        "L4 capacity first full: committed bytes at refusal={}; confirmed=0; priority committed",
        before.bytes
    );
}

fn hard_quota(fx: &Fx, kind: QuotaKind, code: &str) {
    let mut a = writer(fx);
    settle(&mut a);
    assert_eq!(live_create(&mut a).err(), Some(Fault::Quota(kind)));
    assert!(fx.gov.lock().quota_holds());
    assert_seen(fx, 507, code);
    println!("L4 capacity hard stop: 507 {code}");
}

#[test]
fn l4_capacity_hard_storage_quota_still_holds() {
    let Some(fx) = Fx::setup(json!({"limits": {"trial": {"storage": 1000}}})) else {
        return;
    };
    fx.put_scratch(vec![1; 1000]);
    hard_quota(&fx, QuotaKind::Storage, "quota_storage");
}

#[test]
fn l4_capacity_hard_object_quota_still_holds() {
    let Some(fx) = Fx::setup(json!({"limits": {"trial": {"objects": 1}}})) else {
        return;
    };
    fx.put_scratch(vec![1]);
    hard_quota(&fx, QuotaKind::Objects, "quota_objects");
}

#[test]
fn l4_capacity_held_bytes_still_return_busy() {
    let Some(fx) = Fx::setup(json!({"limits": {"trial": {"storage": 1000}}})) else {
        return;
    };
    for _ in 0..2 {
        let version = fx.put_scratch(vec![1; 1000]);
        fx.delete_scratch(&version);
    }
    let before = account_view(&fx).usage;
    assert_eq!((before.bytes, before.held), (0, 2000));
    let mut a = writer(&fx);
    settle(&mut a);
    assert_eq!(
        live_create(&mut a).err(),
        Some(Fault::Busy {
            retry_after: Some(900)
        })
    );
    assert!(fx.gov.lock().wait_until(a.now, Lane::Writes).is_some());
    assert_seen(&fx, 503, "busy");
    println!("L4 capacity hard stop: held-byte 503 busy Retry-After=900");
}

#[test]
fn l4_capacity_read_only_still_stops_writes() {
    let Some(fx) = Fx::setup(json!({})) else {
        return;
    };
    fx.fake.advance(15 * DAY);
    assert_eq!(account_view(&fx).state, AccountState::ReadOnly);
    let mut a = writer(&fx);
    settle(&mut a);
    assert_eq!(
        live_create(&mut a).err(),
        Some(Fault::Stop(StopKind::ReadOnly))
    );
    assert_eq!(fx.gov.lock().stopped(), Some(StopKind::ReadOnly));
    assert_seen(&fx, 402, "payment_required");
    println!("L4 capacity hard stop: 402 payment_required read_only");
}

pub(super) const LEASE_FAKE: &str = r#"
import { createFake } from "./fake/index.ts";
import { matchRoute } from "./contract/schema.ts";

let world;
const fake = createFake(next => { world = next; });
const seen = [];
const server = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  async fetch(req) {
    const path = new URL(req.url).pathname;
    if (path === "/test/reset" && req.method === "POST") {
      await fake.reset(await req.json());
      seen.length = 0;
      return new Response(null, { status: 204 });
    }
    if (path === "/test/thin" && req.method === "POST") {
      const { account, vault } = await req.json();
      const row = world.accounts.get(account)?.vaults.get(vault);
      if (!row) return new Response(null, { status: 404 });
      row.generation += 1;
      row.thinUntil = world.now + 60_000;
      return new Response(null, { status: 204 });
    }
    if (path === "/test/epoch" && req.method === "POST") {
      const { account, vault } = await req.json();
      const row = world.accounts.get(account)?.vaults.get(vault);
      if (!row) return new Response(null, { status: 404 });
      row.generation += 1;
      return new Response(null, { status: 204 });
    }
    if (path === "/test/seen" && req.method === "GET") return Response.json(seen);
    const response = await fake.fetch(req);
    const route = matchRoute(req.method, path).route?.name ?? null;
    const code = response.status >= 400 ? (await response.clone().json()).error : null;
    seen.push({ method: req.method, route, status: response.status, code });
    response.headers.set("Date", new Date(world.now).toUTCString());
    return response;
  },
});
console.log(`port=${server.port}`);
process.stdin.resume();
process.stdin.on("end", () => server.stop(true));
"#;

#[test]
fn l4_capacity_thinning_busy_scope_keeps_another_vault_writable() {
    let Some(fake) = Fake::up_with_script(T0, &json!({}), Some(LEASE_FAKE)) else {
        return;
    };
    let fx = Fx::with_fake(fake);
    let other = another_vault(&fx);
    let mut a = writer(&fx);
    let mut b = profile_b(&fx, &other);
    settle(&mut a);
    settle(&mut b);

    fx.fake.control_204(
        "/test/thin",
        &json!({"account": fx.account_id(), "vault": fx.vault}).to_string(),
    );
    let result = live_create(&mut a);
    let until = Millis::from_u64(a.now.as_u64() + 60_000);
    assert_eq!(result.err(), Some(Fault::ThinningBusy(60_000)));
    assert_seen(&fx, 503, "thinning_busy");
    assert_eq!(a.engine.status(&fx.gov.lock()).thinning_until, Some(until));
    assert!(fx.gov.lock().wait_until(a.now, Lane::Writes).is_none());
    live_create(&mut b).unwrap();
    settle(&mut b);
    assert!(b.engine.status(&fx.gov.lock()).thinning_until.is_none());
    assert_eq!(account_view(&fx).usage.objects, 1);
    println!("L4 capacity hard stop: 503 thinning_busy on leased vault, other vault committed");
}
