#![cfg_attr(not(test), warn(clippy::too_many_lines, clippy::cognitive_complexity))]

mod platform;
pub use platform::Platform;
pub mod sealed;
pub use sealed::Sealed;

pub mod derive;
pub mod encoding;
pub mod envelope;
pub mod ids;
pub mod kdf;
pub mod multipart;
pub mod recovery;
pub mod secret;
pub mod strength;
pub mod strict;
pub mod unicode;
pub(crate) mod unicode_tables;
pub mod wrap;
