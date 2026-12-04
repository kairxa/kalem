use std::collections::{BTreeMap, BTreeSet};

use zeroize::Zeroizing;

use super::local;
use super::oracle;
use super::oracle::{EntryInfo, Finding, LogVersion, PutInfo, Summary, check};
use super::scenarios;
use super::shrink;
use super::world;
use super::world::{AdoptionSeen, BatchSeen, DropCause, ExemptDrop, Marker, Op, World, WriterAct};
use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
use crate::crypto::secret::ProjectKey;
use crate::model::B3;
use crate::vault::VaultKeys;
mod exam5;
mod history_proof;
mod hygiene;
mod i1;
mod i2;
mod i3_chains;
mod i3_removes;
mod i3_renames;
mod p1;
mod p2;
mod p3;
mod p4;
mod sweep;
mod tombs_twins;
mod world_scenarios;

fn hand_ops() -> Vec<Op> {
    vec![
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 5 },
        Op::Edit { dev: 0, file: 0 },
        Op::ConcurrentEdit { file: 1, spare: 2 },
        Op::Join,
        Op::Tick { ms: 7 },
        Op::Rename {
            dev: 1,
            file: 1,
            to: 2,
        },
        Op::Trash { dev: 0, file: 0 },
        Op::Tick { ms: 6 },
        Op::Restore { dev: 0, file: 0 },
        Op::DeleteForGood { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
    ]
}

fn assert_seed_clean(seed: u64, hosted: bool, ops: &[Op]) {
    let (converged, findings, _) = super::scenarios::run_seed(seed, hosted, ops);
    if converged && findings.is_empty() {
        return;
    }
    let first = findings
        .first()
        .map(|finding| finding.check)
        .unwrap_or("I2");
    let shrunk = super::shrink::shrink(ops, |probe| {
        let mut world = World::new(seed, hosted);
        world.run(probe);
        let shrunk_converged = world.quiesce();
        let summary = Summary::gather(&mut world, shrunk_converged);
        let shrunk_findings = check(&summary, &world.keys);
        if first == "I2" && !shrunk_converged {
            return true;
        }
        shrunk_findings.iter().any(|finding| finding.check == first)
    });
    panic!(
        "seed {seed} hosted={hosted} ops={} converged={converged} broke {first}: {findings:?}\nshrunk:\n{}\nrerun: timeout 10m cargo test -p kalem-sync-engine --features vectors -- --ignored sim_sweep",
        ops.len(),
        super::shrink::format_ops(&shrunk)
    );
}

struct HourStats {
    puts: usize,
    gets: usize,
    lists: usize,
    writes: usize,
    copies: usize,
    scans: usize,
}

fn counts(world: &World) -> Vec<(usize, usize, usize, usize)> {
    world
        .devices
        .iter()
        .map(|device| {
            (
                device.counts.puts,
                device.counts.gets,
                device.counts.lists,
                device.counts.scans,
            )
        })
        .collect()
}

fn test_keys() -> VaultKeys {
    let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
    VaultKeys {
        rpid: "a".repeat(26),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

fn names(findings: &[Finding], check: &str) -> bool {
    findings.iter().any(|finding| finding.check == check)
}

fn act(op: usize, dev: usize, path: &str) -> WriterAct {
    WriterAct {
        op,
        dev,
        path: path.to_owned(),
        from: None,
        key: None,
        ident: None,
        broke: false,
        added: BTreeSet::new(),
        kalem: true,
        deleted: false,
        renamed: false,
        created: false,
        folder: false,
    }
}

fn batch(op: usize, dev: usize) -> BatchSeen {
    BatchSeen {
        op,
        dev,
        at: 0,
        copies: Vec::new(),
        renames: Vec::new(),
        failed_renames: Vec::new(),
        removes: Vec::new(),
        paired_removes: BTreeSet::new(),
        writes: Vec::new(),
        order: Vec::new(),
        entries: BTreeMap::new(),
        keys_at: BTreeMap::new(),
        stamps: BTreeMap::new(),
        sources: BTreeMap::new(),
        stales: 0,
        copied: Vec::new(),
        dropped: Vec::new(),
        eol_forms: BTreeMap::new(),
        id_swaps: Vec::new(),
    }
}

fn version(seq: usize, key: &str, path: &str) -> LogVersion {
    LogVersion {
        seq,
        key: key.to_owned(),
        path: path.to_owned(),
        stamp_c: 1 + seq as u64,
        stamp_d: "dddddddd".to_owned(),
        base: None,
        ident: None,
        markers: BTreeSet::new(),
        tomb: false,
        dev: 0,
        op: seq,
        at: 0,
        blake3: None,
        eol_forms: None,
    }
}

fn put(dev: usize, op: usize, key: &str, path: &str) -> PutInfo {
    PutInfo {
        dev,
        op,
        key: key.to_owned(),
        path: path.to_owned(),
        ..PutInfo::default()
    }
}

fn id_key(path: &str, id: &str) -> String {
    let ident = crate::model::Ident::parse(id).expect("a valid id");
    test_keys()
        .key_of(path, &crate::model::IdentOf::Id(ident))
        .as_str()
        .to_owned()
}
