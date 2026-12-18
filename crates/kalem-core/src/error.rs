use std::path::PathBuf;

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no project is open")]
    NoProject,
    #[error("not a Kalem project: {}", .0.display())]
    NotAProject(PathBuf),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("already exists: {}", .0.display())]
    AlreadyExists(PathBuf),
    #[error("invalid request: {0}")]
    Invalid(String),
    #[error("file is busy (held by another program): {}", .0.display())]
    Busy(PathBuf),
    #[error("cannot parse {}: {message}", path.display())]
    Format { path: PathBuf, message: String },
    #[error("i/o error at {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("not implemented yet: {0}")]
    NotImplemented(&'static str),
    #[error("changed on disk since it was read: {0}")]
    Conflict(String),
    #[error("{0}")]
    Waiting(&'static str),
    #[error("{0}")]
    Unavailable(&'static str),
    #[error("unsupported version: {0}")]
    UnsupportedVersion(String),
    #[error("backup exceeds the maximum allowed size")]
    BackupTooLarge,
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorKind {
    NoProject,
    NotAProject,
    NotFound,
    AlreadyExists,
    Invalid,
    Busy,
    Format,
    Io,
    NotImplemented,
    Conflict,
    UnsupportedVersion,
    BackupTooLarge,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct IpcError {
    pub kind: ErrorKind,
    pub message: String,
}

impl From<Error> for IpcError {
    fn from(e: Error) -> Self {
        let kind = match &e {
            Error::NoProject => ErrorKind::NoProject,
            Error::NotAProject(_) => ErrorKind::NotAProject,
            Error::NotFound(_) => ErrorKind::NotFound,
            Error::AlreadyExists(_) => ErrorKind::AlreadyExists,
            Error::Invalid(_) => ErrorKind::Invalid,
            Error::Busy(_) => ErrorKind::Busy,
            Error::Format { .. } => ErrorKind::Format,
            Error::Io { .. } => ErrorKind::Io,
            Error::NotImplemented(_) => ErrorKind::NotImplemented,
            Error::Conflict(_) => ErrorKind::Conflict,
            Error::Waiting(_) => ErrorKind::Busy,
            Error::Unavailable(_) => ErrorKind::Io,
            Error::UnsupportedVersion(_) => ErrorKind::UnsupportedVersion,
            Error::BackupTooLarge => ErrorKind::BackupTooLarge,
        };
        IpcError {
            kind,
            message: e.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_error_shape() {
        let e: IpcError = Error::NotFound("k7f3q2xd".into()).into();
        assert_eq!(
            serde_json::to_value(e).unwrap(),
            serde_json::json!({"kind": "not_found", "message": "not found: k7f3q2xd"})
        );
    }
}
