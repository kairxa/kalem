#![cfg(feature = "ai")]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use kalem_lib::core::ai::memfile;
use kalem_lib::core::ai::model::{AiProviderId, AiTokens, SceneMemory};
use kalem_lib::core::fs::{ProjectFs, StdFs};
use serde_json::{Value, json};

const EXE: &str = env!("CARGO_BIN_EXE_kalem-mcp");

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn memory(id: &str, hash: String, summary: &str) -> SceneMemory {
    SceneMemory {
        v: 1,
        id: id.into(),
        hash,
        provider: AiProviderId::Ollama,
        model: "llama3.2".into(),
        built: "2026-10-25T10:00:00+07:00".into(),
        summary: summary.into(),
        who: Vec::new(),
        place: Vec::new(),
        when: Some("malam".into()),
        changes: vec!["Mara stops waiting for Kai.".into()],
        entries: vec!["m4ta8ke1".into()],
        tokens: AiTokens {
            input: 812,
            output: 96,
            cached: 0,
        },
        shape: None,
    }
}

fn project() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Bintang Jatuh");
    copy(&fixtures().join("en-id"), &root);
    copy(&fixtures().join("ai/mcp/project"), &root);
    let stasiun = std::fs::read(root.join("manuscript/kedatangan/stasiun.md")).unwrap();
    let body = String::from_utf8(
        kalem_lib::core::project::frontmatter::split_doc(&stasiun)
            .body
            .to_vec(),
    )
    .unwrap();
    let dir = memfile::scenes_dir(&root);
    std::fs::create_dir_all(&dir).unwrap();
    let fresh = memory(
        "k7f3q2xd",
        memfile::hash("Stasiun Gambir", &body),
        "Mara waits at Gambir for the last train; Kai never comes.",
    );
    let stale = memory(
        "r8w1n0te",
        "0".repeat(64),
        "On the rooftop Kai says goodbye.",
    );
    std::fs::write(
        memfile::file_path(&root, "k7f3q2xd"),
        memfile::to_bytes(&fresh),
    )
    .unwrap();
    std::fs::write(
        memfile::file_path(&root, "r8w1n0te"),
        memfile::to_bytes(&stale),
    )
    .unwrap();
    (tmp, root)
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
    lines: Vec<String>,
}

impl Client {
    fn start(root: &Path) -> Client {
        let mut child = Command::new(EXE)
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut c = Client {
            child,
            stdin,
            stdout,
            next: 1,
            lines: Vec::new(),
        };
        let init = c.call(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "kalem-test", "version": "1"}
            }),
        );
        assert_eq!(init["serverInfo"]["name"], "kalem");
        assert_eq!(init["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
        assert!(init["capabilities"]["tools"].is_object());
        c.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        c
    }

    fn send(&mut self, v: Value) {
        writeln!(self.stdin, "{v}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "the server closed"
            );
            self.lines.push(line.clone());
            let v: Value = serde_json::from_str(line.trim()).expect("stdout carries JSON-RPC only");
            assert_eq!(v["jsonrpc"], "2.0");
            if v["id"] == json!(id) {
                assert!(v.get("error").is_none(), "{v}");
                return v["result"].clone();
            }
        }
    }

    fn tool(&mut self, name: &str, args: Value) -> (bool, Value) {
        let r = self.call("tools/call", json!({"name": name, "arguments": args}));
        let content = r["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], "text");
        let text = content[0]["text"].as_str().unwrap();
        let err = r["isError"].as_bool().unwrap_or(false);
        if err {
            (true, Value::String(text.into()))
        } else {
            (false, serde_json::from_str(text).unwrap())
        }
    }

    fn close(mut self) -> String {
        drop(self.stdin);
        let status = self.child.wait().unwrap();
        assert!(status.success(), "{status:?}");
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut self.stdout, &mut rest).unwrap();
        assert!(rest.trim().is_empty(), "stray stdout: {rest}");
        let mut err = String::new();
        std::io::Read::read_to_string(self.child.stderr.as_mut().unwrap(), &mut err).unwrap();
        err
    }
}

const TOOLS: [&str; 8] = [
    "list_scenes",
    "read_scene",
    "search",
    "list_codex",
    "read_codex",
    "read_memory",
    "outline",
    "stats",
];

fn expect(case: &str, got: &Value) {
    let path = fixtures().join(format!("ai/mcp/expected/{case}.json"));
    let pretty = serde_json::to_string_pretty(got).unwrap() + "\n";
    if std::env::var("UPDATE_MCP_FIXTURES").is_ok() {
        std::fs::write(&path, &pretty).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("no {case}.json"));
    assert_eq!(pretty, want, "{case}");
}

#[test]
fn tools_answer_and_nothing_changes() {
    let (_tmp, root) = project();
    let before = files(&root);
    let mut c = Client::start(&root);

    let list = c.call("tools/list", json!({}));
    let tools = list["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, TOOLS);
    for t in tools {
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{}", t["name"]);
        assert_eq!(t["inputSchema"]["type"], "object");
    }

    let cases: Vec<(&str, &str, Value)> = vec![
        ("list_scenes", "list_scenes", json!({})),
        ("read_scene", "read_scene", json!({"id": "k7f3q2xd"})),
        ("search", "search", json!({"query": "Mara"})),
        (
            "search_lore_memory",
            "search",
            json!({"query": "lentera goodbye", "kinds": ["lore", "memory"], "limit": 3}),
        ),
        ("search_cjk", "search", json!({"query": "駅", "limit": 1})),
        ("list_codex", "list_codex", json!({})),
        ("list_codex_lore", "list_codex", json!({"kind": "lore"})),
        ("read_codex", "read_codex", json!({"id": "m4ta8ke1"})),
        ("read_memory_all", "read_memory", json!({})),
        (
            "read_memory_fresh",
            "read_memory",
            json!({"scene_id": "k7f3q2xd"}),
        ),
        (
            "read_memory_stale",
            "read_memory",
            json!({"scene_id": "r8w1n0te"}),
        ),
        ("outline", "outline", json!({})),
        ("stats", "stats", json!({})),
    ];
    for (case, tool, args) in cases {
        let (err, v) = c.tool(tool, args);
        assert!(!err, "{case}: {v}");
        expect(case, &v);
    }
    for (tool, args) in [
        ("read_scene", json!({"id": "nope0000"})),
        ("read_codex", json!({"id": "k7f3q2xd"})),
        ("read_memory", json!({"scene_id": "e5k1m3wz"})),
    ] {
        let (err, v) = c.tool(tool, args);
        assert!(err, "{tool}");
        assert!(v.as_str().unwrap().contains("not found"), "{v}");
    }
    let (err, _) = c.tool("search", json!({"query": "x", "kinds": ["poems"]}));
    assert!(err);
    let (err, _) = c.tool("read_scene", json!({}));
    assert!(err);

    let stderr = c.close();
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert_eq!(files(&root), before);
    assert!(
        root.join("manuscript/kedatangan/stasiun.md.kalem-tmp")
            .exists()
    );
}

#[test]
fn bad_arguments_exit_2() {
    let empty = tempfile::tempdir().unwrap();
    for args in [
        vec![],
        vec![empty.path().to_string_lossy().into_owned()],
        vec!["a".into(), "b".into()],
    ] {
        let out = Command::new(EXE)
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }
    assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);
}

#[test]
fn concurrent_writer() {
    let (_tmp, root) = project();
    let path = root.join("manuscript/kedatangan/rooftop.md");
    let head = "---\nid: r8w1n0te\ntitle: The Rooftop\nlabel: scene\nstatus: todo\n---\n";
    let a = format!("{}\n", "Version A of the rooftop. ".repeat(200));
    let b = format!("{}\n", "Version B, a different text. ".repeat(180));
    StdFs
        .write_atomic(&path, format!("{head}{a}").as_bytes())
        .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (s2, p2, a2, b2) = (stop.clone(), path.clone(), a.clone(), b.clone());
    let writer = std::thread::spawn(move || {
        for i in 0..200 {
            let body = if i % 2 == 0 { &b2 } else { &a2 };
            StdFs
                .write_atomic(&p2, format!("{head}{body}").as_bytes())
                .unwrap();
            if s2.load(Ordering::SeqCst) {
                break;
            }
        }
    });
    let mut c = Client::start(&root);
    for _ in 0..200 {
        let (err, v) = c.tool("read_scene", json!({"id": "r8w1n0te"}));
        assert!(!err, "{v}");
        let body = v["body"].as_str().unwrap();
        assert!(body == a || body == b, "a mixed body");
    }
    stop.store(true, Ordering::SeqCst);
    writer.join().unwrap();
    c.close();
}

#[test]
fn no_network_in_reach() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = manifest.join("src");
    let ai_src = manifest.parent().unwrap().join("crates/kalem-ai/src");
    let allowed = ["view", "retrieve", "tokens", "book", "memfile", "model"];
    let mut scanned = Vec::new();
    let used = regex::Regex::new(r"(?:crate|kalem_ai|core)::ai::(\w+)").unwrap();
    let mut mcp_files = 0usize;
    for e in std::fs::read_dir(ai_src.join("mcp")).unwrap().flatten() {
        mcp_files += 1;
        let text = std::fs::read_to_string(e.path()).unwrap();
        for c in used.captures_iter(&text) {
            assert!(
                allowed.contains(&&c[1]),
                "crates/kalem-ai/src/mcp uses ai::{}",
                &c[1]
            );
        }
        scanned.push((e.path(), text));
    }
    assert!(
        mcp_files > 0,
        "expected mcp files under crates/kalem-ai/src/mcp"
    );
    for m in allowed {
        let p = ai_src.join(format!("ai/{m}.rs"));
        scanned.push((p.clone(), std::fs::read_to_string(&p).unwrap()));
    }
    scanned.push((
        src.join("bin/kalem-mcp.rs"),
        std::fs::read_to_string(src.join("bin/kalem-mcp.rs")).unwrap(),
    ));
    for (p, text) in scanned {
        for word in ["reqwest", "TcpStream", "UdpSocket", "engine"] {
            assert!(!text.contains(word), "{} holds {word}", p.display());
        }
    }
}
