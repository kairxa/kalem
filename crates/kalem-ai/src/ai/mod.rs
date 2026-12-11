pub mod book;
pub mod chatgpt;
pub mod cite;
pub mod codex_suggest;
pub mod context;
pub mod endpoint;
pub mod engine;
pub mod events;
pub mod failures;
pub mod http;
pub mod log;
pub mod mcp_info;
pub mod memfile;
pub mod memory;
pub mod model;
pub mod models;
pub mod oauth;
pub mod openrouter_auth;
pub mod place;
pub mod reasoning;
pub mod reply;
pub mod retrieve;
pub mod secrets;
pub mod service;
pub mod settings;
pub mod tasks;
pub mod tokens;
pub mod view;
pub mod writes;

pub use service::{Ai, CHATGPT_AVAILABLE};

#[cfg(test)]
pub(crate) mod tests;
