use std::path::{Path, PathBuf};

fn workspace_src_dirs() -> Vec<(String, PathBuf)> {
    let root = kalem_core::workspace_root();
    let mut dirs = vec![("src-tauri/src/".to_owned(), root.join("src-tauri/src"))];
    for entry in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("kalem-") {
            continue;
        }
        let src_dir = p.join("src");
        if src_dir.is_dir() {
            dirs.push((format!("crates/{name}/src/"), src_dir));
        }
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        dirs.iter()
            .any(|(prefix, _)| prefix == "crates/kalem-core/src/"),
        "expected crates/kalem-core/src/ in boundary scan"
    );
    dirs
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

pub fn names_ai(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("");
    let re = regex::Regex::new(
        r"\bmod (ai|mcp)\b|\b(core|commands|crate|super)::(ai|mcp)\b|\bkalem_ai::|\bai::|\bmcp::",
    )
    .unwrap();
    re.is_match(code)
}

pub fn violations(name: &str, text: &str, allowed: bool) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut in_ai_list = false;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.starts_with("ai: [") {
            in_ai_list = true;
        }
        if in_ai_list {
            if t.starts_with(']') {
                in_ai_list = false;
            }
            continue;
        }
        if !names_ai(l) {
            continue;
        }
        let gated = i > 0 && lines[i - 1].trim() == "#[cfg(feature = \"ai\")]";
        if !allowed || !gated {
            out.push(format!("{name}:{}: {t}", i + 1));
        }
    }
    out
}

#[test]
fn only_gated_lines_name_ai() {
    let mut bad = Vec::new();
    let mut scanned = 0usize;
    for (prefix, dir) in workspace_src_dirs() {
        let mut files = Vec::new();
        rs_files(&dir, &mut files);
        for f in files {
            scanned += 1;
            let rel_in_dir = f
                .strip_prefix(&dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let rel = format!("{prefix}{rel_in_dir}");
            if prefix == "src-tauri/src/"
                && ["core/ai/", "commands/ai/", "mcp/", "bin/"]
                    .iter()
                    .any(|d| rel_in_dir.starts_with(d))
            {
                continue;
            }
            if prefix == "crates/kalem-ai/src/" {
                continue;
            }
            let allowed = prefix == "src-tauri/src/"
                && matches!(
                    rel_in_dir.as_str(),
                    "core/mod.rs" | "lib.rs" | "commands/mod.rs"
                );
            let text = std::fs::read_to_string(&f).unwrap();
            bad.extend(violations(&rel, &text, allowed));
        }
    }
    assert!(scanned > 100, "boundary scan saw too few files ({scanned})");
    assert!(
        bad.is_empty(),
        "AI named outside the AI modules:\n{}",
        bad.join("\n")
    );
}

#[test]
fn scan_catches_ungated_use() {
    assert!(!violations("x.rs", "use crate::ai::memory;\n", false).is_empty());
    assert!(!violations("lib.rs", "pub mod mcp;\n", true).is_empty());
    assert!(violations("lib.rs", "#[cfg(feature = \"ai\")]\npub mod mcp;\n", true).is_empty());
    assert!(
        !violations(
            "git.rs",
            "#[cfg(feature = \"ai\")]\nuse super::ai::x;\n",
            false
        )
        .is_empty()
    );
    assert!(violations("git.rs", "const X: &str = \".kalem/ai/\";\n", false).is_empty());
    assert!(violations("x.rs", "let mail = 1; // core::ai is elsewhere\n", false).is_empty());
}

#[test]
fn mcp_bin_needs_the_feature() {
    let toml =
        std::fs::read_to_string(kalem_core::workspace_root().join("src-tauri/Cargo.toml")).unwrap();
    let bin = toml.split("[[bin]]").nth(1).unwrap();
    assert!(bin.contains("name = \"kalem-mcp\""));
    assert!(bin.contains("required-features = [\"ai\"]"));
}

pub fn complete_callers(text: &str) -> Vec<String> {
    let re = regex::Regex::new(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap();
    let mut current = String::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let code = line.split("//").next().unwrap_or("");
        if let Some(c) = re.captures(code) {
            current = c[1].to_string();
        }
        if code.contains(".complete(") {
            out.push(current.clone());
        }
    }
    out
}

#[test]
fn only_the_door_sends() {
    let allowed = [
        ("crates/kalem-ai/src/ai/service.rs", "test"),
        ("crates/kalem-ai/src/ai/memory.rs", "build"),
        ("crates/kalem-ai/src/ai/tasks.rs", "run_task_at"),
    ];
    let mut bad = Vec::new();
    let mut found = Vec::new();
    for (prefix, dir) in workspace_src_dirs() {
        let mut files = Vec::new();
        rs_files(&dir, &mut files);
        for f in files {
            let rel_in_dir = f
                .strip_prefix(&dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let rel = format!("{prefix}{rel_in_dir}");
            if rel.starts_with("crates/kalem-ai/src/ai/tests/") {
                continue;
            }
            let text = std::fs::read_to_string(&f).unwrap();
            for caller in complete_callers(&text) {
                if allowed.contains(&(rel.as_str(), caller.as_str())) {
                    found.push((rel.clone(), caller));
                } else {
                    bad.push(format!("{rel}: .complete( in fn {caller}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert_eq!(found.len(), 3, "{found:?}");
    let handler = "pub async fn ai_place(app: AppHandle) {\n    engine.complete(&req, &c);\n}\n";
    assert_eq!(complete_callers(handler), ["ai_place"]);
}

#[test]
fn placer_and_parser_use_plain_modules_only() {
    let re = regex::Regex::new(r"\b(?:super|crate::ai|kalem_ai::ai)::([a-z_]+)").unwrap();
    for name in ["place.rs", "reply.rs"] {
        let text = std::fs::read_to_string(
            kalem_core::workspace_root()
                .join("crates/kalem-ai/src/ai")
                .join(name),
        )
        .unwrap();
        for line in text.lines() {
            let code = line.split("//").next().unwrap_or("");
            for c in re.captures_iter(code) {
                assert_eq!(&c[1], "model", "{name}: {}", line.trim());
            }
        }
        assert!(!text.contains(".complete("), "{name}");
    }
}

#[test]
fn the_plain_placer_names_no_ai() {
    let text = std::fs::read_to_string(
        kalem_core::workspace_root().join("crates/kalem-core/src/project/apply.rs"),
    )
    .unwrap();
    let re = regex::Regex::new(r"(?i)\bai\b").unwrap();
    let hits: Vec<&str> = text.lines().filter(|l| re.is_match(l)).collect();
    assert!(hits.is_empty(), "{hits:?}");
    assert!(re.is_match("let origin = \"ai\";"));
}
