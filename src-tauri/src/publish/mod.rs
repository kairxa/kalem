pub(crate) mod auth;
pub(crate) mod config;
pub(crate) mod engine;
pub(crate) mod http;
pub(crate) mod plan;
pub(crate) mod rebase;
pub(crate) mod state;

#[cfg(test)]
mod wire_tests;

pub(crate) const DEFAULT_API_BASE_URL: &str = "https://publish-api.kalem.ink";
#[cfg(kalem_staging)]
pub(crate) const STAGING_API_BASE_URL: &str = "https://publish-api-staging.kalem.ink";
pub(crate) const DEFAULT_STUDIO_HOST: &str = "studio.kalem.ink";
pub(crate) const DEFAULT_CONNECT_HOST: &str = "kalem.ink";

#[must_use]
pub(crate) fn api_base_url() -> String {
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
pub(crate) fn api_base_override() -> Option<String> {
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
pub(crate) fn studio_host() -> String {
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
pub(crate) fn connect_host() -> String {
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
pub(crate) fn publish_service_name(identifier: &str, profile: Option<&str>) -> String {
    let base_ov = api_base_override();
    crate::net::secret_store::service_for("kalem-publish", identifier, profile, base_ov.as_deref())
}
