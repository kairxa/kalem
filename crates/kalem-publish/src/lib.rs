pub mod auth;
pub mod browser;
pub mod config;
pub mod engine;
pub mod http;
pub mod plan;
pub mod publish_assets;
pub mod publish_html;
pub mod quote_links;
pub mod rebase;
pub mod state;

#[cfg(test)]
mod wire_tests;

pub const IS_STAGING: bool = cfg!(kalem_staging);

pub const DEFAULT_API_BASE_URL: &str = "https://publish-api.kalem.ink";
#[cfg(kalem_staging)]
pub const STAGING_API_BASE_URL: &str = "https://publish-api-staging.kalem.ink";
pub const DEFAULT_STUDIO_HOST: &str = "studio.kalem.ink";
pub const DEFAULT_CONNECT_HOST: &str = "kalem.ink";

#[must_use]
pub fn api_base_url() -> String {
    #[cfg(any(debug_assertions, test))]
    if let Ok(raw) = std::env::var("KALEM_PUBLISH_BASE_URL") {
        let trimmed = raw.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    #[cfg(kalem_staging)]
    {
        STAGING_API_BASE_URL.to_string()
    }
    #[cfg(not(kalem_staging))]
    {
        DEFAULT_API_BASE_URL.to_string()
    }
}

#[must_use]
pub fn api_base_override() -> Option<String> {
    #[cfg(any(debug_assertions, test))]
    if let Ok(raw) = std::env::var("KALEM_PUBLISH_BASE_URL") {
        let trimmed = raw.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

#[must_use]
pub fn studio_host() -> String {
    #[cfg(kalem_staging)]
    {
        return "studio-staging.kalem.ink".to_string();
    }
    #[cfg(not(kalem_staging))]
    {
        DEFAULT_STUDIO_HOST.to_string()
    }
}

#[must_use]
pub fn connect_host() -> String {
    #[cfg(kalem_staging)]
    {
        return "staging.kalem.ink".to_string();
    }
    #[cfg(not(kalem_staging))]
    {
        DEFAULT_CONNECT_HOST.to_string()
    }
}

#[must_use]
pub fn publish_service_name(identifier: &str, profile: Option<&str>) -> String {
    let base_ov = api_base_override();
    kalem_net::secret_store::service_for("kalem-publish", identifier, profile, base_ov.as_deref())
}

#[must_use]
pub fn platform_secret_store(
    service: &str,
) -> std::sync::Arc<dyn kalem_net::secret_store::SecretStore> {
    #[cfg(target_os = "android")]
    {
        std::sync::Arc::new(kalem_net::secret_store::AndroidKeyStore::new(service))
    }
    #[cfg(not(target_os = "android"))]
    {
        std::sync::Arc::new(kalem_net::secret_store::KeyringStore::new(service))
    }
}
