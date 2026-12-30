#![cfg(feature = "sync")]

use std::collections::BTreeSet;

use kalem_sync_engine::model::IdentOf;

use super::test_helpers::{copy_fixture, files_under, put, render_ident, scene};
use super::{
    BUILTIN_KINDS, CUSTOM_MAX_ID, CUSTOM_RESERVED, FOLDER_FILE, MAX_ID, TMP_SUFFIX, id_key,
    id_line, ident_of, in_scope, is_custom_id, is_note_ext, is_valid_id, split_frontmatter,
};

struct Row {
    path: &'static str,
    bytes: &'static [u8],
    scope: bool,
    id: Option<&'static str>,
    ident: Expect,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Expect {
    Out,
    Id(&'static str),
    NoId,
    Unp(Option<&'static str>),
}

use Expect::*;

const SCENE: &[u8] = b"---\nid: k7f3q2xd\ntitle: A\n---\nBody.\n";
const FOLDER: &[u8] = b"id: f0lder11\ntitle: X\norder: []\n";

const ROOFTOP: &[u8] = b"---\nid: r8w1n0te\ntitle: The Rooftop\nlabel: scene\nstatus: todo\n---\nThe city hummed below them. *Kai* didn't look up.\n\n> \"You came back,\" she said.\n";
const STASIUN: &[u8] = b"---\nid: k7f3q2xd\ntitle: Stasiun Gambir\nlabel: scene\nstatus: draft\nsynopsis: Mara menunggu kereta terakhir. Kai tidak datang.\nkeywords: [malam, hujan]\ntarget: 2500\nmeta:\n  pov: m4ta8ke1\n  story_date: 14 Jul 1998, malam\n  story_sort: 1998-07-14T22\n  location: Stasiun Gambir\n  plotlines: [main, kai-letters]\n---\nHujan mengguyur atap peron. {==Mara memeriksa ponselnya lagi.==}{>>Ponsel di 1998? Pager?<<}\n\nDia teringat Kai.[^1]\n\n[^1]: Gema adegan di atap.\n";
const CAFE: &[u8] = b"---\nid: h8n2v5qa\ntitle: Caf\xc3\xa9 M\xc3\xa9lancolie\nstatus: draft\n---\nLe caf\xc3\xa9 \xc3\xa9tait presque vide. Mara ordered a kopi tubruk anyway.\n";
const EKI: &[u8] = b"---\nid: e5k1m3wz\ntitle: \xe9\xa7\x85\xe3\x81\xae\xe3\x83\x9b\xe3\x83\xbc\xe3\x83\xa0\n---\nThe last train left without her.\n";
const KEDATANGAN_FOLDER: &[u8] = b"id: c2m9v4pa\ntitle: \"Bab 1: Kedatangan\"\nlabel: chapter\nstatus: revised\nsynopsis: Mara pulang ke Jakarta.\norder: [k7f3q2xd, r8w1n0te]\n";
const MANUSCRIPT_FOLDER: &[u8] = b"id: mnscrpt1\ntitle: Manuscript\norder: [c2m9v4pa, d4p7rt2e]\n";
const KALEM_YAML: &[u8] = b"format: 1\nid: p3x8c1qe\ntitle: Bintang Jatuh\nlang: id\ntargets: {project: 90000, session: 1000, unit: words}\nlabels: [scene, chapter, interlude]\nstatuses: [todo, draft, revised, done]\nplotlines:\n  - { id: main, name: Main plot }\n  - { id: kai-letters, name: Kai's letters }\nfields:\n  pov: { type: codex-ref, kind: character }\n  story_date: { type: text }\n  story_sort: { type: sort-key }\n  location: { type: text }\n  plotlines: { type: plotlines }\n";

const ROWS: &[Row] = &[
    Row { path: "manuscript/kedatangan/rooftop.md", bytes: ROOFTOP, scope: true, id: Some("r8w1n0te"), ident: Id("r8w1n0te") },
    Row { path: "manuscript/kedatangan/stasiun.md", bytes: STASIUN, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/departure/caf\u{e9}.md", bytes: CAFE, scope: true, id: Some("h8n2v5qa"), ident: Id("h8n2v5qa") },
    Row { path: "manuscript/departure/\u{9015}\u{306e}\u{30db}\u{30fc}\u{30e0}.md", bytes: EKI, scope: true, id: Some("e5k1m3wz"), ident: Id("e5k1m3wz") },
    Row { path: "manuscript/kedatangan/_folder.yaml", bytes: KEDATANGAN_FOLDER, scope: true, id: Some("c2m9v4pa"), ident: Id("c2m9v4pa") },
    Row { path: "manuscript/_folder.yaml", bytes: MANUSCRIPT_FOLDER, scope: true, id: Some("mnscrpt1"), ident: Id("mnscrpt1") },
    Row { path: "kalem.yaml", bytes: KALEM_YAML, scope: false, id: None, ident: Out },
    Row { path: "cuttings/cut_a1b2c3d4.md", bytes: b"---\nid: cut_a1b2c3d4\nkind: cutting\ntitle: Alternate opening\ncreated_at: \"2026-12-30T00:00:00Z\"\n---\nA cut paragraph.\n", scope: false, id: Some("cut_a1b2c3d4"), ident: Out },
    Row { path: "manuscript/id/plain.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/quoted.md", bytes: b"---\nid: \"k7f3q2xd\"\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/squoted.md", bytes: b"---\nid: 'k7f3q2xd'\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/comment.md", bytes: b"---\nid: k7f3q2xd # the scene\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/quoted-comment.md", bytes: b"---\nid: \"k7f3q2xd\" # the scene\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/anchor.md", bytes: b"---\nid: &a1 k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/id/tag.md", bytes: b"---\nid: !mine k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/id/block.md", bytes: b"---\nid: |\n  k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/flow.md", bytes: b"---\nid: {x: y}\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/id/repeated.md", bytes: b"---\nid: aaaaaaaa\nid: bbbbbbbb\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/id/dquoted-key.md", bytes: b"---\n\"id\": k7f3q2xd\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/squoted-key.md", bytes: b"---\n'id': k7f3q2xd\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/nested.md", bytes: b"---\nmeta:\n  id: k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/slashed.md", bytes: b"---\nid: ch1/scene\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/empty.md", bytes: b"---\nid:\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/long65.md", bytes: b"---\nid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/long64.md", bytes: b"---\nid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n---\nBody.\n", scope: true, id: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"), ident: Id("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa") },
    Row { path: "manuscript/id/dashed.md", bytes: b"---\nid: kalem-sync\n---\nBody.\n", scope: true, id: Some("kalem-sync"), ident: Id("kalem-sync") },
    Row { path: "manuscript/id/mismatched.md", bytes: b"---\nid: \"k7f3q2xd'\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/id/nospace-comment.md", bytes: b"---\nid: k7f3q2xd#x\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/nofm.md", bytes: b"Just body.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/fence-late.md", bytes: b"Body.\n---\nid: k7f3q2xd\n---\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/unclosed.md", bytes: b"---\nid: k7f3q2xd\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/closer-spaces.md", bytes: b"---\nid: k7f3q2xd\n---  \nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/dots-closer.md", bytes: b"---\nid: k7f3q2xd\n...\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/bom.md", bytes: b"\xef\xbb\xbf---\nid: k7f3q2xd\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/bom-body.md", bytes: b"\xef\xbb\xbfJust body.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/crlf.md", bytes: b"---\r\nid: k7f3q2xd\r\n---\r\nBody.\r\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/crlf-unclosed.md", bytes: b"---\r\nid: k7f3q2xd\r\nBody.\r\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/raw-body.md", bytes: b"---\nid: k7f3q2xd\n---\n\xff\xfe binary\n", scope: true, id: Some("k7f3q2xd"), ident: Unp(Some("k7f3q2xd")) },
    Row { path: "manuscript/id/raw-id.md", bytes: b"---\nid: k7\xff2xd\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/id/spaced-colon.md", bytes: b"---\nid : k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/id/upper-key.md", bytes: b"---\nID: k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/unbalanced.md", bytes: b"---\nid: \"k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/id/tabbed.md", bytes: b"---\nid:\tk7f3q2xd\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/padded.md", bytes: b"---\nid:   k7f3q2xd  \n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/second.md", bytes: b"---\ntitle: A\nid: k7f3q2xd\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/prefix.md", bytes: b"---\nxid: k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/tight.md", bytes: b"---\nid:k7f3q2xd\n---\nBody.\n", scope: true, id: Some("k7f3q2xd"), ident: Unp(Some("k7f3q2xd")) },
    Row { path: "manuscript/id/folded.md", bytes: b"---\nid: >\n  k7f3q2xd\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/idf/_folder.yaml", bytes: b"id: aaaaaaaa\nid: bbbbbbbb\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/emptyf/_folder.yaml", bytes: b"", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/crlff/_folder.yaml", bytes: b"id: k7f3q2xd\r\ntitle: X\r\n", scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/id/null.md", bytes: b"---\nid: null\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/null-cap.md", bytes: b"---\nid: Null\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/null-upper.md", bytes: b"---\nid: NULL\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/tilde.md", bytes: b"---\nid: ~\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/null-quoted.md", bytes: b"---\nid: \"null\"\n---\nBody.\n", scope: true, id: Some("null"), ident: Id("null") },
    Row { path: "manuscript/id/null-squoted.md", bytes: b"---\nid: 'null'\n---\nBody.\n", scope: true, id: Some("null"), ident: Id("null") },
    Row { path: "manuscript/id/null-cap-quoted.md", bytes: b"---\nid: \"Null\"\n---\nBody.\n", scope: true, id: Some("Null"), ident: Id("Null") },
    Row { path: "manuscript/id/null-cap-squoted.md", bytes: b"---\nid: 'Null'\n---\nBody.\n", scope: true, id: Some("Null"), ident: Id("Null") },
    Row { path: "manuscript/id/null-upper-quoted.md", bytes: b"---\nid: \"NULL\"\n---\nBody.\n", scope: true, id: Some("NULL"), ident: Id("NULL") },
    Row { path: "manuscript/id/null-upper-squoted.md", bytes: b"---\nid: 'NULL'\n---\nBody.\n", scope: true, id: Some("NULL"), ident: Id("NULL") },
    Row { path: "manuscript/id/tilde-quoted.md", bytes: b"---\nid: \"~\"\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/tilde-squoted.md", bytes: b"---\nid: '~'\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/true.md", bytes: b"---\nid: true\n---\nBody.\n", scope: true, id: Some("true"), ident: Id("true") },
    Row { path: "manuscript/id/number.md", bytes: b"---\nid: 123\n---\nBody.\n", scope: true, id: Some("123"), ident: Id("123") },
    Row { path: "manuscript/empty.md", bytes: b"", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/id/blankfm.md", bytes: b"---\n---\nBody.\n", scope: true, id: None, ident: NoId },
    Row { path: "manuscript/a.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/x/_folder.yaml", bytes: FOLDER, scope: true, id: Some("f0lder11"), ident: Id("f0lder11") },
    Row { path: "manuscript/_folder.yaml/x.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/mid/_folder.yaml/deep.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "trash/old.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "trash/sub/_folder.yaml", bytes: FOLDER, scope: true, id: Some("f0lder11"), ident: Id("f0lder11") },
    Row { path: "codex/characters/A.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "codex/places/B.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "codex/items/C.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "codex/lore/D.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "codex/custom/beasts/E.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "codex/custom/My Beasts/E.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "codex/custom/character/E.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "codex/stray.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "codex/custom/stray.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "research/x.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "research/x.markdown", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "research/x.MD", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "research/x.MARKDOWN", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "research/x.txt", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "research/x.pdf", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/draft.md.kalem-tmp", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "research/note.md.kalem-tmp", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/.hidden/x.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/.hidden.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/~bk.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/~d/x.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "research/~bk.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "research/sub/~deep.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/a.sync-conflict-20261022-101500-ABCDEFG.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "trash/a.sync-conflict-20261022-101500.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "codex/lore/x (Kai's conflicted copy 2026-10-22).md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "research/x (conflicted copy).md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "codex/characters/x.sync-conflict-20261022-101500-ABCDEFG.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "research/deep.sync-conflict-20261022-101500-ABCDEFG.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/x.sync-conflict-20261022-101500-ABCDEFG/s.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "research/x.sync-conflict-20261022-101500-ABCDEFG/s.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/rooftop-DESKTOP.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "notes.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "templates/x.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "collections.yaml", bytes: b"version: 1\n", scope: false, id: None, ident: Out },
    Row { path: "style.yaml", bytes: b"words:\n  - just\n", scope: false, id: None, ident: Out },
    Row { path: ".kalem/conflicts/x.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/deep/nest/s.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "codex/characters/crew/A.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "research/sub/deep.markdown", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/x.MD", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "codex/lore/n.txt", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "research/_folder.yaml/n.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "research/_folder.yaml", bytes: FOLDER, scope: false, id: Some("f0lder11"), ident: Out },
    Row { path: "codex/lore/_folder.yaml", bytes: FOLDER, scope: false, id: Some("f0lder11"), ident: Out },
    Row { path: "manuscript/no-frontmatter.md", bytes: b"Just body.\n", scope: true, id: None, ident: NoId },
    Row { path: "", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "Manuscript/a.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "trash/_folder.yaml", bytes: FOLDER, scope: false, id: Some("f0lder11"), ident: Out },
    Row { path: "codex/places/_folder.yaml/x.md", bytes: SCENE, scope: false, id: Some("k7f3q2xd"), ident: Out },
    Row { path: "manuscript/a.sync-conflict-xyz.md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/(conflicted copy).md", bytes: SCENE, scope: true, id: Some("k7f3q2xd"), ident: Id("k7f3q2xd") },
    Row { path: "manuscript/broken/readable.md", bytes: b"---\nid: j5aa0001\ntitle: [unclosed\n---\nBody.\n", scope: true, id: Some("j5aa0001"), ident: Unp(Some("j5aa0001")) },
    Row { path: "manuscript/broken/unreadable.md", bytes: b"---\nid: [unclosed\n---\nBody.\n", scope: true, id: None, ident: Unp(None) },
    Row { path: "manuscript/brokenf/_folder.yaml", bytes: b"id: [unclosed\n", scope: true, id: None, ident: Unp(None) },
];

#[test]
fn the_pinned_corpus_holds() {
    assert!(ROWS.len() >= 60, "the corpus holds {} rows", ROWS.len());
    for (i, row) in ROWS.iter().enumerate() {
        assert_eq!(
            in_scope(row.path),
            row.scope,
            "row {i} ({}) in_scope",
            row.path
        );
        assert_eq!(
            id_line(row.path, row.bytes).as_deref(),
            row.id,
            "row {i} ({}) id_line",
            row.path
        );
    }
}

#[test]
fn the_core_and_the_sim_agree_on_the_corpus() {
    use kalem_sync_engine::sim::{sim_id_line, sim_scope};
    for (i, row) in ROWS.iter().enumerate() {
        assert_eq!(
            sim_scope(row.path),
            in_scope(row.path),
            "row {i} ({}) scope: core {}, sim {}",
            row.path,
            in_scope(row.path),
            sim_scope(row.path)
        );
        assert_eq!(
            id_line(row.path, row.bytes),
            sim_id_line(row.path, row.bytes).map(|i| i.as_str().to_owned()),
            "row {i} ({}) id",
            row.path
        );
    }
}

#[test]
fn the_copied_rules_equal_the_cores() {
    use crate::codex::{self, kinds};
    use crate::conflicts;
    use crate::project::{format, frontmatter, ids};
    use crate::{fs, research};

    let mut values: Vec<String> = ROWS
        .iter()
        .filter_map(|r| r.id.map(str::to_string))
        .collect();
    values.extend(
        [
            "",
            &"a".repeat(64),
            &"a".repeat(65),
            "ch1/scene",
            "kalem-sync",
            "Scene_01",
            "a-b_c9",
            "a b",
            "a.b",
            "2024-01-01T10:00",
            "caf\u{e9}",
            "\u{9015}",
        ]
        .into_iter()
        .map(str::to_string),
    );
    assert_eq!(MAX_ID, ids::MAX_DISK_ID);
    for v in &values {
        assert_eq!(is_valid_id(v.as_bytes()), ids::is_valid(v), "id {v:?}");
    }
    let mut core: Vec<&str> = codex::KINDS
        .into_iter()
        .map(|k| codex::folder(k).strip_prefix("codex/").unwrap())
        .collect();
    core.sort();
    let mut copied = BUILTIN_KINDS.to_vec();
    copied.sort();
    assert_eq!(copied, core);
    assert_eq!(CUSTOM_MAX_ID, kinds::MAX_ID);
    let mut copied_reserved = CUSTOM_RESERVED.to_vec();
    copied_reserved.sort();
    let mut core_reserved = kinds::RESERVED.to_vec();
    core_reserved.sort();
    assert_eq!(copied_reserved, core_reserved);
    let mut names: Vec<String> = ROWS
        .iter()
        .filter_map(|r| {
            r.path
                .strip_prefix("codex/custom/")
                .and_then(|rest| rest.split('/').next().map(str::to_string))
        })
        .collect();
    names.extend(
        [
            "beasts",
            "a",
            "magic-1",
            "x9",
            "My Beasts",
            "character",
            "con",
            "custom",
            "UPPER",
            "a_b",
            "-a",
            "a-",
            "",
            &"a".repeat(40),
            &"a".repeat(41),
        ]
        .into_iter()
        .map(str::to_string),
    );
    for n in &names {
        assert_eq!(is_custom_id(n), kinds::is_custom_id(n), "custom {n:?}");
    }
    let mut conflict_names: Vec<&str> = ROWS.iter().flat_map(|r| r.path.split('/')).collect();
    conflict_names.extend([
        "a.sync-conflict-20261022-101500-ABCDEFG.md",
        "a.sync-conflict-20261022-101500.md",
        "a.sync-conflict-2026102-101500.md",
        "a.sync-conflict-20261022-10150.md",
        "a.sync-conflict-20261022-101500-ABC.md",
        "a.sync-conflict-20261022-101500-ABCDEFGH.md",
        "a.sync-conflict-20261022-101500-abcdefg.md",
        "a.sync-conflict-20261022-101500.md.bak",
        ".sync-conflict-20261022-101500.md",
        "x (Kai's conflicted copy 2026-10-22).md",
        "x (a) (Kai's conflicted copy 2026-10-22).md",
        "x (conflicted copy).md",
        "x (conflicted copy) (2).md",
        "x (conflicted copy) (2).md.bak",
        "(conflicted copy).md",
        "x ((conflicted copy)).md",
        "x (conflicted copy.md",
        "x conflicted copy.md",
        "plain.md",
        "_folder.yaml",
    ]);
    for n in &conflict_names {
        assert_eq!(
            super::is_conflict_name(n),
            conflicts::by_name(n).is_some(),
            "conflict {n:?}"
        );
    }
    assert!(is_note_ext("md") && is_note_ext("markdown") && !is_note_ext("txt"));
    let mut ext_names: Vec<&str> = ROWS
        .iter()
        .map(|r| r.path.rsplit('/').next().unwrap_or(r.path))
        .collect();
    ext_names.extend([
        "x.MD",
        "X.MarkDown",
        "x.txt",
        "x.pdf",
        ".md",
        "md",
        "a.",
        ".MD",
        "noext",
    ]);
    for n in &ext_names {
        let ours = match n.rfind('.') {
            Some(i) if i > 0 => is_note_ext(&n[i + 1..].to_lowercase()),
            _ => false,
        };
        assert_eq!(
            ours,
            research::is_note_ext(&research::ext_of(n)),
            "ext {n:?}"
        );
    }
    for (i, row) in ROWS.iter().enumerate() {
        for line in row.bytes.split(|b| *b == b'\n') {
            assert_eq!(
                id_key(line).is_some(),
                frontmatter::has_id_key(line),
                "row {i} ({}) line {line:?}",
                row.path
            );
        }
    }
    for (i, row) in ROWS.iter().enumerate() {
        let core = frontmatter::split(row.bytes);
        let copied = split_frontmatter(row.bytes);
        assert_eq!(
            copied.map(|(yaml, _)| yaml),
            core.has_frontmatter.then_some(core.yaml),
            "row {i} ({}) yaml",
            row.path
        );
        assert_eq!(
            copied.is_some(),
            core.has_frontmatter,
            "row {i} ({}) has",
            row.path
        );
        assert_eq!(
            copied.map(|(_, newline)| newline).unwrap_or("\n"),
            core.newline,
            "row {i} ({}) newline",
            row.path
        );
    }
    assert_eq!(FOLDER_FILE, format::FOLDER_FILE);
    assert_eq!(TMP_SUFFIX, fs::TMP_SUFFIX);
}

#[test]
fn the_scope_mirrors_reconcile() {
    use crate::project::Project;
    use crate::store::NodeData;

    let (_tmp, root) = copy_fixture("en-id");
    put(&root, "manuscript/a.md", &scene("aaaaaaa1", "A"));
    put(
        &root,
        "manuscript/x/_folder.yaml",
        "id: f0lderx1\ntitle: X\norder: []\n",
    );
    put(&root, "trash/old.md", &scene("bbbbbbb2", "Old"));
    put(
        &root,
        "trash/oldchap/_folder.yaml",
        "id: f0ldero2\ntitle: Old\norder: []\n",
    );
    put(&root, "trash/oldchap/gone.md", &scene("bbbbbbb3", "Gone"));
    put(
        &root,
        "trash/_folder.yaml",
        "id: trashtm1\ntitle: Trash\norder: []\n",
    );
    put(&root, "codex/characters/A.md", &scene("ccccccc1", "A"));
    put(&root, "codex/places/B.md", &scene("ccccccc2", "B"));
    put(&root, "codex/items/C.md", &scene("ccccccc3", "C"));
    put(&root, "codex/lore/D.md", &scene("ccccccc4", "D"));
    put(
        &root,
        "codex/characters/crew/A2.md",
        &scene("ccccccc5", "A2"),
    );
    put(&root, "codex/lore/note.txt", "not an entry\n");
    put(&root, "codex/stray.md", &scene("ccccccc6", "Stray"));
    put(&root, "codex/custom/beasts/E.md", &scene("ddddddd1", "E"));
    put(
        &root,
        "codex/custom/beasts/wild/E2.md",
        &scene("ddddddd2", "E2"),
    );
    put(
        &root,
        "codex/custom/My Beasts/F.md",
        &scene("ddddddd3", "F"),
    );
    put(
        &root,
        "codex/custom/character/G.md",
        &scene("ddddddd4", "G"),
    );
    put(&root, "codex/custom/stray.md", &scene("ddddddd5", "Stray"));
    put(
        &root,
        "codex/places/_folder.yaml/x.md",
        &scene("ccccccc7", "X"),
    );
    put(&root, "research/n.md", &scene("eeeeeee1", "N"));
    put(&root, "research/o.markdown", &scene("eeeeeee2", "O"));
    put(&root, "research/p.MD", &scene("eeeeeee3", "P"));
    put(&root, "research/sub/deep.md", &scene("eeeeeee4", "Deep"));
    put(&root, "research/x.txt", "not a note\n");
    put(&root, "research/x.pdf", "%PDF-1.4\n");
    put(&root, "research/~bk.md", &scene("eeeeeee5", "Tilde"));
    put(&root, "manuscript/~bk.md", &scene("aaaaaaa2", "Tilde"));
    put(&root, "codex/lore/~bk.md", &scene("ccccccc8", "Tilde"));
    put(
        &root,
        "manuscript/draft.md.kalem-tmp",
        &scene("aaaaaaa3", "Tmp"),
    );
    put(&root, "research/big.pdf.kalem-tmp", "%PDF-1.4\n");
    put(&root, "manuscript/.hidden.md", &scene("aaaaaaa4", "Hidden"));
    put(&root, "manuscript/.h/s.md", &scene("aaaaaaa5", "Hidden"));
    put(&root, "research/.h/n.md", &scene("eeeeeee6", "Hidden"));
    put(&root, "manuscript/rooftop.md", &scene("ffffffff1", "Roof"));
    put(
        &root,
        "manuscript/rooftop-DESKTOP.md",
        &scene("ffffffff1", "Roof"),
    );
    put(
        &root,
        "manuscript/r.sync-conflict-20261022-101500-ABCDEFG.md",
        &scene("ggggggg1", "Copy"),
    );
    put(
        &root,
        "trash/r.sync-conflict-20261022-101500.md",
        &scene("ggggggg2", "Copy"),
    );
    put(
        &root,
        "codex/items/y (Kai's conflicted copy 2026-10-22).md",
        &scene("ggggggg3", "Copy"),
    );
    put(
        &root,
        "research/y (conflicted copy).md",
        &scene("ggggggg4", "Copy"),
    );
    put(&root, "notes.md", &scene("hhhhhhh1", "Notes"));
    put(&root, "templates/x.md", &scene("hhhhhhh2", "X"));
    put(&root, "other/y.md", &scene("hhhhhhh3", "Y"));

    let p = Project::open(&root).unwrap();
    let guard = p.lock();
    let store = &guard.store;
    let mut expected = BTreeSet::new();
    for node in store.nodes.values() {
        match &node.data {
            NodeData::Doc(_) => {
                assert!(in_scope(&node.path), "doc {} out of scope", node.path);
                expected.insert(node.path.clone());
            }
            NodeData::Folder { .. } => {
                if node.path == "manuscript"
                    || node.path.starts_with("manuscript/")
                    || node.path.starts_with("trash/")
                {
                    let folder_file = format!("{}/_folder.yaml", node.path);
                    if root.join(&folder_file).is_file() {
                        assert!(in_scope(&folder_file), "{folder_file} out of scope");
                        expected.insert(folder_file);
                    }
                } else {
                    assert!(
                        node.path.starts_with("codex/") || node.path == "research",
                        "unexpected folder {}",
                        node.path
                    );
                }
            }
        }
    }
    for rel in files_under(&root) {
        if in_scope(&rel) {
            assert!(expected.contains(&rel), "{rel} in scope but not read");
        }
    }
    let paths: BTreeSet<&str> = store.nodes.values().map(|n| n.path.as_str()).collect();
    assert!(paths.contains("research/~bk.md"));
    assert!(!paths.contains("manuscript/~bk.md"));
    assert!(paths.contains("manuscript/rooftop.md"));
    assert!(paths.contains("manuscript/rooftop-DESKTOP.md"));
    assert!(!in_scope("trash/_folder.yaml"));
    assert!(root.join("trash/_folder.yaml").is_file());
}

#[test]
fn ident_of_holds_on_the_corpus() {
    let mut counts = [0; 4];
    for (i, row) in ROWS.iter().enumerate() {
        let got = ident_of(row.path, row.bytes);
        match (row.ident, &got) {
            (Expect::Out, IdentOf::Out) => counts[0] += 1,
            (Expect::Id(x), IdentOf::Id(got)) => {
                assert_eq!(got.as_str(), x, "row {i} ({}) ident", row.path);
                counts[1] += 1;
            }
            (Expect::NoId, IdentOf::NoId) => counts[2] += 1,
            (Expect::Unp(x), IdentOf::Unparseable { ident }) => {
                assert_eq!(
                    ident.as_ref().map(|id| id.as_str()),
                    x,
                    "row {i} ({}) ident",
                    row.path
                );
                counts[3] += 1;
            }
            _ => panic!(
                "row {i} ({}) ident: want {:?}, got {}",
                row.path,
                row.ident,
                render_ident(&got)
            ),
        }
    }
    assert!(
        counts.iter().all(|&n| n >= 5),
        "each result at least five times: {counts:?}"
    );
}

#[test]
fn ident_of_ids_are_engine_idents() {
    use crate::project::ids;
    use kalem_sync_engine::model::Ident;

    fn round_trips(id: &str, at: &str) {
        let parsed = Ident::parse(id);
        assert!(parsed.is_some(), "{at} {id:?} is not an ident");
        assert_eq!(parsed.unwrap().as_str(), id, "{at} {id:?} round-trip");
    }

    for (i, row) in ROWS.iter().enumerate() {
        let at = format!("row {i} ({})", row.path);
        if let Some(id) = row.id {
            round_trips(id, &at);
        }
        match row.ident {
            Expect::Id(x) | Expect::Unp(Some(x)) => round_trips(x, &at),
            _ => {}
        }
    }
    let edges = [
        String::new(),
        "a".repeat(64),
        "a".repeat(65),
        "café".to_string(),
        "駅".to_string(),
    ];
    for e in &edges {
        assert_eq!(
            Ident::parse(e).is_some(),
            ids::is_valid(e),
            "edge {e:?}: Ident::parse and ids::is_valid disagree"
        );
    }
}
