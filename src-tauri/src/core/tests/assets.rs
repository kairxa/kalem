use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};

use super::*;
use crate::core::assets::{self, Served, image_refs, serve};
use crate::core::fs::fault::FaultFs;
use crate::core::fs::{Entry, StdFs, WatchFn, WatchGuard, canonical};
use crate::core::model::{CodexKind, NodeKind, WriteResult};
use crate::core::watch::CoreEvent;

fn rgb(w: u32, h: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([
            (x * 7 / w.max(1)) as u8 * 30,
            (y * 5 / h.max(1)) as u8 * 40,
            90,
        ])
    }))
}

fn rgba(w: u32, h: u32) -> DynamicImage {
    DynamicImage::ImageRgba8(RgbaImage::from_fn(w, h, |x, _| {
        image::Rgba([200, 80, 40, if x < w / 2 { 255 } else { 90 }])
    }))
}

pub fn encode(img: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => DynamicImage::ImageRgb8(img.to_rgb8())
            .write_to(&mut out, format)
            .unwrap(),
        _ => img.write_to(&mut out, format).unwrap(),
    }
    out.into_inner()
}

pub fn png(w: u32, h: u32) -> Vec<u8> {
    encode(&rgb(w, h), ImageFormat::Png)
}

pub fn jpeg(w: u32, h: u32) -> Vec<u8> {
    encode(&rgb(w, h), ImageFormat::Jpeg)
}

fn hash12(bytes: &[u8]) -> String {
    assets::source_hash(bytes)[..12].to_string()
}

fn project() -> (TempDir, PathBuf, Project) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("p");
    let p = Project::create(&root, "Pictures").unwrap();
    (tmp, root, p)
}

fn asset_files(root: &Path) -> Vec<String> {
    match std::fs::read_dir(root.join("_assets")) {
        Ok(rd) => {
            let mut v: Vec<String> = rd
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        }
        Err(_) => Vec::new(),
    }
}

fn kind(e: crate::core::Error) -> String {
    kind_of(e)
}

#[test]
fn names_and_dedupe() {
    let (_t, root, mut p) = project();
    assert!(!root.join("_assets").exists(), "made on first use only");
    let bytes = png(800, 600);
    let a = p.asset_add("Lantern Festival.PNG", &bytes).unwrap();
    let want = format!("_assets/lantern-festival-{}.png", hash12(&bytes));
    assert_eq!(a.asset.path, want);
    assert!(!a.deduped && !a.converted && !a.large);
    assert_eq!((a.asset.width, a.asset.height), (800, 600));
    assert_eq!(a.asset.format, "png");
    assert_eq!(a.asset.bytes as usize, bytes.len());
    assert_eq!(
        std::fs::read(root.join(&want)).unwrap(),
        bytes,
        "kept as is"
    );
    let mtime = std::fs::metadata(root.join(&want))
        .unwrap()
        .modified()
        .unwrap();
    let again = p.asset_add("Lantern Festival.PNG", &bytes).unwrap();
    assert!(again.deduped);
    assert_eq!(again.asset.path, want);
    let other = p.asset_add("Something else.png", &bytes).unwrap();
    assert!(other.deduped && !other.converted);
    assert_eq!(other.asset.path, want);
    assert_eq!(
        std::fs::metadata(root.join(&want))
            .unwrap()
            .modified()
            .unwrap(),
        mtime
    );
    assert_eq!(asset_files(&root).len(), 1);
    let jpg = jpeg(40, 30);
    let n = p.asset_add("", &jpg).unwrap();
    assert_eq!(n.asset.path, format!("_assets/image-{}.jpg", hash12(&jpg)));
}

#[test]
fn kept_byte_for_byte() {
    let (_t, root, mut p) = project();
    let gif = encode(&rgb(64, 48), ImageFormat::Gif);
    for (name, bytes, ext, (w, h)) in [
        ("a.png", png(800, 600), "png", (800, 600)),
        ("b.jpeg", jpeg(2000, 1000), "jpg", (2000, 1000)),
        ("c.gif", gif, "gif", (64, 48)),
        ("tiny.png", png(10, 10), "png", (10, 10)),
    ] {
        let a = p.asset_add(name, &bytes).unwrap();
        assert!(!a.converted, "{name}");
        assert!(a.asset.path.ends_with(&format!(".{ext}")), "{name}");
        assert_eq!((a.asset.width, a.asset.height), (w, h), "{name}");
        assert_eq!(std::fs::read(root.join(&a.asset.path)).unwrap(), bytes);
    }
}

#[test]
fn converted_never_upscaled() {
    let (_t, root, mut p) = project();
    let webp_alpha = encode(&rgba(300, 200), ImageFormat::WebP);
    let webp_flat = encode(&rgb(300, 200), ImageFormat::WebP);
    let bmp = encode(&rgb(120, 90), ImageFormat::Bmp);
    let tiff = encode(&rgb(50, 40), ImageFormat::Tiff);
    for (name, bytes, ext, (w, h)) in [
        ("big.jpg", jpeg(5000, 3000), "jpg", (3200, 1920)),
        ("alpha.webp", webp_alpha, "png", (300, 200)),
        ("flat.webp", webp_flat, "jpg", (300, 200)),
        ("scan.bmp", bmp, "png", (120, 90)),
        ("scan.tif", tiff, "jpg", (50, 40)),
        (
            "huge.png",
            encode(&rgba(5000, 5000), ImageFormat::Png),
            "png",
            (3200, 3200),
        ),
    ] {
        let a = p.asset_add(name, &bytes).unwrap();
        assert!(a.converted, "{name}");
        let stem = name.split('.').next().unwrap();
        assert_eq!(
            a.asset.path,
            format!("_assets/{stem}-{}.{ext}", hash12(&bytes)),
            "{name}: hash of the source bytes, ext of the format written"
        );
        assert_eq!((a.asset.width, a.asset.height), (w, h), "{name}");
        let disk = std::fs::read(root.join(&a.asset.path)).unwrap();
        let probe = assets::probe(&disk).unwrap();
        assert_eq!((probe.width, probe.height), (w, h), "{name}: the file");
        let format = if ext == "png" {
            ImageFormat::Png
        } else {
            ImageFormat::Jpeg
        };
        assert_eq!(probe.format, format, "{name}");
        assert!(p.asset_add(name, &bytes).unwrap().deduped);
    }
    assert_eq!(assets::scaled_size(10, 10, 3200), (10, 10));
    assert_eq!(assets::scaled_size(5000, 3000, 3200), (3200, 1920));
    assert_eq!(assets::scaled_size(1000, 4001, 3200), (800, 3200));
}

fn contract() -> serde_json::Value {
    serde_json::from_str(include_str!("../../../tests/fixtures/contract/assets.json")).unwrap()
}

fn fixture_image(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../e2e/fixtures/images");
    std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn keep_or_convert_matches_the_contract() {
    let (_t, root, mut p) = project();
    for case in contract()["prepare"].as_array().unwrap() {
        let fixture = case["fixture"].as_str().unwrap();
        let bytes = fixture_image(fixture);
        let a = p.asset_add(fixture, &bytes).unwrap();
        let ext = case["ext"].as_str().unwrap();
        assert!(
            a.asset.path.ends_with(&format!(".{ext}")),
            "{fixture}: {}",
            a.asset.path
        );
        assert_eq!(
            a.converted,
            case["converted"].as_bool().unwrap(),
            "{fixture}"
        );
        let size = (
            case["width"].as_u64().unwrap(),
            case["height"].as_u64().unwrap(),
        );
        assert_eq!(
            (u64::from(a.asset.width), u64::from(a.asset.height)),
            size,
            "{fixture}"
        );
        let disk = std::fs::read(root.join(&a.asset.path)).unwrap();
        if !a.converted {
            assert_eq!(disk, bytes, "{fixture}: kept byte for byte");
        }
    }
}

#[test]
fn refusal_messages_match_the_contract() {
    let c = contract();
    let messages = c["refusals"]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), assets::Refusal::ALL.len());
    for (r, m) in assets::Refusal::ALL.iter().zip(messages) {
        assert_eq!(r.code(), m["code"].as_str().unwrap());
        assert_eq!(r.message(), m["message"].as_str().unwrap(), "{}", r.code());
    }
    let (_t, _root, mut p) = project();
    for case in c["refusals"]["fixtures"].as_array().unwrap() {
        let fixture = case["fixture"].as_str().unwrap();
        let code = case["code"].as_str().unwrap();
        let want = assets::Refusal::ALL
            .iter()
            .find(|r| r.code() == code)
            .unwrap();
        match p.asset_add(fixture, &fixture_image(fixture)).unwrap_err() {
            crate::core::Error::Invalid(m) => assert_eq!(m, want.message(), "{fixture}"),
            e => panic!("{fixture}: {e:?}"),
        }
    }
}

#[test]
fn refused_and_nothing_written() {
    let (tmp, root, mut p) = project();
    let svg = b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    let heic = [&[0, 0, 0, 24][..], b"ftypheic", &[0; 16]].concat();
    for (name, bytes) in [
        ("x.svg", svg.to_vec()),
        ("text.png", b"just some text, not an image".to_vec()),
        ("empty.png", Vec::new()),
        ("doc.pdf", b"%PDF-1.7\n...".to_vec()),
        ("photo.heic", heic),
        ("cut.png", png(64, 64)[..60].to_vec()),
    ] {
        let err = p.asset_add(name, &bytes).unwrap_err();
        assert_eq!(kind(err), "invalid", "{name}");
    }
    assert_eq!(
        kind(assets::decode_base64("not base64 at all!").unwrap_err()),
        "invalid"
    );
    let ok = assets::decode_base64("data:image/png;base64,aGk=").unwrap();
    assert_eq!(ok, b"hi");
    let big = tmp.path().join("huge.png");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(assets::MAX_INPUT + 1)
        .unwrap();
    let fs = Arc::new(FaultFs::default());
    let mut q = open_with(fs.clone(), &root);
    fs.fail_reads.store(1, Ordering::SeqCst);
    assert_eq!(kind(q.asset_import(&big).unwrap_err()), "invalid");
    assert_eq!(fs.fail_reads.load(Ordering::SeqCst), 1, "nothing was read");
    assert_eq!(
        kind(p.asset_import(&tmp.path().join("gone.png")).unwrap_err()),
        "not_found"
    );
    assert!(!root.join("_assets").exists(), "nothing written");
}

#[test]
fn import_reads_the_file_and_writes_atomically() {
    let (tmp, root, mut p) = project();
    let src = tmp.path().join("Harbour at Night.jpg");
    let bytes = jpeg(320, 200);
    std::fs::write(&src, &bytes).unwrap();
    let a = p.asset_import(&src).unwrap();
    assert_eq!(
        a.asset.path,
        format!("_assets/harbour-at-night-{}.jpg", hash12(&bytes))
    );
    assert_eq!(
        std::fs::read(&src).unwrap(),
        bytes,
        "the source is untouched"
    );
    let left: Vec<String> = asset_files(&root)
        .into_iter()
        .filter(|n| n.ends_with(crate::core::fs::TMP_SUFFIX))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let events = p.handle_fs_events(&[
        root.join("_assets"),
        root.join(&a.asset.path),
        crate::core::fs::tmp_path(&root.join(&a.asset.path)),
    ]);
    assert!(events.is_empty(), "{events:?}");
}

#[test]
fn list_is_sorted_with_refs_that_follow_the_docs() {
    let (_t, root, mut p) = project();
    let b = p.asset_add("b.png", &png(20, 10)).unwrap().asset.path;
    let a = p.asset_add("a.jpg", &jpeg(30, 15)).unwrap().asset.path;
    std::fs::write(root.join("_assets/notes.txt"), b"x").unwrap();
    std::fs::write(root.join("_assets/vector.svg"), b"<svg/>").unwrap();
    std::fs::create_dir(root.join("_assets/sub")).unwrap();
    let list = p.assets_list().unwrap();
    let paths: Vec<&str> = list.iter().map(|x| x.path.as_str()).collect();
    assert_eq!(paths, [a.as_str(), b.as_str()]);
    assert_eq!((list[0].width, list[0].height), (30, 15));
    assert!(list.iter().all(|x| x.refs == 0));

    let ms = p.snapshot().unwrap().tree.manuscript.id;
    let folder = p
        .node_create(&ms, NodeKind::Folder, "Part", None, None)
        .unwrap()
        .id;
    let s1 = p
        .node_create(&folder, NodeKind::Doc, "One", None, None)
        .unwrap()
        .id;
    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Two", None, None)
        .unwrap()
        .id;
    let rel_a = assets::relative("manuscript/Part/One.md", &a);
    assert_eq!(rel_a, format!("../../{a}"));
    let write = |p: &mut Project, id: &str, body: &str| {
        let h = p.doc_read(id).unwrap().hash;
        assert!(matches!(
            p.doc_write(id, body, &h).unwrap(),
            WriteResult::Written { .. }
        ));
    };
    write(
        &mut p,
        &s1,
        &format!("Text.\n\n![one]({rel_a})\n\n![again](<{rel_a}> \"t\")\n"),
    );
    write(
        &mut p,
        &s2,
        &format!(
            "![x](../_assets/{})\n\n```\n![code](../{b})\n```\n",
            b.trim_start_matches("_assets/")
        ),
    );
    let refs = |p: &Project| {
        p.assets_list()
            .unwrap()
            .into_iter()
            .map(|x| x.refs)
            .collect::<Vec<_>>()
    };
    assert_eq!(refs(&p), [1, 1]);
    let entry = p
        .codex_create(CodexKind::Character, "Mara", &[], None)
        .unwrap()
        .id;
    write(&mut p, &entry, &format!("![Mara](../../{a})\n"));
    assert_eq!(refs(&p), [2, 1]);
    p.node_trash(&s1).unwrap();
    assert_eq!(refs(&p), [2, 1], "a moved doc keeps its image");
    write(&mut p, &s2, "No image now.\n");
    assert_eq!(refs(&p), [2, 0]);
}

#[test]
fn external_changes_send_the_list() {
    let (_t, root, mut p) = project();
    let mine = p.asset_add("mine.png", &png(16, 16)).unwrap().asset.path;
    let theirs = root.join("_assets/theirs-000000000000.png");
    std::fs::write(&theirs, png(8, 8)).unwrap();
    let events = p.handle_fs_events(std::slice::from_ref(&theirs));
    let lists: Vec<&Vec<_>> = events
        .iter()
        .filter_map(|e| match e {
            CoreEvent::Assets(l) => Some(l),
            _ => None,
        })
        .collect();
    assert_eq!(lists.len(), 1, "{events:?}");
    assert_eq!(lists[0].len(), 2);
    assert!(
        !events.iter().any(|e| matches!(e, CoreEvent::External(_))),
        "no binder news for an image: {events:?}"
    );
    std::fs::remove_file(root.join(&mine)).unwrap();
    let events = p.handle_fs_events(&[root.join(&mine)]);
    match &events[..] {
        [CoreEvent::Assets(l)] => {
            assert_eq!(l.len(), 1);
            assert!(l[0].path.starts_with("_assets/theirs-"));
        }
        other => panic!("{other:?}"),
    }
    let tmp = root.join("_assets/x.png.kalem-tmp");
    std::fs::write(&tmp, b"x").unwrap();
    assert!(p.handle_fs_events(&[tmp]).is_empty());
}

#[derive(Default)]
struct Counting {
    reads: AtomicUsize,
    paths: std::sync::Mutex<Vec<PathBuf>>,
}

impl ProjectFs for Counting {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.paths.lock().unwrap().push(path.to_path_buf());
        StdFs.read(path)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        StdFs.write_synced(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        StdFs.rename_once(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
        StdFs.sync_dir(dir)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        StdFs.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        StdFs.append(path, data)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        StdFs.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<Entry>> {
        StdFs.stat(path)
    }
    fn is_link(&self, path: &Path) -> std::io::Result<bool> {
        StdFs.is_link(path)
    }
    fn remove_link(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_link(path)
    }
    fn watch(&self, root: &Path, on_change: WatchFn) -> std::io::Result<WatchGuard> {
        StdFs.watch(root, on_change)
    }
}

#[test]
fn serve_answers_inside_the_project_only() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("p");
    let outside = tmp.path().join("x.png");
    std::fs::write(&outside, b"secret").unwrap();
    std::fs::write(tmp.path().join("passwd"), b"secret").unwrap();
    put(&root, "_assets/x.png", "png-bytes");
    put(&root, "_assets/photo.JPG", "jpg-bytes");
    put(&root, "manuscript/a/b.jpg", "deep");
    put(&root, "kalem.yaml", "id: x");
    put(&root, "manuscript/a.md", "text");
    put(&root, "x.svg", "<svg/>");
    put(&root, "x.png.md", "md");
    put(&root, ".git/x.png", "git");
    put(&root, ".kalem/x.png", "kalem");
    let fs = Counting::default();
    let ok = |raw: &str| serve(&fs, &root, raw, canonical);
    assert_eq!(
        ok("_assets/x.png"),
        Served::Ok {
            bytes: b"png-bytes".to_vec(),
            mime: "image/png"
        }
    );
    assert_eq!(
        ok("_assets%2Fx.png"),
        Served::Ok {
            bytes: b"png-bytes".to_vec(),
            mime: "image/png"
        },
        "convertFileSrc encodes the slashes"
    );
    assert!(matches!(
        ok("_assets/photo.JPG"),
        Served::Ok {
            mime: "image/jpeg",
            ..
        }
    ));
    assert!(matches!(ok("manuscript%2Fa%2Fb.jpg"), Served::Ok { .. }));
    let reads = fs.reads.load(Ordering::SeqCst);
    for raw in [
        "../x.png",
        "%2e%2e/x.png",
        "%2E%2E%2Fx.png",
        "a/../../x.png",
        "_assets/..%2F..%2Fx.png",
        "_assets/../_assets/x.png",
        "/etc/passwd",
        "%2Fetc%2Fpasswd",
        "%2F..%2Fpasswd",
        "C:/Windows/win.ini",
        "C:%5CWindows%5Cwin.ini",
        "c:x.png",
        "\\\\server\\share\\x.png",
        "%5C%5Cserver%5Cshare%5Cx.png",
        "_assets\\x.png",
        "_assets/x.png%00",
        "_assets/x%00.png",
        ".git/x.png",
        ".kalem/x.png",
        "%2Egit/x.png",
        "_assets/./x.png",
        "_assets//x.png",
        "kalem.yaml",
        "manuscript/a.md",
        "x.svg",
        "x.png.md",
        "_assets/x",
        "%zz.png",
        "%C3%28.png",
        "",
        "file:///etc/x.png",
    ] {
        assert_eq!(ok(raw), Served::Forbidden, "{raw:?}");
    }
    assert_eq!(
        fs.reads.load(Ordering::SeqCst),
        reads,
        "nothing refused was read"
    );
    assert_eq!(ok("_assets/missing.png"), Served::NotFound);
    assert_eq!(ok("nowhere/x.png"), Served::NotFound);
    assert_eq!(
        serve(&fs, &tmp.path().join("gone"), "_assets/x.png", canonical),
        Served::NotFound,
        "no project there"
    );
    let root_c = canonical(&root).unwrap();
    for p in fs.paths.lock().unwrap().iter() {
        assert!(p.starts_with(&root_c), "read outside: {}", p.display());
    }
}

#[cfg(unix)]
#[test]
fn symlinks_out_of_the_project_are_refused() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("p");
    put(&root, "_assets/real.png", "inside");
    std::fs::create_dir_all(tmp.path().join("elsewhere")).unwrap();
    std::fs::write(tmp.path().join("elsewhere/out.png"), b"outside").unwrap();
    symlink(
        tmp.path().join("elsewhere/out.png"),
        root.join("_assets/link.png"),
    )
    .unwrap();
    symlink(tmp.path().join("elsewhere"), root.join("_assets/dir")).unwrap();
    symlink(
        root.join("_assets/real.png"),
        root.join("_assets/inner.png"),
    )
    .unwrap();
    let fs = Counting::default();
    let ok = |raw: &str| serve(&fs, &root, raw, canonical);
    assert_eq!(ok("_assets/link.png"), Served::Forbidden);
    assert_eq!(ok("_assets/dir/out.png"), Served::Forbidden);
    assert_eq!(fs.reads.load(Ordering::SeqCst), 0);
    assert_eq!(
        ok("_assets/inner.png"),
        Served::Ok {
            bytes: b"inside".to_vec(),
            mime: "image/png"
        }
    );
}

#[test]
fn research_pdfs_are_served_and_pdfs_elsewhere_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("p");
    std::fs::write(tmp.path().join("x.pdf"), b"%PDF outside").unwrap();
    put(&root, "research/Ferry timetable 1989.pdf", "%PDF-1.4 ferry");
    put(&root, "research/sub/Scan.PDF", "%PDF-1.4 scan");
    put(&root, "research/Shiomi map.png", "png");
    put(&root, "research/.hidden/x.pdf", "%PDF");
    put(&root, "_assets/x.pdf", "%PDF");
    put(&root, "manuscript/x.pdf", "%PDF");
    put(&root, "x.pdf", "%PDF");
    put(&root, ".git/x.pdf", "%PDF");
    let fs = Counting::default();
    let ok = |raw: &str| serve(&fs, &root, raw, canonical);
    assert_eq!(
        ok("research%2FFerry%20timetable%201989.pdf"),
        Served::Ok {
            bytes: b"%PDF-1.4 ferry".to_vec(),
            mime: "application/pdf"
        }
    );
    assert!(matches!(
        ok("research/sub/Scan.PDF"),
        Served::Ok {
            mime: "application/pdf",
            ..
        }
    ));
    assert!(matches!(
        ok("research%2FShiomi%20map.png"),
        Served::Ok {
            mime: "image/png",
            ..
        }
    ));
    let reads = fs.reads.load(Ordering::SeqCst);
    for raw in [
        "_assets/x.pdf",
        "manuscript%2Fx.pdf",
        "x.pdf",
        "..%2Fx.pdf",
        "research/..%2F..%2Fx.pdf",
        "research%2F..%2Fx.pdf",
        "%2Fetc%2Fx.pdf",
        "C:%5Cx.pdf",
        "research\\x.pdf",
        "research%5Cx.pdf",
        "research/x.pdf%00",
        ".git/x.pdf",
        "research/.hidden/x.pdf",
        "research//x.pdf",
        "research/./x.pdf",
        "research",
        "research.pdf",
    ] {
        assert_eq!(ok(raw), Served::Forbidden, "{raw:?}");
    }
    assert_eq!(
        fs.reads.load(Ordering::SeqCst),
        reads,
        "nothing refused was read"
    );
    assert_eq!(ok("research/missing.pdf"), Served::NotFound);
}

#[cfg(unix)]
#[test]
fn a_research_link_out_of_the_project_is_refused() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("p");
    put(&root, "research/real.pdf", "%PDF inside");
    put(&root, "manuscript/in.pdf", "%PDF in the manuscript");
    std::fs::write(tmp.path().join("out.pdf"), b"%PDF outside").unwrap();
    symlink(tmp.path().join("out.pdf"), root.join("research/link.pdf")).unwrap();
    symlink(tmp.path(), root.join("research/dir")).unwrap();
    symlink(root.join("manuscript/in.pdf"), root.join("research/in.pdf")).unwrap();
    let fs = Counting::default();
    let ok = |raw: &str| serve(&fs, &root, raw, canonical);
    assert_eq!(ok("research/link.pdf"), Served::Forbidden);
    assert_eq!(ok("research/dir/out.pdf"), Served::Forbidden);
    assert_eq!(ok("research/in.pdf"), Served::Forbidden);
    assert_eq!(fs.reads.load(Ordering::SeqCst), 0);
    assert!(matches!(ok("research/real.pdf"), Served::Ok { .. }));
}

fn canonical_folded(p: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in p.components() {
        let name = c.as_os_str().to_string_lossy().to_lowercase();
        if out.as_os_str().is_empty() || !matches!(c, std::path::Component::Normal(_)) {
            out.push(c);
            continue;
        }
        let hit = std::fs::read_dir(&out)
            .ok()?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().to_lowercase() == name)?;
        out.push(hit.file_name());
    }
    canonical(&out)
}

#[test]
fn a_capitalised_research_folder_serves_its_pdfs_on_a_case_insensitive_fs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("p");
    put(&root, "Research/Ferry.pdf", "%PDF-1.4 ferry");
    put(&root, "manuscript/x.pdf", "%PDF");
    let fs = Counting::default();
    let ok = |raw: &str| serve(&fs, &root, raw, canonical_folded);
    assert_eq!(
        ok("research/Ferry.pdf"),
        Served::Ok {
            bytes: b"%PDF-1.4 ferry".to_vec(),
            mime: "application/pdf"
        }
    );
    assert_eq!(ok("research/../manuscript/x.pdf"), Served::Forbidden);
    assert_eq!(ok("research"), Served::Forbidden);
    assert_eq!(ok("research/missing.pdf"), Served::NotFound);
}

#[test]
fn image_references() {
    let cases: &[(&str, &[&str])] = &[
        ("![a](x.png)", &["x.png"]),
        (
            "text ![a](x.png) and ![b](y.jpg \"title\")",
            &["x.png", "y.jpg"],
        ),
        ("![a [nested] alt](x.png)", &["x.png"]),
        ("![a \\] escaped](x.png)", &["x.png"]),
        ("![a](<my file.png>)", &["my file.png"]),
        ("![a](<x.png> 'title')", &["x.png"]),
        ("![a](x(1).png)", &["x(1).png"]),
        ("![a](x\\).png)", &["x).png"]),
        ("  ![a](  x.png  )  ", &["x.png"]),
        ("![a](x.png (paren title))", &["x.png"]),
        ("\\![not](x.png)", &[]),
        ("`![code](x.png)`", &[]),
        ("``a ` ![code](x.png)``", &[]),
        ("```\n![fenced](x.png)\n```\n![after](y.png)", &["y.png"]),
        ("~~~~\n![f](x.png)\n~~~\n~~~~\n![after](y.png)", &["y.png"]),
        ("![ref][x]", &[]),
        ("![a](x.png", &[]),
        ("![](../../_assets/a%20b.png)", &["../../_assets/a%20b.png"]),
        ("[link](x.png)", &[]),
        ("![a](x.png \"unclosed)", &[]),
    ];
    for (body, want) in cases {
        let got = image_refs(body);
        assert_eq!(got, want.to_vec(), "{body:?}");
    }
}
