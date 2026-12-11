pub mod android;
pub mod browser;
pub mod secret_store;
pub mod tls;

pub const IS_STAGING: bool = cfg!(kalem_staging);
