use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use kalem_core::cuttings::{CuttingCreateRequest, CuttingKind};
use kalem_core::export::pdf::{self, studio};
use kalem_core::export::{self, default_preset};
use kalem_core::fs::StdFs;
use kalem_core::model::{
    BinderNode, CodexKind, CompileFormat, DocxApplyMode, DocxReviewApplyRequest, DocxSceneDecision,
    DocxSceneMatch, InteriorPreset, MergeCompileChoice, MergeSeparator, MetaPatch, NodeKind,
    PageSize, SeriesBookLink, SeriesCreateBookRequest, SeriesPullFields, SeriesPullMode,
    SeriesPullRequest, SeriesRecord,
};
use kalem_core::project::backup::desktop::import_project_zip_desktop;
use kalem_core::project::backup::export_project_zip_with_skipped;
use kalem_core::project::docx_review::{apply_docx_review, inspect_docx};
use kalem_core::project::{HistoryConfig, Project};
use kalem_core::series::create::create_series_book_staged;
use kalem_core::series::pull::pull_codex_entry;
use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CANARY_CODEX: &str = "CANARY_CODEX_9X4Q7M";
const CANARY_RESEARCH: &str = "CANARY_RESEARCH_7M2P4K";
const CANARY_NOCOMPILE: &str = "CANARY_NOCOMPILE_5K8V3Z";

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }
}

struct Args {
    book: PathBuf,
    book2: Option<PathBuf>,
    out: PathBuf,
    seed: u64,
    steps: usize,
    neg_control: Option<String>,
    epubcheck_script: Option<PathBuf>,
}

fn parse_args() -> Args {
    let raw: Vec<String> = env::args().skip(1).collect();
    let mut book: Option<PathBuf> = None;
    let mut book2: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut seed: u64 = 20270102;
    let mut steps: usize = 16;
    let mut neg_control: Option<String> = None;
    let mut epubcheck_script: Option<PathBuf> = None;
    let mut i = 0;
    while i < raw.len() {
        match raw[i].as_str() {
            "--book" => {
                i += 1;
                book = Some(PathBuf::from(&raw[i]));
            }
            "--book2" => {
                i += 1;
                book2 = Some(PathBuf::from(&raw[i]));
            }
            "--out" => {
                i += 1;
                out = Some(PathBuf::from(&raw[i]));
            }
            "--seed" => {
                i += 1;
                seed = raw[i].parse().expect("valid u64 seed");
            }
            "--steps" => {
                i += 1;
                steps = raw[i].parse().expect("valid usize steps");
            }
            "--neg-control" => {
                i += 1;
                neg_control = Some(raw[i].clone());
            }
            "--epubcheck" => {
                i += 1;
                epubcheck_script = Some(PathBuf::from(&raw[i]));
            }
            other => panic!("unknown arg: {other}"),
        }
        i += 1;
    }
    Args {
        book: book.expect("--book <path> is required"),
        book2,
        out: out.expect("--out <dir> is required"),
        seed,
        steps,
        neg_control,
        epubcheck_script,
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create copy dir");
    for entry in fs::read_dir(src).expect("read src dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let s = entry.path();
        let d = dst.join(&name);
        let ft = entry.file_type().expect("file type");
        if ft.is_dir() {
            copy_dir_recursive(&s, &d);
        } else if ft.is_file() {
            fs::copy(&s, &d).expect("copy file");
        }
    }
}

fn attach_isolated_history(p: &mut Project, repos: &Path) {
    fs::create_dir_all(repos).expect("create repos");
    let mut cfg = HistoryConfig::new(repos.to_path_buf());
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    p.set_history(cfg);
}

fn collect_scenes(
    nodes: &[BinderNode],
    out: &mut Vec<(String, String, Option<String>)>,
    parent: Option<&str>,
) {
    for n in nodes {
        if n.kind == NodeKind::Doc {
            out.push((n.id.clone(), n.title.clone(), parent.map(|s| s.to_string())));
        }
        collect_scenes(&n.children, out, Some(&n.id));
    }
}

fn manuscript_scenes(p: &Project) -> Vec<(String, String, Option<String>)> {
    let tree = p.binder_tree().expect("binder tree");
    let mut out = Vec::new();
    collect_scenes(
        &tree.manuscript.children,
        &mut out,
        Some(&tree.manuscript.id),
    );
    out
}

fn snapshot_model(p: &Project) -> Vec<(String, String)> {
    manuscript_scenes(p)
        .into_iter()
        .map(|(id, _, _)| {
            let body = p.doc_read(&id).expect("doc_read").body;
            (id, body)
        })
        .collect()
}

fn assert_model_matches(p: &Project, model: &[(String, String)], context: &str) {
    let actual = snapshot_model(p);
    assert_eq!(
        actual.len(),
        model.len(),
        "{context}: scene count mismatch (actual={} model={})",
        actual.len(),
        model.len()
    );
    for (idx, ((aid, abody), (mid, mbody))) in actual.iter().zip(model.iter()).enumerate() {
        assert_eq!(
            aid, mid,
            "{context}: scene order mismatch at index {idx} (actual={aid} model={mid})"
        );
        if abody != mbody {
            panic!(
                "{context}: prose body mismatch on scene {aid} at index {idx} (actual_bytes={} model_bytes={})",
                abody.len(),
                mbody.len()
            );
        }
    }
}

fn rewrite_zip_parts<F>(zip_bytes: &[u8], mut transform: F) -> Vec<u8>
where
    F: FnMut(&str, Vec<u8>) -> Vec<u8>,
{
    let mut archive = ZipArchive::new(std::io::Cursor::new(zip_bytes)).expect("open zip");
    let mut cur = std::io::Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cur);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).expect("zip entry");
            let name = f.name().to_string();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).expect("read zip entry");
            let next = transform(&name, buf);
            zw.start_file(&name, opts).expect("start zip entry");
            zw.write_all(&next).expect("write zip entry");
        }
        zw.finish().expect("finish zip");
    }
    cur.into_inner()
}

fn scan_for_canaries(haystack: &str, surface: &str) {
    for c in [CANARY_CODEX, CANARY_RESEARCH, CANARY_NOCOMPILE] {
        assert!(
            !haystack.contains(c),
            "PRIVACY LEAK: {c} found in {surface}"
        );
    }
}

fn normalize_words(s: &str) -> Vec<String> {
    s.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect()
}

fn canonicalize_out_target(out: &Path) -> PathBuf {
    let abs = if out.is_absolute() {
        out.to_path_buf()
    } else {
        env::current_dir().expect("cwd").join(out)
    };
    let mut existing = abs.clone();
    let mut suffix = Vec::new();
    while !existing.exists() {
        let name = existing
            .file_name()
            .expect("out path must have a valid ancestor")
            .to_os_string();
        suffix.push(name);
        existing = existing
            .parent()
            .expect("out path must have an existing parent")
            .to_path_buf();
    }
    let mut resolved = fs::canonicalize(&existing).expect("canonicalize out parent");
    for part in suffix.into_iter().rev() {
        resolved.push(part);
    }
    resolved
}

fn assert_disjoint_out(out: &Path, input: &Path, label: &str) {
    let out_c = canonicalize_out_target(out);
    let in_c = fs::canonicalize(input).expect("canonicalize input book path");
    assert!(
        !out_c.starts_with(&in_c) && !in_c.starts_with(&out_c),
        "--out overlaps {label}; refusing to run"
    );
}

fn find_safe_split_pos(body: &str) -> Option<usize> {
    let start = body
        .char_indices()
        .find(|&(idx, _)| idx >= 20)
        .map(|(idx, _)| idx)?;
    let rel = body[start..].find("\n\n")?;
    let pos = start + rel + 2;
    if pos < body.len() && body.is_char_boundary(pos) {
        Some(pos)
    } else {
        None
    }
}

fn main() {
    let args = parse_args();
    let t_start = Instant::now();
    assert!(
        !args.out.exists(),
        "--out already exists; supply a fresh non-existent output directory"
    );
    assert_disjoint_out(&args.out, &args.book, "--book");
    if let Some(ref b2) = args.book2 {
        assert_disjoint_out(&args.out, b2, "--book2");
    }
    fs::create_dir_all(&args.out).expect("create out dir");

    let book1_copy = args.out.join("book1-copy");
    let repos1 = args.out.join("repos1");
    copy_dir_recursive(&args.book, &book1_copy);

    let mut project = Project::open(&book1_copy).expect("open copied book1");
    attach_isolated_history(&mut project, &repos1);
    let orig_project_id = project.snapshot().expect("snapshot").project.id.clone();

    let initial_scenes = manuscript_scenes(&project);
    assert!(
        initial_scenes.len() >= 2,
        "book must contain at least 2 scenes, got {}",
        initial_scenes.len()
    );
    let first_scene_id = initial_scenes[0].0.clone();

    let first_read = project.doc_read(&first_scene_id).expect("read first scene");
    let injected_tag = "GAUNTLET_ANCHOR_PROSE_42";
    let plain_review_target = "The harbour ferry waited quietly beside the cedar pier.";
    let synthetic_constructs = format!(
        "\n\n{plain_review_target}\n\n{injected_tag} Beneath the {{夜空|よぞら}} harbour lantern[^gfn1], the courier kept {{++gauntlet-revision++}} silent.\n\n[^gfn1]: Gauntlet synthetic footnote."
    );
    let mut updated_first = format!("{}{}", first_read.body, synthetic_constructs);
    if args.neg_control.as_deref() == Some("leak-canary-prose") {
        updated_first.push_str(&format!("\n\nLeaked marker: {CANARY_CODEX}\n"));
    }
    project
        .doc_write(&first_scene_id, &updated_first, &first_read.hash)
        .expect("inject synthetic constructs");

    let codex_created = project
        .codex_create(CodexKind::Character, "Gauntlet Secret Keeper", &[], None)
        .expect("create codex canary");
    let codex_doc = project.doc_read(&codex_created.id).expect("read codex");
    project
        .doc_write(
            &codex_created.id,
            &format!("Secret dossier: {CANARY_CODEX}\n"),
            &codex_doc.hash,
        )
        .expect("write codex canary");

    fs::create_dir_all(book1_copy.join("research")).expect("create research dir");
    fs::write(
        book1_copy.join("research/gauntlet-canary.md"),
        format!(
            "---\ntitle: Gauntlet Research Note\n---\n\nPrivate research note: {CANARY_RESEARCH}\n"
        ),
    )
    .expect("write research canary");

    let hidden_parent = initial_scenes[0]
        .2
        .clone()
        .unwrap_or_else(|| "manuscript".to_string());
    let hidden_scene = project
        .node_create(
            &hidden_parent,
            NodeKind::Doc,
            "Gauntlet Uncompiled Scene",
            None,
            None,
        )
        .expect("create compile-off canary scene");
    let hidden_doc = project
        .doc_read(&hidden_scene.id)
        .expect("read hidden scene");
    project
        .doc_write(
            &hidden_scene.id,
            &format!("Excluded scene secret: {CANARY_NOCOMPILE}\n"),
            &hidden_doc.hash,
        )
        .expect("write hidden scene");
    project
        .doc_set_meta(
            &hidden_scene.id,
            &MetaPatch {
                compile: Some(Some(false)),
                ..Default::default()
            },
        )
        .expect("disable compile on canary scene");

    let mut model = snapshot_model(&project);
    let mut rng = Rng(args.seed);
    let mut expected_cuttings: BTreeMap<String, String> = BTreeMap::new();
    let mut splits_done = 0usize;
    let mut merges_done = 0usize;
    let mut cuttings_done = 0usize;
    let mut reopens_done = 0usize;

    for step in 0..args.steps {
        let op = step % 5;
        match op {
            0 => {
                let idx = rng.usize(model.len());
                let (sid, old_body) = model[idx].clone();
                if sid == hidden_scene.id {
                    continue;
                }
                let cur = project.doc_read(&sid).expect("read for edit");
                let addition = format!("\n\nGauntlet step {step} prose line with café — 日本語.");
                let next = format!("{old_body}{addition}");
                project
                    .doc_write(&sid, &next, &cur.hash)
                    .expect("write edit");
                model[idx].1 = next;
            }
            1 => {
                let candidates: Vec<usize> = model
                    .iter()
                    .enumerate()
                    .filter(|(_, (id, body))| {
                        id != &hidden_scene.id && body.contains("\n\n") && body.len() > 80
                    })
                    .map(|(i, _)| i)
                    .collect();
                if let Some(&idx) = candidates.get(rng.usize(candidates.len().max(1))) {
                    let (sid, body) = model[idx].clone();
                    if let Some(pos) = find_safe_split_pos(&body) {
                        let utf16: u32 = body[..pos].encode_utf16().count() as u32;
                        let cur = project.doc_read(&sid).expect("read before split");
                        let inst = project.open_instance();
                        let res = project
                            .scene_split(
                                &inst,
                                &sid,
                                utf16,
                                &format!("Gauntlet Split {step}"),
                                &cur.hash,
                                None,
                            )
                            .expect("scene_split");
                        let left = project.doc_read(&res.original_id).expect("read left").body;
                        let right = project.doc_read(&res.new_node.id).expect("read right").body;
                        let orig_words = normalize_words(&body);
                        let split_words = normalize_words(&format!("{left} {right}"));
                        assert_eq!(
                            split_words, orig_words,
                            "split altered ordered prose on step {step}"
                        );
                        model[idx].1 = left;
                        model.insert(idx + 1, (res.new_node.id, right));
                        splits_done += 1;
                    }
                }
            }
            2 => {
                let scenes = manuscript_scenes(&project);
                let mut pair: Option<(usize, String, String)> = None;
                for i in 0..scenes.len().saturating_sub(1) {
                    if scenes[i].2 == scenes[i + 1].2
                        && scenes[i].0 != hidden_scene.id
                        && scenes[i + 1].0 != hidden_scene.id
                        && scenes[i].0 != first_scene_id
                    {
                        pair = Some((i, scenes[i].0.clone(), scenes[i + 1].0.clone()));
                        break;
                    }
                }
                if let Some((idx, a_id, b_id)) = pair {
                    let ids = vec![a_id.clone(), b_id.clone()];
                    let preview = project.scenes_merge_preview(&ids).expect("merge preview");
                    let mut body_hashes = BTreeMap::new();
                    let mut file_hashes = BTreeMap::new();
                    for item in &preview.items {
                        body_hashes.insert(item.id.clone(), item.body_hash.clone());
                        file_hashes.insert(item.id.clone(), item.file_hash.clone());
                    }
                    let inst = project.open_instance();
                    let compile_choice = if preview.mixed_compile {
                        Some(MergeCompileChoice::Include)
                    } else {
                        None
                    };
                    let merged = project
                        .scenes_merge(
                            &inst,
                            &ids,
                            MergeSeparator::BlankLine,
                            compile_choice,
                            &body_hashes,
                            &file_hashes,
                        )
                        .expect("scenes_merge");
                    let merged_body = project
                        .doc_read(&merged.target_id)
                        .expect("read merged")
                        .body;
                    let before_words =
                        normalize_words(&format!("{} {}", model[idx].1, model[idx + 1].1));
                    let after_words = normalize_words(&merged_body);
                    assert_eq!(
                        after_words, before_words,
                        "merge altered ordered prose on step {step}"
                    );
                    model[idx] = (merged.target_id, merged_body);
                    model.remove(idx + 1);
                    merges_done += 1;
                }
            }
            3 => {
                let snippet = format!("Gauntlet cutting snippet #{step} with café.");
                let inst = project.open_instance();
                let item = project
                    .cutting_create(
                        &inst,
                        CuttingCreateRequest {
                            kind: CuttingKind::Cutting,
                            title: Some(format!("Cut {step}")),
                            source_scene_id: Some(first_scene_id.clone()),
                            source_title: Some("Opening".into()),
                            body: snippet.clone(),
                        },
                    )
                    .expect("cutting_create");
                expected_cuttings.insert(item.id, snippet);
                cuttings_done += 1;
            }
            _ => {
                project.flush().expect("flush before close");
                project.close().expect("close");
                project = Project::open(&book1_copy).expect("reopen book1");
                attach_isolated_history(&mut project, &repos1);
                reopens_done += 1;
            }
        }
        assert_model_matches(&project, &model, &format!("after step {step}"));
    }

    if args.neg_control.as_deref() == Some("drop-paragraph") {
        model[0].1.push_str("\n\nDeliberately missing paragraph.");
    }
    if args.neg_control.as_deref() == Some("swap-scenes") && model.len() >= 2 {
        model.swap(0, 1);
    }
    assert_model_matches(&project, &model, "final model verification");

    for (cid, expected_body) in &expected_cuttings {
        let detail = project.cutting_read(cid).expect("cutting survives reopen");
        assert_eq!(
            detail.body.trim(),
            expected_body.trim(),
            "cutting mismatch {cid}"
        );
    }

    if args.steps >= 5 {
        assert!(splits_done >= 1, "expected at least 1 split to run");
        assert!(merges_done >= 1, "expected at least 1 merge to run");
        assert!(cuttings_done >= 1, "expected at least 1 cutting to run");
    }

    let yaml_path = book1_copy.join("kalem.yaml");
    let orig_yaml = fs::read_to_string(&yaml_path).expect("read book1 kalem.yaml");
    let had_publish = orig_yaml.contains("\npublish:");
    if !had_publish {
        let with_publish = format!(
            "{orig_yaml}\npublish:\n  site_id: gauntlet_synthetic_site\n  slug: gauntlet-synthetic\n"
        );
        fs::write(&yaml_path, with_publish).expect("inject synthetic publish binding");
    }

    let zip_path = args.out.join("backup.zip");
    let skipped = export_project_zip_with_skipped(&book1_copy, &zip_path).expect("export zip");
    if !had_publish {
        fs::write(&yaml_path, orig_yaml).expect("restore book1 kalem.yaml");
    }
    if args.neg_control.as_deref() == Some("corrupt-zip") {
        let mut bytes = fs::read(&zip_path).expect("read zip");
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        fs::write(&zip_path, &bytes).expect("write corrupted zip");
    }
    let restore_parent = args.out.join("restored-parent");
    fs::create_dir_all(&restore_parent).expect("create restore parent");
    let (restored_root, _guard) = import_project_zip_desktop(
        &zip_path,
        &restore_parent,
        Some(&book1_copy),
        None,
        None,
        |_| Ok(false),
    )
    .expect("import_project_zip_desktop");
    let restored = Project::open(&restored_root).expect("open restored project");
    let restored_id = restored
        .snapshot()
        .expect("restored snapshot")
        .project
        .id
        .clone();
    assert_ne!(
        restored_id, orig_project_id,
        "restored backup must receive a fresh project_id"
    );
    assert_model_matches(&restored, &model, "restored zip backup");
    let restored_yaml =
        fs::read_to_string(restored_root.join("kalem.yaml")).expect("read restored kalem.yaml");
    assert!(
        !restored_yaml.contains("\npublish:"),
        "restored backup must not retain a publish binding"
    );
    restored.close().expect("close restored");

    let mut series_pulled = 0usize;
    let mut series_seeded = 0u32;
    if let Some(ref b2_src) = args.book2 {
        let book2_copy = args.out.join("book2-copy");
        let repos2 = args.out.join("repos2");
        copy_dir_recursive(b2_src, &book2_copy);
        let mut project2 = Project::open(&book2_copy).expect("open book2 copy");
        attach_isolated_history(&mut project2, &repos2);
        let p2_id = project2.snapshot().expect("p2 snap").project.id.clone();
        let record = SeriesRecord {
            id: "ser_a1b2c3d4".into(),
            title: "Gauntlet Series".into(),
            books: vec![
                SeriesBookLink {
                    project_id: orig_project_id.clone(),
                    path: book1_copy.display().to_string(),
                    book_number: Some("1".into()),
                    last_known_title: "Book A".into(),
                },
                SeriesBookLink {
                    project_id: p2_id.clone(),
                    path: book2_copy.display().to_string(),
                    book_number: Some("2".into()),
                    last_known_title: "Book B".into(),
                },
            ],
        };
        let src_codex_path = book1_copy
            .join("codex")
            .join("characters")
            .join(format!("{}.md", codex_created.id));
        let src_hash = if src_codex_path.exists() {
            blake3::hash(&fs::read(&src_codex_path).expect("read codex file"))
                .to_hex()
                .to_string()
        } else {
            let mut found = String::new();
            for entry in fs::read_dir(book1_copy.join("codex/characters")).expect("read codex dir")
            {
                let path = entry.expect("entry").path();
                if path.extension().and_then(|s| s.to_str()) == Some("md") {
                    let raw = fs::read(&path).expect("read md");
                    if String::from_utf8_lossy(&raw).contains(&codex_created.id) {
                        found = blake3::hash(&raw).to_hex().to_string();
                        break;
                    }
                }
            }
            found
        };
        assert!(
            !src_hash.is_empty(),
            "failed to locate source codex file for series pull"
        );
        let pulled = pull_codex_entry(
            &project2.shared(),
            &record,
            &SeriesPullRequest {
                expected_instance: project2.open_instance(),
                series_id: record.id.clone(),
                source_project_id: orig_project_id.clone(),
                source_entry_id: codex_created.id.clone(),
                expected_source_file_hash: src_hash,
                mode: SeriesPullMode::Copy,
                target_entry_id: None,
                expected_target_file_hash: None,
                fields: SeriesPullFields::all(),
            },
        )
        .expect("pull_codex_entry into book2 copy");
        assert!(pulled.entry.is_some(), "pulled entry must be created");
        series_pulled += 1;
        let book3_dest = args.out.join("book3-staged");
        let staged = create_series_book_staged(
            &record,
            &SeriesCreateBookRequest {
                series_id: record.id.clone(),
                dest_path: book3_dest.display().to_string(),
                title: "Gauntlet Seeded Book".into(),
                book_number: Some("3".into()),
                lang: None,
                seed_from_project_id: Some(orig_project_id.clone()),
                seed_codex: true,
                seed_calendar: true,
            },
            &book3_dest,
        )
        .expect("create_series_book_staged");
        series_seeded = staged.seeded_entries;
        assert!(
            series_seeded > 0,
            "seeded book must carry forward codex entries"
        );
        project2.close().expect("close book2 copy");
    }

    let out_docx = args.out.join("compiled.docx");
    let docx_preset = default_preset(CompileFormat::Docx);
    let docx_input = project
        .compile_input(&docx_preset)
        .expect("docx compile_input");
    export::compile_to(
        &docx_input,
        &docx_preset,
        &out_docx,
        &StdFs,
        pdf::bundled_fonts(),
        1,
        &mut |_| {},
    )
    .expect("compile docx");

    let (zero_plan, _) = inspect_docx(&project, &out_docx).expect("inspect pristine docx");
    assert!(
        zero_plan.manifest_found,
        "pristine docx must contain manifest"
    );
    let pristine_diffs: usize = zero_plan.scenes.iter().map(|s| s.changes.len()).sum();
    assert_eq!(
        pristine_diffs, 0,
        "pristine docx round-trip must have 0 diffs"
    );

    let docx_bytes = fs::read(&out_docx).expect("read compiled docx");
    {
        let mut docx_zip =
            ZipArchive::new(std::io::Cursor::new(&docx_bytes)).expect("open compiled docx");
        for i in 0..docx_zip.len() {
            let mut f = docx_zip.by_index(i).expect("docx entry");
            let name = f.name().to_string();
            if name.ends_with(".xml") {
                let mut text = String::new();
                if f.read_to_string(&mut text).is_ok() {
                    scan_for_canaries(&text, &format!("DOCX ({name})"));
                }
            }
        }
    }
    let mut tracked_bytes = rewrite_zip_parts(&docx_bytes, |name, buf| {
        if name == "word/document.xml" {
            let s = String::from_utf8(buf).expect("utf8 doc xml");
            if args.neg_control.as_deref() == Some("drop-docx-ins") {
                return s.into_bytes();
            }
            let injected = s.replacen(
                "The harbour ferry waited quietly beside the cedar pier.",
                r#"The harbour ferry </w:t></w:r><w:del w:id="902" w:author="Editor" w:date="2027-01-01T12:00:00Z"><w:r><w:delText>waited</w:delText></w:r></w:del><w:ins w:id="901" w:author="Editor" w:date="2027-01-01T12:00:00Z"><w:r><w:t xml:space="preserve">lingered</w:t></w:r></w:ins><w:r><w:t xml:space="preserve"> quietly beside the cedar pier."#,
                1,
            );
            injected.into_bytes()
        } else {
            buf
        }
    });
    let tracked_path = args.out.join("tracked.docx");
    fs::write(&tracked_path, &tracked_bytes).expect("write tracked docx");
    let _ = &mut tracked_bytes;

    let (tracked_plan, tracked_session) =
        inspect_docx(&project, &tracked_path).expect("inspect tracked docx");
    let tracked_changes: usize = tracked_plan.scenes.iter().map(|s| s.changes.len()).sum();
    assert!(
        tracked_changes >= 1,
        "tracked docx must detect injected w:ins/comment changes"
    );

    let lo_profile = args.out.join("lo-profile");
    let lo_out = args.out.join("lo-out");
    fs::create_dir_all(&lo_profile).expect("lo profile");
    fs::create_dir_all(&lo_out).expect("lo out");
    let lo_status = Command::new("soffice")
        .arg("--headless")
        .arg(format!(
            "-env:UserInstallation=file://{}",
            lo_profile.display()
        ))
        .arg("--convert-to")
        .arg("docx")
        .arg("--outdir")
        .arg(&lo_out)
        .arg(&tracked_path)
        .status()
        .expect("run soffice");
    assert!(lo_status.success(), "soffice --convert-to docx failed");
    let lo_docx = lo_out.join("tracked.docx");
    let (lo_plan, _) =
        inspect_docx(&project, &lo_docx).expect("inspect LibreOffice-rewritten docx");
    let lo_anchored = lo_plan
        .scenes
        .iter()
        .filter(|s| s.match_kind == DocxSceneMatch::Anchored)
        .count();
    let lo_fallback = lo_plan
        .scenes
        .iter()
        .filter(|s| s.match_kind != DocxSceneMatch::Anchored)
        .count();
    let lo_changes: usize = lo_plan.scenes.iter().map(|s| s.changes.len()).sum();
    let lo_saw_injected = lo_plan.scenes.iter().any(|s| {
        s.changes.iter().any(|c| {
            [
                c.before.as_deref(),
                c.after.as_deref(),
                c.base.as_deref(),
                c.live.as_deref(),
            ]
            .into_iter()
            .flatten()
            .any(|t| t.contains("lingered") || t.contains("waited"))
        })
    });
    assert!(
        lo_changes >= 1 && lo_saw_injected,
        "LibreOffice-rewritten docx must report the injected waited->lingered revision (lo_changes={lo_changes}, saw_injected={lo_saw_injected})"
    );

    let first_docx_scene = tracked_plan
        .scenes
        .iter()
        .find(|s| s.changes.iter().any(|c| !c.advisory_only && !c.structural))
        .expect("scene with applicable changes");
    let applicable_ids: Vec<String> = first_docx_scene
        .changes
        .iter()
        .filter(|c| !c.advisory_only && !c.structural)
        .map(|c| c.id.clone())
        .collect();
    let apply_res = apply_docx_review(
        &project.shared(),
        &tracked_session,
        &DocxReviewApplyRequest {
            review_token: tracked_plan.review_token.clone(),
            expected_instance: tracked_plan.project_instance.clone(),
            decisions: vec![DocxSceneDecision {
                key: first_docx_scene.key.clone(),
                mode: DocxApplyMode::ImportAsCriticMarkup,
                included_changes: applicable_ids,
                import_as_new: false,
            }],
            accepted_chapter_renames: vec![],
        },
    )
    .expect("apply_docx_review");
    assert!(
        apply_res.applied_changes >= 1,
        "expected applied DOCX changes"
    );

    for (label, page_size) in [
        ("kdp-6x9", PageSize::Trade),
        ("id-13x19", PageSize::Id13x19),
    ] {
        let mut pdf_preset = default_preset(CompileFormat::Pdf);
        pdf_preset.page = page_size;
        pdf_preset.interior = Some(studio::preset_defaults(InteriorPreset::Classic));
        let pdf_input = project
            .compile_input(&pdf_preset)
            .expect("pdf compile_input");
        let pdf_path = args.out.join(format!("book-{label}.pdf"));
        export::compile_to(
            &pdf_input,
            &pdf_preset,
            &pdf_path,
            &StdFs,
            pdf::bundled_fonts(),
            1,
            &mut |_| {},
        )
        .expect("compile pdf interior");
        let pdftext = Command::new("pdftotext")
            .arg(&pdf_path)
            .arg("-")
            .output()
            .expect("run pdftotext");
        assert!(pdftext.status.success(), "pdftotext failed for {label}");
        let extracted = String::from_utf8_lossy(&pdftext.stdout);
        assert!(
            extracted.len() > 500,
            "extracted PDF text unexpectedly short for {label}"
        );
        assert!(
            extracted.contains(injected_tag),
            "compiled PDF missing injected anchor text for {label}"
        );
        scan_for_canaries(&extracted, &format!("PDF ({label})"));
    }

    let epub_path = args.out.join("book.epub");
    let epub_preset = default_preset(CompileFormat::Epub);
    let epub_input = project
        .compile_input(&epub_preset)
        .expect("epub compile_input");
    export::compile_to(
        &epub_input,
        &epub_preset,
        &epub_path,
        &StdFs,
        pdf::bundled_fonts(),
        1,
        &mut |_| {},
    )
    .expect("compile epub");
    let epub_bytes = fs::read(&epub_path).expect("read epub");
    let mut epub_zip = ZipArchive::new(std::io::Cursor::new(&epub_bytes)).expect("open epub zip");
    let mut epub_all_text = String::new();
    for i in 0..epub_zip.len() {
        let mut f = epub_zip.by_index(i).expect("epub entry");
        let name = f.name().to_string();
        if name.ends_with(".xhtml")
            || name.ends_with(".opf")
            || name.ends_with(".ncx")
            || name.ends_with(".html")
        {
            let mut txt = String::new();
            let _ = f.read_to_string(&mut txt);
            scan_for_canaries(&txt, &format!("EPUB ({name})"));
            epub_all_text.push_str(&txt);
        }
    }
    assert!(
        epub_all_text.contains(injected_tag),
        "compiled EPUB missing injected anchor text"
    );
    if let Some(ref epubcheck) = args.epubcheck_script {
        let ec = Command::new("bash")
            .arg(epubcheck)
            .arg(&epub_path)
            .status()
            .expect("run epubcheck.sh");
        assert!(ec.success(), "epubcheck failed on compiled real-book EPUB");
    }

    let summary = json!({
        "status": "PASS",
        "elapsed_ms": t_start.elapsed().as_millis(),
        "seed": args.seed,
        "steps": args.steps,
        "initial_scenes": initial_scenes.len(),
        "final_scenes": model.len(),
        "splits_done": splits_done,
        "merges_done": merges_done,
        "cuttings_done": cuttings_done,
        "reopens_done": reopens_done,
        "backup_skipped_count": skipped.len(),
        "series_pulled": series_pulled,
        "series_seeded_entries": series_seeded,
        "docx_pristine_diffs": pristine_diffs,
        "docx_tracked_changes": tracked_changes,
        "docx_lo_anchored": lo_anchored,
        "docx_lo_fallback": lo_fallback,
        "docx_lo_changes": lo_changes,
        "docx_applied_changes": apply_res.applied_changes,
    });
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
