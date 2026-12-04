#![cfg_attr(not(test), warn(clippy::too_many_lines, clippy::cognitive_complexity))]

pub use kalem_sync_crypto as crypto;
pub(crate) use kalem_sync_crypto::strict;

pub mod engine;
pub mod gov;
pub mod hist;
pub mod hosted;
pub mod local;
pub mod meta;
pub mod model;
pub mod paths;
pub mod plan;
pub mod remote;
pub mod sched;
pub mod shared;
#[cfg(any(test, feature = "sim"))]
#[doc(hidden)]
pub mod sim;
pub mod state;
pub mod vault;

#[used]
pub static KALEM_SYNC_ENGINE_MARKER: &[u8] = b"kalem-sync-engine-linked-v1";
