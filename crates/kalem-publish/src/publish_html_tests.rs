use super::*;
use kalem_core::project::Project;
use std::path::PathBuf;

#[test]
fn hoists_footnote_out_of_link_and_preserves_pre_leading_newline() {
    let blocks = vec![
        Block::Heading {
            level: 2,
            c: vec![Inline::Text {
                v: "日本語の見出し".to_string(),
            }],
        },
        Block::Heading {
            level: 2,
            c: vec![Inline::Text { v: "A".repeat(90) }],
        },
        Block::Para {
            c: vec![Inline::Link {
                url: "https://example.org/story?a=1&b=2".to_string(),
                title: "ignored title".to_string(),
                auto: false,
                c: vec![
                    Inline::Text {
                        v: "Read\u{00A0}here".to_string(),
                    },
                    Inline::Note {
                        id: "s1-1".to_string(),
                        n: 1,
                    },
                ],
            }],
        },
        Block::CodeBlock {
            v: "\nleading newline\r\nline 2".to_string(),
        },
        Block::Image {
            src: "https://evil.example/tracker.png".to_string(),
            alt: "external".to_string(),
            title: String::new(),
            asset: None,
        },
    ];
    let notes = vec![Note {
        id: "s1-1".to_string(),
        n: 1,
        blocks: vec![
            Block::Para {
                c: vec![Inline::Text {
                    v: "Note p1".to_string(),
                }],
            },
            Block::Para {
                c: vec![Inline::Text {
                    v: "Note p2".to_string(),
                }],
            },
        ],
    }];

    let html = render_blocks_to_canonical_html(&blocks, &notes).unwrap();
    assert!(html.contains("<h2 id=\"k-h-1\">日本語の見出し</h2>"));
    assert!(html.contains(&format!("<h2 id=\"k-h-{}\">", "a".repeat(60))));
    assert!(html.contains(
        "<a href=\"https://example.org/story?a=1&amp;b=2\" rel=\"nofollow ugc noopener\">Read&nbsp;here</a><sup><a id=\"k-fn-ref1\" href=\"#fn-1\">1</a></sup>"
    ));
    assert!(html.contains("<pre><code>\nleading newline\nline 2</code></pre>"));
    assert!(!html.contains("tracker.png"));
    assert!(!html.contains("ignored title"));
}

#[test]
fn non_e2ee_compile_only_input_invariant() {
    let dir = tempfile::tempdir().unwrap();
    let root: PathBuf = dir.path().join("book");
    let mut project = Project::create(&root, "Invariant Book").unwrap();
    let ms_id = project.binder_tree().unwrap().manuscript.id.clone();

    let kept = project
        .node_create(&ms_id, NodeKind::Doc, "Chapter 1", None, None)
        .unwrap();
    let kept_hash = project.doc_read(&kept.id).unwrap().hash;
    project
        .doc_write(
            &kept.id,
            "Hello {++world++}{--removed--}{>>secret margin note<<}\n\n| A | B |\n|---|---|\n| 1 | 2 |",
            &kept_hash,
        )
        .unwrap();

    let excluded = project
        .node_create(&ms_id, NodeKind::Doc, "Scratch", None, None)
        .unwrap();
    let excluded_hash = project.doc_read(&excluded.id).unwrap().hash;
    project
        .doc_write(&excluded.id, "DO NOT PUBLISH SCRATCH", &excluded_hash)
        .unwrap();
    project
        .doc_set_meta(
            &excluded.id,
            &kalem_core::model::MetaPatch {
                compile: Some(Some(false)),
                ..Default::default()
            },
        )
        .unwrap();

    let comic = project
        .node_create(&ms_id, NodeKind::Doc, "Comic Ch", None, None)
        .unwrap();
    project
        .doc_set_meta(
            &comic.id,
            &kalem_core::model::MetaPatch {
                doc_type: Some(Some("comic".into())),
                ..Default::default()
            },
        )
        .unwrap();
    let comic_hash = project.doc_read(&comic.id).unwrap().hash;
    project
        .doc_write(&comic.id, "DO NOT PUBLISH COMIC", &comic_hash)
        .unwrap();

    let trashed = project
        .node_create(&ms_id, NodeKind::Doc, "Trashed", None, None)
        .unwrap();
    let trashed_hash = project.doc_read(&trashed.id).unwrap().hash;
    project
        .doc_write(&trashed.id, "DO NOT PUBLISH TRASHED", &trashed_hash)
        .unwrap();
    project.node_trash(&trashed.id).unwrap();

    project
        .codex_create(
            kalem_core::model::CodexKind::Character,
            "Secret Hero",
            &[],
            None,
        )
        .unwrap();

    let plan = PublishPlan::build(&mut project).unwrap();
    assert_eq!(plan.chapters.len(), 1);
    assert_eq!(plan.chapters[0].node_id, kept.id);
    assert_eq!(plan.comic_node_ids, vec![comic.id]);

    let body = project.doc_read(&kept.id).unwrap().body;
    let published_ids: HashSet<String> = plan.chapters.iter().map(|c| c.node_id.clone()).collect();
    let mut cache = AssetCompileCache::default();
    let mut assets = BTreeMap::new();
    let compiled = compile_chapter(
        &plan.chapters[0],
        &[(kept.id.as_str(), None, body.as_str())],
        "en",
        &published_ids,
        &plan,
        &kalem_core::fs::StdFs,
        &root,
        5_000_000,
        &mut cache,
        &mut assets,
    )
    .unwrap();
    assert!(compiled.html.contains("Hello world"));
    assert!(!compiled.html.contains("removed"));
    assert!(!compiled.html.contains("secret margin note"));
    assert!(!compiled.html.contains("DO NOT PUBLISH"));
    assert!(!compiled.html.contains("Secret Hero"));
    assert!(!compiled.html.contains("<table>"));
}

#[test]
fn publish_chapter_preserves_furigana_ruby_and_passes_html_check() {
    let dir = tempfile::tempdir().unwrap();
    let root: PathBuf = dir.path().join("ruby-book");
    let mut project = Project::create(&root, "Ruby Book").unwrap();
    let ms_id = project.binder_tree().unwrap().manuscript.id.clone();
    let ch_id = project
        .node_create(&ms_id, NodeKind::Folder, "Ruby Chapter", None, None)
        .unwrap()
        .id;
    let scene = project
        .node_create(&ch_id, NodeKind::Doc, "Scene", None, None)
        .unwrap();
    let scene_hash = project.doc_read(&scene.id).unwrap().hash;
    project
        .doc_write(
            &scene.id,
            "She read {漢字|かんじ} and {Lentera|ランタン}.",
            &scene_hash,
        )
        .unwrap();
    let plan = PublishPlan::build(&mut project).unwrap();
    let ch = plan.chapters.iter().find(|c| c.node_id == ch_id).unwrap();
    let body = project.doc_read(&scene.id).unwrap().body;
    let published_ids: HashSet<String> = plan.chapters.iter().map(|c| c.node_id.clone()).collect();
    let mut cache = AssetCompileCache::default();
    let mut assets = BTreeMap::new();
    let compiled = compile_chapter(
        ch,
        &[(scene.id.as_str(), None, body.as_str())],
        "en",
        &published_ids,
        &plan,
        &kalem_core::fs::StdFs,
        &root,
        5_000_000,
        &mut cache,
        &mut assets,
    )
    .unwrap();
    assert!(
        compiled
            .html
            .contains("<ruby lang=\"ja\">漢字<rp>(</rp><rt>かんじ</rt><rp>)</rp></ruby>")
    );
    assert!(
        compiled
            .html
            .contains("<ruby>Lentera<rp>(</rp><rt lang=\"ja\">ランタン</rt><rp>)</rp></ruby>")
    );
    assert!(compiled.plain_text.contains("漢字"));
    assert!(!compiled.plain_text.contains("かんじ"));
}

struct Lcg(u64);

impl Lcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 32) as u32
    }
    fn range(&mut self, max: usize) -> usize {
        (self.next_u32() as usize) % max
    }
}

fn gen_text(rng: &mut Lcg) -> String {
    const PARTS: &[&str] = &[
        "Hello world",
        "A & B < C > D \"quoted\"",
        "Non\u{00A0}breaking space",
        "日本語テスト",
        "Bahasa Indonesia — senja",
        "line1\r\nline2",
        "\u{FEFF}leading bom",
        "plain prose",
        "<!-- comment? -->",
        "| col1 | col2 |",
    ];
    PARTS[rng.range(PARTS.len())].to_string()
}

fn gen_inlines(rng: &mut Lcg, depth: usize, note_ids: &mut Vec<String>) -> Vec<Inline> {
    let count = 1 + rng.range(4);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let choice = if depth >= 3 { 0 } else { rng.range(9) };
        match choice {
            0 => out.push(Inline::Text { v: gen_text(rng) }),
            1 => out.push(Inline::Emph {
                c: gen_inlines(rng, depth + 1, note_ids),
            }),
            2 => out.push(Inline::Strong {
                c: gen_inlines(rng, depth + 1, note_ids),
            }),
            3 => out.push(Inline::Strike {
                c: gen_inlines(rng, depth + 1, note_ids),
            }),
            4 => out.push(Inline::Code { v: gen_text(rng) }),
            5 => out.push(Inline::Br),
            6 => {
                let urls = [
                    "https://example.org/read?x=1&y=2",
                    "mailto:author@example.com",
                    "javascript:alert(1)",
                    "http://insecure.example/",
                    "#fn-1",
                    "#bad-id",
                ];
                out.push(Inline::Link {
                    url: urls[rng.range(urls.len())].to_string(),
                    title: "ignored".to_string(),
                    auto: false,
                    c: gen_inlines(rng, depth + 1, note_ids),
                });
            }
            7 => {
                let idx = note_ids.len() + 1;
                let id = format!("fuzz-{idx}");
                note_ids.push(id.clone());
                out.push(Inline::Note { id, n: idx as u32 });
            }
            _ => out.push(Inline::Ins {
                c: vec![Inline::Text { v: gen_text(rng) }],
            }),
        }
    }
    out
}

fn gen_blocks(rng: &mut Lcg, depth: usize, note_ids: &mut Vec<String>) -> Vec<Block> {
    let count = 1 + rng.range(5);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let choice = if depth >= 3 { 0 } else { rng.range(7) };
        match choice {
            0 => out.push(Block::Para {
                c: gen_inlines(rng, 0, note_ids),
            }),
            1 => out.push(Block::Heading {
                level: (1 + rng.range(6)) as u8,
                c: vec![Inline::Text { v: gen_text(rng) }],
            }),
            2 => out.push(Block::Quote {
                c: gen_blocks(rng, depth + 1, note_ids),
            }),
            3 => {
                let items = (0..(1 + rng.range(3)))
                    .map(|_| gen_blocks(rng, depth + 1, note_ids))
                    .collect();
                out.push(Block::List {
                    ordered: rng.range(2) == 0,
                    start: 1 + rng.range(5) as u32,
                    items,
                });
            }
            4 => out.push(Block::CodeBlock {
                v: format!("\n{}\r\n{}", gen_text(rng), gen_text(rng)),
            }),
            5 => out.push(Block::SceneBreak),
            _ => out.push(Block::Image {
                src: "https://external.example/img.png".to_string(),
                alt: gen_text(rng),
                title: gen_text(rng),
                asset: None,
            }),
        }
    }
    out
}

fn build_conformance_corpus() -> Vec<(String, String)> {
    let mut docs = Vec::new();
    let fixture_blocks = vec![
        Block::Heading {
            level: 1,
            c: vec![Inline::Text {
                v: "Chapter One: \"Echoes\" & Shadows <2026>".to_string(),
            }],
        },
        Block::Heading {
            level: 2,
            c: vec![Inline::Text {
                v: "日本語の見出し".to_string(),
            }],
        },
        Block::Heading {
            level: 2,
            c: vec![Inline::Text { v: "a".repeat(80) }],
        },
        Block::Para {
            c: vec![
                Inline::Emph {
                    c: vec![Inline::Strong {
                        c: vec![Inline::Text {
                            v: "Hello\u{00A0}world".to_string(),
                        }],
                    }],
                },
                Inline::Link {
                    url: "https://trakteer.id/author?ref=a&b=c".to_string(),
                    title: "Title dropped".to_string(),
                    auto: false,
                    c: vec![
                        Inline::Text {
                            v: "Support".to_string(),
                        },
                        Inline::Note {
                            id: "n1".to_string(),
                            n: 1,
                        },
                    ],
                },
            ],
        },
        Block::CodeBlock {
            v: "\nfn main() {\r\n    println!(\"hi < & >\");\r\n}".to_string(),
        },
        Block::SceneBreak,
    ];
    let fixture_notes = vec![Note {
        id: "n1".to_string(),
        n: 1,
        blocks: vec![
            Block::Para {
                c: vec![Inline::Text {
                    v: "Multi-block note p1".to_string(),
                }],
            },
            Block::Quote {
                c: vec![Block::Para {
                    c: vec![Inline::Text {
                        v: "Quoted note tail".to_string(),
                    }],
                }],
            },
        ],
    }];
    docs.push((
        "fixture_comprehensive".to_string(),
        render_blocks_to_canonical_html(&fixture_blocks, &fixture_notes).unwrap(),
    ));

    let mut rng = Lcg(0x5055_424c_4953_4831);
    for i in 0..500usize {
        let mut note_ids = Vec::new();
        let blocks = gen_blocks(&mut rng, 0, &mut note_ids);
        let notes: Vec<Note> = note_ids
            .into_iter()
            .enumerate()
            .map(|(idx, id)| Note {
                id,
                n: (idx + 1) as u32,
                blocks: vec![Block::Para {
                    c: vec![Inline::Text {
                        v: gen_text(&mut rng),
                    }],
                }],
            })
            .collect();
        let html = render_blocks_to_canonical_html(&blocks, &notes)
            .unwrap_or_else(|e| panic!("fuzz doc {i} failed: {e}"));
        docs.push((format!("fuzz_{i:03}"), html));
    }
    docs
}

#[test]
fn fuzz_500_random_ir_docs_pass_rust_canonical_check() {
    let corpus = build_conformance_corpus();
    assert_eq!(corpus.len(), 501);
}

#[test]
#[ignore = "conformance-corpus"]
fn emit_parse5_conformance_corpus() {
    let out_path =
        std::env::var("KALEM_PUBLISH_CORPUS_OUT").expect("KALEM_PUBLISH_CORPUS_OUT must be set");
    let corpus = build_conformance_corpus();
    let mut lines = String::new();
    for (name, html) in corpus {
        let row = serde_json::json!({ "name": name, "html": html });
        lines.push_str(&row.to_string());
        lines.push('\n');
    }
    std::fs::write(&out_path, lines).unwrap();
}
