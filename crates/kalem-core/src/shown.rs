const TOP: [&str; 6] = [
    "manuscript",
    "codex",
    "research",
    "trash",
    "_assets",
    ".kalem",
];
const OWN: [&str; 5] = [
    "kalem.yaml",
    "_folder.yaml",
    "collections.yaml",
    ".gitignore",
    ".gitattributes",
];

#[must_use]
pub fn path(path: &str) -> String {
    let segments: Vec<&str> = path.split('/').collect();
    let last = segments.len().saturating_sub(1);
    let shown: Vec<String> = segments
        .iter()
        .enumerate()
        .map(|(i, segment)| {
            if (i == 0 && TOP.contains(segment)) || (i == last && OWN.contains(segment)) {
                return (*segment).to_owned();
            }
            if i == last
                && let Some((stem, ext)) = segment.rsplit_once('.')
                && !stem.is_empty()
                && (1..=8).contains(&ext.len())
                && ext.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                return format!("….{ext}");
            }
            "…".to_owned()
        })
        .collect();
    format!("{}#{:08x}", shown.join("/"), tag(path))
}

fn tag(path: &str) -> u32 {
    use std::hash::BuildHasher;
    static KEY: std::sync::OnceLock<std::collections::hash_map::RandomState> =
        std::sync::OnceLock::new();
    let hash = KEY
        .get_or_init(std::collections::hash_map::RandomState::new)
        .hash_one(path);
    (hash ^ (hash >> 32)) as u32
}

#[must_use]
pub fn error(e: &crate::Error) -> String {
    use crate::Error;
    match e {
        Error::NoProject => "no project".into(),
        Error::NotAProject(_) => "not a project".into(),
        Error::NotFound(_) => "not found".into(),
        Error::AlreadyExists(_) => "already exists".into(),
        Error::Invalid(_) => "invalid".into(),
        Error::Busy(_) => "busy".into(),
        Error::Format { .. } => "does not parse".into(),
        Error::Io { source, .. } => io(source),
        Error::NotImplemented(_) => "not implemented".into(),
        Error::Conflict(_) => "changed on disk".into(),
        Error::Waiting(words) | Error::Unavailable(words) => (*words).into(),
        Error::UnsupportedVersion(_) => "unsupported version".into(),
        Error::BackupTooLarge => "backup too large".into(),
    }
}

pub trait Kind {
    fn kind_words(&self) -> String;
}

impl Kind for crate::Error {
    fn kind_words(&self) -> String {
        error(self)
    }
}

impl Kind for std::io::Error {
    fn kind_words(&self) -> String {
        io(self)
    }
}

#[must_use]
pub fn err(e: &impl Kind) -> String {
    e.kind_words()
}

#[must_use]
pub fn io(e: &std::io::Error) -> String {
    format!("i/o {:?}", e.kind())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shown_path_or_error_holds_no_name() {
        let planted = "manuscript/Rahasia Nama/Bab Rahasia.md";
        let shown = path(planted);
        assert!(!shown.contains("Rahasia"), "{shown}");
        assert!(shown.starts_with("manuscript/…/….md#"), "{shown}");
        assert_eq!(shown, path(planted));
        assert_ne!(shown, path("manuscript/Rahasia Nama/Bab Lain.md"));
        let mut fnv: u32 = 0x811c_9dc5;
        for b in planted.bytes() {
            fnv ^= u32::from(b);
            fnv = fnv.wrapping_mul(0x0100_0193);
        }
        assert!(!shown.ends_with(&format!("#{fnv:08x}")), "{shown}");
        assert!(path("manuscript/Rahasia/_folder.yaml").starts_with("manuscript/…/_folder.yaml#"));
        assert!(path("kalem.yaml").starts_with("kalem.yaml#"));
        assert!(!path("Rahasia/x").contains("Rahasia"));
        assert!(!path("research/Rahasia.verylongextension").contains("verylong"));
        let e = crate::Error::Io {
            path: std::path::PathBuf::from("/home/penulis/Rahasia/kalem.yaml"),
            source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Rahasia"),
        };
        assert_eq!(error(&e), "i/o PermissionDenied");
        let parse = crate::Error::Format {
            path: "/x/Rahasia.md".into(),
            message: "Rahasia".into(),
        };
        assert!(!error(&parse).contains("Rahasia"));
    }
}
