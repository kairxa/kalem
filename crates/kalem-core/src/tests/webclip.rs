use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Url;

use super::research::tiny;
use super::*;
use crate::model::{ClipFailure, ResearchKind, WebClipResult};
use crate::research::clip::extract;
use crate::research::net::{Fetch, HttpFetch, Limits, redirect_allowed, user_agent};
use crate::watch::CoreEvent;

const T0: &str = "2026-10-20T19:04:00+07:00";

enum Reply {
    Ok(Option<&'static str>, Vec<u8>),
    Status(u16),
    Redirect(String),
    Stall(Duration),
    Stream(usize),
}

type Router = Arc<dyn Fn(&str) -> Reply + Send + Sync>;

#[derive(Debug, Clone)]
struct Hit {
    path: String,
    headers: Vec<(String, String)>,
}

struct Server {
    port: u16,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl Server {
    fn start(router: Router) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(Mutex::new(Vec::new()));
        let h = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let (router, h) = (router.clone(), h.clone());
                std::thread::spawn(move || handle(stream, &router, &h));
            }
        });
        Server { port, hits }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn hits(&self, path: &str) -> usize {
        self.hits
            .lock()
            .unwrap()
            .iter()
            .filter(|h| h.path == path)
            .count()
    }

    fn headers(&self, path: &str) -> Vec<(String, String)> {
        let hits = self.hits.lock().unwrap();
        hits.iter()
            .find(|h| h.path == path)
            .map(|h| h.headers.clone())
            .unwrap_or_default()
    }
}

fn handle(mut stream: TcpStream, router: &Router, hits: &Mutex<Vec<Hit>>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    hits.lock().unwrap().push(Hit {
        path: path.clone(),
        headers,
    });
    let head = |status: &str, extra: &str| {
        format!("HTTP/1.1 {status}\r\nConnection: close\r\n{extra}\r\n").into_bytes()
    };
    let _ = match router(&path) {
        Reply::Ok(ctype, body) => {
            let ct = ctype
                .map(|c| format!("Content-Type: {c}\r\n"))
                .unwrap_or_default();
            let mut out = head("200 OK", &format!("{ct}Content-Length: {}\r\n", body.len()));
            out.extend(body);
            stream.write_all(&out)
        }
        Reply::Status(code) => {
            stream.write_all(&head(&format!("{code} Nope"), "Content-Length: 0\r\n"))
        }
        Reply::Redirect(to) => stream.write_all(&head(
            "302 Found",
            &format!("Location: {to}\r\nSet-Cookie: session=abc\r\nContent-Length: 0\r\n"),
        )),
        Reply::Stall(d) => {
            std::thread::sleep(d);
            Ok(())
        }
        Reply::Stream(total) => {
            let mut res = stream.write_all(&head("200 OK", "Content-Type: text/html\r\n"));
            let chunk = vec![b'a'; 64 * 1024];
            let mut sent = 0;
            while res.is_ok() && sent < total {
                res = stream.write_all(&chunk);
                sent += chunk.len();
            }
            res
        }
    };
    let _ = stream.flush();
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_dir("webclip").join(name)).unwrap()
}

fn routes() -> Router {
    Arc::new(|path: &str| {
        let html = Some("text/html; charset=utf-8");
        match path {
            "/article.html" => Reply::Ok(html, fixture("article.html")),
            "/pic.png" => Reply::Ok(Some("image/png"), fixture("pic.png")),
            "/pic.webp" => Reply::Ok(Some("image/webp"), fixture("pic.webp")),
            "/cp1252.html" => Reply::Ok(Some("text/html"), fixture("cp1252.html")),
            "/header-charset.html" => Reply::Ok(
                Some("text/html; charset=iso-8859-1"),
                fixture("header-charset.html"),
            ),
            "/bom-utf16.html" => Reply::Ok(Some("text/html"), fixture("bom-utf16.html")),
            "/invalid-utf8.html" => Reply::Ok(html, fixture("invalid-utf8.html")),
            "/no-article.html" => Reply::Ok(html, fixture("no-article.html")),
            "/dir/relative.html" => Reply::Ok(html, fixture("relative.html")),
            "/untyped.html" => Reply::Ok(None, fixture("article.html")),
            "/tofile" => Reply::Redirect("file:///etc/passwd".into()),
            "/stall" => Reply::Stall(Duration::from_secs(4)),
            "/big" => Reply::Stream(11 * 1024 * 1024),
            "/archive.zip" => Reply::Ok(Some("application/zip"), b"PK\x03\x04".to_vec()),
            "/missing" => Reply::Status(404),
            "/files/Ferry%20timetable.pdf" => {
                Reply::Ok(Some("application/pdf"), b"%PDF-1.4\n% timetable\n".to_vec())
            }
            "/fake.pdf" => Reply::Ok(Some("application/pdf"), b"<html>no</html>".to_vec()),
            "/photo" => Reply::Ok(Some("image/png"), fixture("pic.png")),
            "/notes.txt" => Reply::Ok(
                Some("text/plain; charset=utf-8"),
                b"Tide at 05:12.\r\n\r\nLanterns at dusk.".to_vec(),
            ),
            "/pictures.html" => Reply::Ok(html, pictures_page().into_bytes()),
            "/hostile.html" => Reply::Ok(html, hostile_page().into_bytes()),
            "/nested.html" => Reply::Ok(html, nested_page().into_bytes()),
            "/oneline.html" => Reply::Ok(html, one_line_page().into_bytes()),
            "/p/0.webp" => Reply::Ok(Some("image/webp"), fixture("pic.webp")),
            "/p/big.png" => Reply::Ok(Some("image/png"), vec![0u8; 12 * 1024 * 1024]),
            p if p.starts_with("/r/") => {
                let n: u32 = p[3..].parse().unwrap();
                Reply::Redirect(match n {
                    0 => "/article.html".into(),
                    n => format!("/r/{}", n - 1),
                })
            }
            p if p.starts_with("/p/") && p.ends_with(".png") && p != "/p/missing.png" => {
                let n: u8 = p[3..p.len() - 4].parse().unwrap();
                Reply::Ok(Some("image/png"), tiny(image::ImageFormat::Png, n))
            }
            _ => Reply::Status(404),
        }
    })
}

const PROSE: &str = "<p>The lanterns drift past the old ferry landing while the boats wait with \
    their engines off. Children count them from the bridge, and the harbour bell rings once for \
    every hundred that pass beneath it on the way out to the open sea.</p>";

fn pictures_page() -> String {
    let mut imgs = vec![
        "/p/0.webp".to_string(),
        "/p/big.png".into(),
        "/p/missing.png".into(),
    ];
    imgs.extend((1..=18).map(|i| format!("/p/{i}.png")));
    let pics: String = imgs
        .iter()
        .enumerate()
        .map(|(i, src)| format!("<p><img src=\"{src}\" alt=\"Picture {i}\"></p>\n"))
        .collect();
    format!(
        "<!doctype html><html><head><title>Twenty-one pictures</title></head><body><article>\
         <h1>Twenty-one pictures</h1>{PROSE}{PROSE}{pics}{PROSE}</article></body></html>"
    )
}

fn hostile_page() -> String {
    format!(
        "<!doctype html><html><head><title>Hostile</title><style>p {{ color: red }}</style>\
         <script>alert('head')</script></head><body><article><h1>Hostile</h1>{PROSE}\
         <p onclick=\"steal()\" onmouseover=\"steal()\">Click <a href=\"javascript:steal()\">\
         this harmless link</a> and <a href=\"JavaScript:void(0)\">that one</a>.</p>\
         <script>document.write('injected')</script><style>.x {{ display: none }}</style>\
         <iframe src=\"https://example.org/frame\"><p>frame text</p></iframe>\
         <img src=\"x.png\" onerror=\"steal()\" alt=\"broken\">{PROSE}{PROSE}</article></body></html>"
    )
}

fn nested_page() -> String {
    let n = 100_000;
    format!(
        "<!doctype html><html><head><title>Deep</title></head><body>{}{PROSE}{}</body></html>",
        "<div>".repeat(n),
        "</div>".repeat(n)
    )
}

fn one_line_page() -> String {
    let line = "The lanterns drift past the landing. ".repeat(5 * 1024 * 1024 / 37);
    format!(
        "<!doctype html><html><head><title>One line</title></head><body><article><h1>One \
         line</h1><p>{line}</p></article></body></html>"
    )
}

#[test]
fn the_default_limits_are_the_contracts() {
    const MB: u64 = 1024 * 1024;
    let l = Limits::default();
    assert_eq!(l.connect, Duration::from_secs(10));
    assert_eq!(l.total, Duration::from_secs(30));
    assert_eq!(l.html, 10 * MB);
    assert_eq!(l.file, 50 * MB);
    assert_eq!(l.picture, 10 * MB);
    assert_eq!(l.picture_total, Duration::from_secs(10));
    assert_eq!(l.pictures, 20);
    assert_eq!(l.redirects, 5);
}

fn limits() -> Limits {
    Limits {
        connect: Duration::from_secs(2),
        total: Duration::from_millis(1500),
        picture_total: Duration::from_millis(1500),
        ..Limits::default()
    }
}

fn fetcher() -> (Arc<HttpFetch>, Arc<dyn Fetch>) {
    let f = Arc::new(HttpFetch::new(limits(), false).unwrap());
    (f.clone(), f)
}

fn project() -> (TempDir, PathBuf, Project) {
    let (tmp, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.set_clock(ManualClock::new(T0).clock());
    (tmp, root, p)
}

fn clip(p: &mut Project, url: &str, images: bool) -> WebClipResult {
    let (_, f) = fetcher();
    p.web_clip(&f, url, images, &Arc::new(AtomicBool::new(false)))
        .unwrap()
}

fn failure(r: &WebClipResult) -> (ClipFailure, Option<String>) {
    match r {
        WebClipResult::Failed { reason, detail } => (*reason, detail.clone()),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn saved(root: &Path, r: &WebClipResult) -> (crate::model::ResearchItem, String, u32, u32) {
    match r {
        WebClipResult::Saved {
            item,
            images,
            images_skipped,
            ..
        } => {
            let text = String::from_utf8_lossy(&std::fs::read(root.join(&item.path)).unwrap())
                .into_owned();
            (item.clone(), text, *images, *images_skipped)
        }
        other => panic!("expected a saved clip, got {other:?}"),
    }
}

fn body_of(text: &str) -> &str {
    let rest = text.strip_prefix("---\n").unwrap();
    &rest[rest.find("\n---\n").unwrap() + 5..]
}

#[test]
fn the_redirect_table() {
    let u = |s: &str| Url::parse(s).unwrap();
    let public = u("https://example.org/a");
    let cases: &[(&Url, &str, bool)] = &[
        (&public, "http://example.org/b", true),
        (&public, "https://example.com/c", true),
        (&u("http://example.org/"), "https://example.org/", true),
        (&public, "file:///etc/passwd", false),
        (&public, "data:text/html,hi", false),
        (&public, "ftp://example.org/x", false),
        (&public, "javascript:alert(1)", false),
        (&public, "http://localhost/admin", false),
        (&public, "http://LOCALHOST./admin", false),
        (&public, "http://app.localhost/", false),
        (&public, "http://127.0.0.1/", false),
        (&public, "http://127.8.9.10:8080/", false),
        (&public, "http://10.0.0.5/", false),
        (&public, "http://172.16.0.1/", false),
        (&public, "http://172.31.255.255/", false),
        (&public, "http://172.32.0.1/", true),
        (&public, "http://192.168.1.1/", false),
        (&public, "http://169.254.169.254/latest/meta-data", false),
        (&public, "http://0.0.0.0/", false),
        (&public, "http://[::1]/", false),
        (&public, "http://[fc00::1]/", false),
        (&public, "http://[fd12:3456::1]/", false),
        (&public, "http://[fe80::1]/", false),
        (&public, "http://[::ffff:127.0.0.1]/", false),
        (&public, "http://100.64.0.1/", false),
        (&public, "http://100.127.255.1/", false),
        (&public, "http://100.128.0.1/", true),
        (&public, "http://0x7f.1/", false),
        (
            &u("http://127.0.0.1:8080/"),
            "http://127.0.0.1:9090/x",
            true,
        ),
        (&u("http://localhost/"), "http://192.168.1.1/", true),
        (&u("http://192.168.1.1/"), "http://10.0.0.1/", true),
        (&u("http://127.0.0.1/"), "file:///etc/passwd", false),
        (&public, "http://0.0.0.1/", false),
        (&public, "http://[::127.0.0.1]/", false),
        (&public, "http://[64:ff9b::127.0.0.1]/", false),
        (&public, "http://[64:ff9b:1::a00:1]/", false),
        (&public, "http://198.18.0.1/", false),
        (&public, "http://[fec0::1]/", false),
        (
            &u("http://[64:ff9b::127.0.0.1]/"),
            "http://127.0.0.1/",
            false,
        ),
    ];
    assert!(cases.len() >= 15);
    for (from, to, want) in cases {
        let Ok(to_url) = Url::parse(to) else {
            panic!("{to} doesn't parse")
        };
        assert_eq!(redirect_allowed(from, &to_url), *want, "{from} → {to}");
    }
}

#[test]
fn a_page_is_fetched_with_our_user_agent_no_cookies_and_no_compression() {
    let s = Server::start(routes());
    let (_t, _root, mut p) = project();
    let r = clip(&mut p, &s.url("/r/1"), false);
    assert!(matches!(r, WebClipResult::Saved { .. }), "{r:?}");
    let h = s.headers("/article.html");
    let get = |k: &str| h.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    assert_eq!(get("user-agent"), Some(user_agent()));
    assert_eq!(
        get("user-agent").unwrap(),
        format!("kalem/{} (web clip)", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(get("cookie"), None, "the redirect's cookie isn't sent back");
    assert!(get("accept-encoding").is_none_or(|v| !v.contains("gzip") && !v.contains("br")));
}

#[test]
fn redirects_are_followed_up_to_five() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    let r = clip(&mut p, &s.url("/r/2"), false);
    let (item, text, ..) = saved(&root, &r);
    assert_eq!(
        item.source.as_deref(),
        Some(s.url("/article.html").as_str())
    );
    assert!(text.contains(&format!("source: {}\n", s.url("/article.html"))));
    assert!(
        matches!(
            clip(&mut p, &s.url("/r/4"), false),
            WebClipResult::Saved { .. }
        ),
        "five redirects are fine"
    );
    assert_eq!(
        failure(&clip(&mut p, &s.url("/r/5"), false)).0,
        ClipFailure::Redirect,
        "a 6th"
    );
    assert_eq!(
        failure(&clip(&mut p, &s.url("/tofile"), false)).0,
        ClipFailure::Redirect
    );
}

#[test]
fn every_failure_is_an_answer() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    let before = project_files(&root);
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    assert_eq!(
        failure(&clip(&mut p, &format!("http://127.0.0.1:{port}/"), false)).0,
        ClipFailure::Offline
    );
    let t = Instant::now();
    assert_eq!(
        failure(&clip(&mut p, &s.url("/stall"), false)).0,
        ClipFailure::Timeout
    );
    assert!(t.elapsed() < Duration::from_secs(4));
    let (counting, f) = fetcher();
    let r = p
        .web_clip(&f, &s.url("/big"), false, &Arc::new(AtomicBool::new(false)))
        .unwrap();
    assert_eq!(failure(&r).0, ClipFailure::TooLarge);
    let read = counting.bytes_read.load(Ordering::SeqCst);
    println!("web clip: the 11 MB page stopped after {read} bytes");
    assert!(read <= 10 * 1024 * 1024 + 128 * 1024, "{read}");
    assert_eq!(
        failure(&clip(&mut p, &s.url("/archive.zip"), false)),
        (ClipFailure::Unsupported, Some("application/zip".into()))
    );
    assert_eq!(
        failure(&clip(&mut p, &s.url("/missing"), false)),
        (ClipFailure::Http, Some("404".into()))
    );
    assert_eq!(
        failure(&clip(&mut p, &s.url("/fake.pdf"), false)).0,
        ClipFailure::Unsupported
    );
    let plain = Server::start(routes());
    assert_eq!(
        failure(&clip(
            &mut p,
            &format!("https://127.0.0.1:{}/", plain.port),
            false
        ))
        .0,
        ClipFailure::Tls
    );
    for bad in [
        "ftp://example.org/x",
        "not a url",
        "http://user:pw@host/",
        "  ",
    ] {
        assert_eq!(
            failure(&clip(&mut p, bad, false)).0,
            ClipFailure::BadUrl,
            "{bad}"
        );
    }
    assert_eq!(project_files(&root), before, "a failure writes nothing");
}

#[test]
fn the_article_is_saved_as_a_note() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    let r = clip(&mut p, &s.url("/article.html"), true);
    let (item, text, images, skipped) = saved(&root, &r);
    assert_eq!(item.path, "research/Lanterns on the Shiomi River.md");
    assert_eq!(item.kind, ResearchKind::Note);
    assert_eq!(item.fetched.as_deref(), Some(T0));
    assert_eq!((images, skipped), (2, 0));
    let id = item.id.clone().unwrap();
    let port = s.port.to_string();
    let snap = text.replace(&id, "[id]").replace(&port, "[port]");
    insta::assert_snapshot!("webclip_article", snap);
    assert!(text.starts_with(&format!(
        "---\nid: {id}\ntitle: Lanterns on the Shiomi River\nsource: {}\nfetched: {T0}\n",
        s.url("/article.html")
    )));
    assert!(
        text.contains("byline: Harbour Desk\nsite: Lantern Quarterly\n---\n"),
        "{text}"
    );
    for gone in [
        "Advertisement",
        "Subscribe",
        "First!",
        "Copyright",
        "tracker",
        "font-family",
    ] {
        assert!(!text.contains(gone), "{gone} in {text}");
    }
    assert!(
        text.contains(&format!("({}/guides/launch-steps.html)", s.url(""))),
        "absolute links"
    );
    assert!(text.contains("*waxed cotton thread*") || text.contains("_waxed cotton thread_"));
    assert!(text.ends_with(".\n") && !text.ends_with("\n\n") && !text.contains('\r'));
    assert_eq!(s.hits("/pic.png"), 1);
    assert_eq!(s.hits("/pic.webp"), 1);
    let assets: Vec<String> = files(&root)
        .into_keys()
        .filter(|k| k.starts_with("_assets/"))
        .collect();
    assert_eq!(assets.len(), 2, "{assets:?}");
    for a in &assets {
        let name = a.strip_prefix("_assets/").unwrap();
        assert!(text.contains(&format!("](../_assets/{name})")), "{name}");
        assert_eq!(
            crate::assets::resolve(&item.path, &format!("../_assets/{name}")).as_deref(),
            Some(a.as_str())
        );
    }
    let ours: Vec<PathBuf> = std::iter::once(root.join(&item.path))
        .chain(assets.iter().map(|a| root.join(a)))
        .chain([root.join("research"), root.join("_assets")])
        .collect();
    assert!(
        !p.handle_fs_events(&ours)
            .iter()
            .any(|e| matches!(e, CoreEvent::Research(_) | CoreEvent::Assets(_)))
    );
    let (item2, ..) = saved(&root, &clip(&mut p, &s.url("/article.html"), false));
    assert_eq!(item2.path, "research/Lanterns on the Shiomi River-2.md");
}

#[test]
fn charsets_decode_and_a_page_without_an_article_is_refused() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    for (path, want) in [
        ("/cp1252.html", &["café", "it’s", "day’s"][..]),
        ("/header-charset.html", &["résumé"][..]),
        ("/bom-utf16.html", &["潮見", "提灯"][..]),
        (
            "/invalid-utf8.html",
            &["\u{FFFD}", "the rest of the text"][..],
        ),
        ("/untyped.html", &["Lanterns on the Shiomi River"][..]),
    ] {
        let (_, text, ..) = saved(&root, &clip(&mut p, &s.url(path), false));
        for w in want {
            assert!(text.contains(w), "{path}: {w} not in {text}");
        }
    }
    assert_eq!(
        failure(&clip(&mut p, &s.url("/no-article.html"), false)).0,
        ClipFailure::NoArticle
    );
}

#[test]
fn relative_links_and_pictures_become_absolute() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    let (_, text, ..) = saved(&root, &clip(&mut p, &s.url("/dir/relative.html"), false));
    for want in [
        s.url("/dir/next.html"),
        s.url("/index.html"),
        s.url("/about.html"),
        s.url("/dir/img/pier.png"),
        s.url("/pic.png"),
    ] {
        assert!(text.contains(&format!("({want}")), "{want} not in {text}");
    }
}

#[test]
fn pictures_go_through_the_assets_pipeline_within_the_caps() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    let r = clip(&mut p, &s.url("/pictures.html"), true);
    let (_, text, images, skipped) = saved(&root, &r);
    assert_eq!((images, skipped), (18, 3), "{text}");
    assert_eq!(s.hits("/p/0.webp"), 1);
    assert_eq!(s.hits("/p/missing.png"), 1);
    assert_eq!(s.hits("/p/17.png"), 1);
    assert_eq!(s.hits("/p/18.png"), 0, "past the cap");
    for kept in [
        s.url("/p/big.png"),
        s.url("/p/missing.png"),
        s.url("/p/18.png"),
    ] {
        assert!(
            text.contains(&format!("]({kept})")),
            "{kept} kept as written"
        );
    }
    let assets: Vec<String> = files(&root)
        .into_keys()
        .filter(|k| k.starts_with("_assets/"))
        .collect();
    assert_eq!(assets.len(), 18);
    assert!(
        assets
            .iter()
            .any(|a| a.starts_with("_assets/0-") && a.ends_with(".jpg")),
        "the WebP was converted: {assets:?}"
    );
    let (_t2, root2, mut p2) = project();
    let before = s.hits("/p/1.png");
    let (_, _, images, skipped) = saved(&root2, &clip(&mut p2, &s.url("/pictures.html"), false));
    assert_eq!((images, skipped), (0, 0));
    assert_eq!(s.hits("/p/1.png"), before);
    assert!(!root2.join("_assets").exists());
}

#[test]
fn pdf_png_and_text_urls() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    let (item, ..) = saved(
        &root,
        &clip(&mut p, &s.url("/files/Ferry%20timetable.pdf"), true),
    );
    assert_eq!(item.path, "research/Ferry timetable.pdf");
    assert_eq!(item.kind, ResearchKind::Pdf);
    assert_eq!(
        std::fs::read(root.join(&item.path)).unwrap(),
        b"%PDF-1.4\n% timetable\n"
    );
    let (item, ..) = saved(&root, &clip(&mut p, &s.url("/photo"), true));
    assert_eq!(item.path, "research/photo.png");
    assert_eq!(item.kind, ResearchKind::Image);
    assert_eq!(
        std::fs::read(root.join(&item.path)).unwrap(),
        fixture("pic.png")
    );
    let (again, ..) = saved(&root, &clip(&mut p, &s.url("/photo"), true));
    assert_eq!(again.path, "research/photo.png");
    let (item, text, ..) = saved(&root, &clip(&mut p, &s.url("/notes.txt"), true));
    assert_eq!(item.kind, ResearchKind::Note);
    assert_eq!(item.title, "notes");
    assert_eq!(body_of(&text), "Tide at 05:12.\n\nLanterns at dusk.\n");
    assert!(text.contains(&format!("source: {}\n", s.url("/notes.txt"))));
}

#[test]
fn a_cancelled_clip_answers_at_once_and_saves_nothing() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    let before = project_files(&root);
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        c.store(true, Ordering::SeqCst);
    });
    let (_, f) = fetcher();
    let t = Instant::now();
    let r = p.web_clip(&f, &s.url("/stall"), true, &cancel).unwrap();
    assert_eq!(failure(&r).0, ClipFailure::Cancelled);
    assert!(
        t.elapsed() < Duration::from_millis(1000),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(project_files(&root), before);
    let set = Arc::new(AtomicBool::new(true));
    let r = p.web_clip(&f, &s.url("/article.html"), true, &set).unwrap();
    assert_eq!(failure(&r).0, ClipFailure::Cancelled);
    assert_eq!(project_files(&root), before);
}

#[test]
fn the_offline_fallback_saves_pasted_text() {
    let (_t, root, mut p) = project();
    let r = p
        .web_clip_text("https://example.org/a", "", "Line one\r\n\r\nLine two")
        .unwrap();
    let (item, text, ..) = saved(&root, &r);
    assert_eq!(item.title, "example.org");
    assert_eq!(item.path, "research/example.org.md");
    let id = item.id.unwrap();
    assert_eq!(
        text,
        format!(
            "---\nid: {id}\ntitle: example.org\nsource: https://example.org/a\nfetched: {T0}\n---\nLine one\n\nLine two\n"
        )
    );
    let (item, text, ..) = saved(&root, &p.web_clip_text("", "Notes", "x").unwrap());
    assert_eq!(item.title, "Notes");
    assert!(!text.contains("source:"), "{text}");
    assert!(text.contains(&format!("fetched: {T0}\n")));
    let (item, ..) = saved(&root, &p.web_clip_text("", "  ", "y").unwrap());
    assert_eq!(item.title, "Web clip");
    assert_eq!(
        kind_of(p.web_clip_text("", "T", " \n ").unwrap_err()),
        "invalid"
    );
    assert_eq!(
        failure(&p.web_clip_text("ftp://x", "T", "text").unwrap()).0,
        ClipFailure::BadUrl
    );
    let (_, f) = fetcher();
    assert_eq!(
        failure(
            &p.web_clip(&f, "ftp://x", true, &Arc::new(AtomicBool::new(false)))
                .unwrap()
        )
        .0,
        ClipFailure::BadUrl
    );
}

#[test]
fn hostile_pages_never_panic_or_leak_script() {
    let s = Server::start(routes());
    let (_t, root, mut p) = project();
    let (_, text, ..) = saved(&root, &clip(&mut p, &s.url("/hostile.html"), false));
    let lower = text.to_lowercase();
    for bad in [
        "<script",
        "<style",
        "<iframe",
        "onclick",
        "onerror",
        "onmouseover",
        "javascript:",
        "alert(",
        "steal(",
        "injected",
        "frame text",
        "display: none",
    ] {
        assert!(!lower.contains(bad), "{bad} in {text}");
    }
    assert!(
        text.contains("this harmless link"),
        "a javascript: link keeps its text"
    );
    for path in ["/nested.html", "/oneline.html"] {
        let t = Instant::now();
        let r = clip(&mut p, &s.url(path), false);
        println!(
            "web clip: {path} answered {:?} in {:?}",
            r_kind(&r),
            t.elapsed()
        );
        assert!(t.elapsed() < Duration::from_secs(20), "{path}");
    }
}

fn r_kind(r: &WebClipResult) -> String {
    match r {
        WebClipResult::Saved { item, .. } => format!("saved {}", item.path),
        WebClipResult::Failed { reason, .. } => format!("failed {reason:?}"),
    }
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn a_1_mb_article_parses_within_500_ms() {
    let mut html = String::from(
        "<!doctype html><html><head><title>Long</title></head><body><nav><a href=\"/\">Home</a>\
         </nav><article><h1>Long</h1>",
    );
    let mut i = 0;
    while html.len() < 1024 * 1024 {
        html.push_str(&format!(
            "<h2>Part {i}</h2><p>The lanterns drift past the landing, number {i}, while the \
             boats wait with their engines off and the children count from the bridge.</p>\
             <p>Every family writes a line on its lantern: a wish, a name, a word of thanks, \
             and the river carries all of them out past the breakwater by midnight.</p>"
        ));
        i += 1;
    }
    html.push_str("</article></body></html>");
    let url = Url::parse("https://example.org/long").unwrap();
    let t = Instant::now();
    let a = extract(html.clone(), &url).unwrap();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "web clip: parsing a {} byte article took {ms:.0} ms ({} bytes of Markdown)",
        html.len(),
        a.markdown.len()
    );
    assert!(a.markdown.contains("## Part 3"));
    assert!(ms <= 500.0, "{ms:.0} ms");
}

#[test]
fn a_fetch_stops_between_reads_when_cancelled() {
    let s = Server::start(routes());
    let (counting, _) = fetcher();
    let cancel = AtomicBool::new(true);
    let r = counting.get(
        &Url::parse(&s.url("/big")).unwrap(),
        crate::research::net::Want::Page,
        &cancel,
    );
    assert_eq!(r.unwrap_err().reason, ClipFailure::Cancelled);
}

#[test]
fn redirect_to_hostname_resolving_local_is_rejected() {
    for proxy in [false, true] {
        let secret = Server::start(Arc::new(|_| {
            Reply::Ok(Some("text/plain"), b"secret".to_vec())
        }));
        let hop = Server::start(Arc::new({
            let to = format!("http://rebind.internal:{}/secret", secret.port);
            move |_| Reply::Redirect(to.clone())
        }));
        let pub_ip: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        let local_ip: std::net::IpAddr = "127.0.0.2".parse().unwrap();
        let fetch = HttpFetch::with_test_resolver(
            limits(),
            proxy,
            Arc::new(move |host| {
                let ip = if host == "rebind.internal" {
                    local_ip
                } else {
                    pub_ip
                };
                Ok(vec![std::net::SocketAddr::new(ip, 0)])
            }),
            Arc::new(move |ip| ip == local_ip),
        )
        .unwrap();
        let url = Url::parse(&format!("http://public.example:{}/start", hop.port)).unwrap();
        let err = fetch
            .get(
                &url,
                crate::research::net::Want::Page,
                &AtomicBool::new(false),
            )
            .unwrap_err();
        assert_eq!(err.reason, ClipFailure::Redirect, "proxy={proxy}");
        assert_eq!(secret.hits("/secret"), 0, "proxy={proxy}");
    }
}

#[test]
fn proxy_mode_rejects_initial_hostname_resolving_local() {
    let secret = Server::start(Arc::new(|_| {
        Reply::Ok(Some("text/plain"), b"secret".to_vec())
    }));
    let local_ip: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    let fetch = HttpFetch::with_test_resolver(
        limits(),
        true,
        Arc::new(move |_| Ok(vec![std::net::SocketAddr::new(local_ip, 0)])),
        Arc::new(move |ip| ip == local_ip),
    )
    .unwrap();
    let url = Url::parse(&format!(
        "http://local-alias.example:{}/secret",
        secret.port
    ))
    .unwrap();
    let err = fetch
        .get(
            &url,
            crate::research::net::Want::Page,
            &AtomicBool::new(false),
        )
        .unwrap_err();
    assert_eq!(err.reason, ClipFailure::Redirect);
    assert_eq!(secret.hits("/secret"), 0);
}

#[test]
fn local_start_redirecting_through_public_cannot_return_to_local() {
    let u = |s: &str| Url::parse(s).unwrap();
    let local = u("http://127.0.0.1:3000/out");
    let public = u("http://example.org/bounce");
    let lan = u("http://192.168.1.1/secret");
    assert!(crate::research::net::redirect_chain_allowed(
        std::slice::from_ref(&local),
        &u("http://localhost:8080/next")
    ));
    assert!(crate::research::net::redirect_chain_allowed(
        std::slice::from_ref(&local),
        &public
    ));
    assert!(!crate::research::net::redirect_chain_allowed(
        &[local, public],
        &lan
    ));
}

#[test]
fn public_page_skips_literal_local_ip_picture() {
    let secret = Server::start(Arc::new(|_| {
        Reply::Ok(Some("image/png"), fixture("pic.png"))
    }));
    let body = format!(
        "<!doctype html><html><head><title>Pic</title></head><body><article>\
         <h1>Pic</h1>{PROSE}<p><img src=\"http://127.0.0.1:{}/secret.png\" alt=\"s\"></p>\
         {PROSE}</article></body></html>",
        secret.port
    );
    let page = Server::start(Arc::new(move |_| {
        Reply::Ok(Some("text/html; charset=utf-8"), body.clone().into_bytes())
    }));
    let pub_ip: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    let local_ip: std::net::IpAddr = "127.0.0.2".parse().unwrap();
    let fetch: Arc<dyn Fetch> = Arc::new(
        HttpFetch::with_test_resolver(
            limits(),
            false,
            Arc::new(move |_| Ok(vec![std::net::SocketAddr::new(pub_ip, 0)])),
            Arc::new(move |ip| ip == local_ip),
        )
        .unwrap(),
    );
    let (_t, root, mut p) = project();
    let r = p
        .web_clip(
            &fetch,
            &format!("http://public.example:{}/article.html", page.port),
            true,
            &Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
    let (_item, _text, saved_imgs, skipped) = saved(&root, &r);
    assert_eq!(saved_imgs, 0);
    assert_eq!(skipped, 1);
    assert_eq!(secret.hits("/secret.png"), 0);
}
