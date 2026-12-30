pub mod md;
pub mod opc;
pub mod parse;
mod parts;
mod ruby;
pub mod xml;
pub mod zip;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::safe_io::{self, OpenRegularOutcome};
use crate::{Error, Result};

pub(super) fn fmt_err(part: &str, message: impl Into<String>) -> Error {
    Error::Format {
        path: PathBuf::from(part),
        message: message.into(),
    }
}

pub const MAX_DOCX_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_DECOMPRESSED_TOTAL: u64 = 64 * 1024 * 1024;
pub const MAX_DOCUMENT_XML_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_PART_XML_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_IMAGES_COUNT: usize = 200;
pub const MAX_IMAGES_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_IMAGE_DIMENSION: u32 = 4096;
pub const MAX_SCENES: usize = 2_000;
pub const MAX_FOOTNOTES: usize = 2_000;
pub const MAX_COMMENTS: usize = 5_000;
pub const MAX_MD_OUTPUT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_ATTR_STRING_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct OutputBudget {
    remaining: usize,
}

impl OutputBudget {
    pub fn new(limit: usize) -> Self {
        Self { remaining: limit }
    }

    pub fn charge(&mut self, bytes: usize) -> Result<()> {
        if bytes > self.remaining {
            return Err(Error::Invalid(
                "Word document expanded text exceeds the 32 MB limit".into(),
            ));
        }
        self.remaining -= bytes;
        Ok(())
    }
}

const OLE2_MAGIC: &[u8; 8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1";

#[derive(Debug, Clone, Copy, Default)]
pub struct DocxReadOptions {
    pub load_media: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocxWarningKind {
    Tables,
    HeadersFooters,
    TextBoxesOrObjects,
    UnderlineAsItalic,
    ResolvedComments,
    ImageMissing,
    ImageUnsupported,
    Malformed,
    CriticFallback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxWarning {
    pub kind: DocxWarningKind,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxBookmarkEvent {
    pub id: String,
    pub name: String,
    pub is_start: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocxRevKind {
    Insert,
    Delete,
    MoveFrom,
    MoveTo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxRevMeta {
    pub id: String,
    pub kind: DocxRevKind,
    pub author: Option<String>,
    pub date: Option<String>,
    pub move_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxInline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        strike: bool,
        underline: bool,
        code: bool,
        rev: Option<Arc<DocxRevMeta>>,
    },
    Ruby {
        base: String,
        reading: String,
        bold: bool,
        italic: bool,
        strike: bool,
        underline: bool,
        rev: Option<Arc<DocxRevMeta>>,
    },
    LineBreak {
        rev: Option<Arc<DocxRevMeta>>,
    },
    Link {
        url: Arc<str>,
        children: Vec<DocxInline>,
    },
    Image {
        rel_id: String,
        alt: String,
        target: Option<Arc<str>>,
    },
    FootnoteRef {
        id: String,
        is_endnote: bool,
    },
    CommentStart {
        id: String,
    },
    CommentEnd {
        id: String,
    },
    CommentRef {
        id: String,
    },
    BookmarkStart {
        id: String,
        name: String,
    },
    BookmarkEnd {
        id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocxListInfo {
    pub ordered: bool,
    pub level: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocxParaKind {
    Normal,
    Title,
    Subtitle,
    Heading(u8),
    Quote,
    ListItem(DocxListInfo),
    SceneBreak,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxPara {
    pub kind: DocxParaKind,
    pub inlines: Vec<DocxInline>,
    pub ppr_rev: Option<Arc<DocxRevMeta>>,
    pub bookmarks_before: Vec<DocxBookmarkEvent>,
    pub bookmarks_after: Vec<DocxBookmarkEvent>,
    pub from_table: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxComment {
    pub id: String,
    pub para_id: Option<String>,
    pub author: Option<String>,
    pub date: Option<String>,
    pub text: String,
    pub done: bool,
    pub parent_para_id: Option<String>,
    pub replies: Vec<DocxComment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxFootnote {
    pub id: String,
    pub is_endnote: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxMedia {
    pub path: String,
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ParsedDocx {
    pub blake3: String,
    pub title: Option<String>,
    pub paras: Vec<DocxPara>,
    pub comments: HashMap<String, DocxComment>,
    pub footnotes: HashMap<String, DocxFootnote>,
    pub endnotes: HashMap<String, DocxFootnote>,
    pub media: HashMap<String, DocxMedia>,
    pub warnings: Vec<DocxWarning>,
    pub resolved_comments_count: u32,
}

pub fn read_docx_file(path: &Path, opts: DocxReadOptions) -> Result<ParsedDocx> {
    let outcome = safe_io::open_regular_no_follow(path, MAX_DOCX_FILE_BYTES).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::NotFound(path.display().to_string())
        } else {
            crate::fs::io_err(path, e)
        }
    })?;
    let file = match outcome {
        OpenRegularOutcome::File { file, .. } => file,
        OpenRegularOutcome::TooBig => {
            return Err(Error::Invalid(
                "Word document is larger than the 50 MB limit".into(),
            ));
        }
        OpenRegularOutcome::NotRegular => {
            return Err(crate::import::refused("not_docx"));
        }
        OpenRegularOutcome::NotDownloaded => {
            return Err(Error::Invalid(
                "Word document is not downloaded on this device yet".into(),
            ));
        }
    };
    let bytes = zip::read_bounded_stream(file, MAX_DOCX_FILE_BYTES)
        .map_err(|e| crate::fs::io_err(path, e))?
        .ok_or_else(|| Error::Invalid("Word document is larger than the 50 MB limit".into()))?;
    read_docx_bytes(&bytes, opts)
}

pub fn read_docx_bytes(bytes: &[u8], opts: DocxReadOptions) -> Result<ParsedDocx> {
    if bytes.starts_with(OLE2_MAGIC) {
        return Err(crate::import::refused("legacy_or_encrypted_doc"));
    }
    let hash = blake3::hash(bytes).to_hex().to_string();
    let mut archive = zip::OoxmlZip::open(bytes)?;
    parse::parse_archive(&mut archive, hash, opts)
}
