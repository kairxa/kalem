//! Inits a git repo in the given folder (default `./xbuild-spike-repo`) and writes one commit.
//! M5a: with the `typst` feature (default), `--pdf OUT` compiles a small EN + ID sample to
//! OUT with embedded Typst instead.
//! Usage: xbuild-spike [DIR] | xbuild-spike --pdf OUT

use std::path::{Path, PathBuf};

use git2::{Oid, Repository, Signature};

#[cfg(feature = "typst")]
mod pdf;

fn main() -> Result<(), git2::Error> {
    #[cfg(feature = "typst")]
    {
        let args: Vec<_> = std::env::args_os().collect();
        if args.get(1).is_some_and(|a| a == "--pdf") {
            let out = args
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("spike.pdf"));
            let (bytes, pages) =
                pdf::compile_pdf(pdf::SAMPLE, true).map_err(|e| git2::Error::from_str(&e))?;
            std::fs::write(&out, &bytes).map_err(|e| git2::Error::from_str(&e.to_string()))?;
            println!(
                "typst: {pages} page(s), {} bytes → {}",
                bytes.len(),
                out.display()
            );
            return Ok(());
        }
    }
    let dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("xbuild-spike-repo"));
    std::fs::create_dir_all(&dir).map_err(|e| git2::Error::from_str(&e.to_string()))?;
    let oid = init_and_commit(&dir, &[("hello.md", "# Hello from kalem\n".as_bytes())])?;
    println!(
        "libgit2 {:?}: committed {oid} in {}",
        git2::Version::get().libgit2_version(),
        dir.display()
    );
    Ok(())
}

/// Creates a repo with Kalem's git config and commits `files` on `main`.
pub fn init_and_commit(dir: &Path, files: &[(&str, &[u8])]) -> Result<Oid, git2::Error> {
    let mut opts = git2::RepositoryInitOptions::new();
    opts.initial_head("main");
    let repo = Repository::init_opts(dir, &opts)?;
    let mut cfg = repo.config()?;
    cfg.set_bool("core.autocrlf", false)?;
    cfg.set_bool("core.quotePath", false)?;
    cfg.set_bool("core.precomposeUnicode", true)?;

    let mut index = repo.index()?;
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).map_err(|e| git2::Error::from_str(&e.to_string()))?;
        index.add_path(Path::new(name))?;
    }
    index.write()?;
    let tree = repo.find_tree(index.write_tree()?)?;
    let sig = Signature::now("kalem", "kalem@localhost")?;
    repo.commit(Some("HEAD"), &sig, &sig, "xbuild spike", &tree, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_one_commit() {
        let dir = tempfile::tempdir().unwrap();
        let oid = init_and_commit(dir.path(), &[("a.md", b"x\n")]).unwrap();
        let repo = Repository::open(dir.path()).unwrap();
        assert_eq!(repo.head().unwrap().target(), Some(oid));
    }

    /// Kalem's `.gitattributes`: the very file `project_create` writes (format.rs
    /// `GITATTRIBUTES` includes it too), so the two can never drift apart.
    const ATTRS: &[u8] = include_bytes!("../../../crates/kalem-core/src/project/gitattributes.txt");

    /// A PNG-like file with CRLF pairs, no NUL byte and mostly printable bytes, so
    /// libgit2's binary sniffing calls it text: only the `binary` attribute can save it.
    fn png() -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n IHDR\r\n\r\n".to_vec();
        png.extend_from_slice(&[b'x'; 512]);
        png.extend_from_slice(b" tail\r\n");
        png
    }

    fn round_trip(attrs: &[u8]) -> Vec<u8> {
        let src = tempfile::tempdir().unwrap();
        init_and_commit(
            src.path(),
            &[(".gitattributes", attrs), ("pic.png", &png())],
        )
        .unwrap();
        let dst = tempfile::tempdir().unwrap();
        Repository::clone(src.path().to_str().unwrap(), dst.path().join("c")).unwrap();
        std::fs::read(dst.path().join("c/pic.png")).unwrap()
    }

    /// M1a #8: with Kalem's `.gitattributes`, a PNG holding CRLF byte pairs
    /// survives commit + checkout byte-identical.
    #[test]
    fn png_with_crlf_bytes_round_trips() {
        assert_eq!(round_trip(ATTRS), png());
    }

    /// Guard: the single-line form (`*.pdf *.png … binary`) marks only `*.pdf`, so the
    /// PNG gets CRLF → LF. This is why the file uses one pattern per line.
    #[test]
    fn single_line_patterns_do_not_protect_png() {
        let wrong = b"* text=auto eol=lf\n*.pdf *.png binary\n";
        assert_ne!(round_trip(wrong), png());
    }
}
