use std::io::Read;
use std::time::Duration;

use kalem_publish_client::errors::PublishApiError;
use kalem_publish_client::wire::{
    AccountResponse, AccountSnapshot, AuthExchangeResponse, CommitReleaseResponse,
    CreateQuoteLinkRequest, CreateQuoteLinkResponse, CreateSiteRequest, ListQuoteLinksResponse,
    ListSitesResponse, MetaResponse, PublishPreflightResponse, QuoteSourceResponse,
    RollbackRequest, SiteResponse, SiteSnapshotResponse, SiteSummary, StudioCodeResponse,
};
use kalem_publish_client::{
    CONTRACT_VERSION, MAX_JSON_RESPONSE_BYTES, MAX_QUOTE_LINKS_LIST_RESPONSE_BYTES,
    MAX_QUOTE_SOURCE_RESPONSE_BYTES, MAX_SNAPSHOT_RESPONSE_BYTES,
};
use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use reqwest::header::{
    AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, ETAG, HeaderValue, IF_NONE_MATCH, RETRY_AFTER,
};
use serde::Serialize;
use zeroize::Zeroizing;

#[derive(Debug, Clone)]
pub enum SnapshotFetchResult {
    Modified {
        snapshot: Box<SiteSnapshotResponse>,
        etag: Option<String>,
    },
    NotModified {
        etag: Option<String>,
    },
}

pub struct PublishHttp {
    base: String,
    client: Client,
    user_agent: String,
}

impl PublishHttp {
    pub fn new(base: impl Into<String>) -> Self {
        let base_str = base.into().trim_end_matches('/').to_string();
        let client = build_client(Duration::from_secs(15), Duration::from_secs(60));
        let user_agent = format!("kalem/{} ({})", env!("CARGO_PKG_VERSION"), platform_name());
        Self {
            base: base_str,
            client,
            user_agent,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn apply_common_headers(
        &self,
        req: reqwest::blocking::RequestBuilder,
        token: Option<&Zeroizing<String>>,
    ) -> reqwest::blocking::RequestBuilder {
        let mut r = req
            .header("Kalem-Client", &self.user_agent)
            .header("Kalem-Contract", CONTRACT_VERSION);
        if let Some(tok) = token {
            let bearer = Zeroizing::new(format!("Bearer {}", tok.as_str()));
            if let Ok(mut val) = HeaderValue::from_str(bearer.as_str()) {
                val.set_sensitive(true);
                r = r.header(AUTHORIZATION, val);
            }
        }
        r
    }

    pub fn get_meta(&self) -> Result<MetaResponse, PublishApiError> {
        let resp = self
            .apply_common_headers(self.client.get(self.url("/v1/meta")), None)
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_response(resp, MAX_JSON_RESPONSE_BYTES)
    }

    pub fn auth_exchange(
        &self,
        assertion: &Zeroizing<String>,
        code_verifier: Option<&Zeroizing<String>>,
    ) -> Result<AuthExchangeResponse, PublishApiError> {
        #[derive(Serialize)]
        struct ExchangeBody<'a> {
            assertion: &'a str,
            #[serde(rename = "codeVerifier", skip_serializing_if = "Option::is_none")]
            code_verifier: Option<&'a str>,
        }
        let payload = ExchangeBody {
            assertion: assertion.as_str(),
            code_verifier: code_verifier.map(|v| v.as_str()),
        };
        let cap = 64
            + assertion.len().saturating_mul(2)
            + code_verifier
                .map(|v| v.len().saturating_mul(2))
                .unwrap_or(0);
        let mut body = Zeroizing::new(Vec::with_capacity(cap));
        serde_json::to_writer(&mut *body, &payload).map_err(|_| {
            PublishApiError::InvalidResponse("auth payload encode failed".to_string())
        })?;
        let resp = self
            .apply_common_headers(self.client.post(self.url("/v1/auth/exchange")), None)
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            .body(std::mem::take(&mut *body))
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_secret_response(resp, MAX_JSON_RESPONSE_BYTES)
    }

    pub fn auth_sign_out(&self, token: &Zeroizing<String>) -> Result<(), PublishApiError> {
        let resp = self
            .apply_common_headers(
                self.client
                    .post(self.url("/v1/auth/sign-out"))
                    .timeout(Duration::from_secs(5)),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        let status = resp.status();
        if status == StatusCode::NO_CONTENT || status.is_success() {
            return Ok(());
        }
        let retry = parse_retry_after(&resp);
        let bytes = read_bounded(resp, MAX_JSON_RESPONSE_BYTES)?;
        Err(PublishApiError::from_http_error(
            status.as_u16(),
            &bytes,
            retry,
        ))
    }

    pub fn auth_studio_code(
        &self,
        token: &Zeroizing<String>,
    ) -> Result<StudioCodeResponse, PublishApiError> {
        let resp = self
            .apply_common_headers(
                self.client.post(self.url("/v1/auth/studio-code")),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_secret_response(resp, MAX_JSON_RESPONSE_BYTES)
    }

    pub fn get_account(
        &self,
        token: &Zeroizing<String>,
    ) -> Result<AccountSnapshot, PublishApiError> {
        let resp = self
            .apply_common_headers(self.client.get(self.url("/v1/account")), Some(token))
            .send()
            .map_err(map_reqwest_err)?;
        let wrapped: AccountResponse = parse_json_response(resp, MAX_JSON_RESPONSE_BYTES)?;
        Ok(wrapped.account)
    }

    pub fn list_sites(
        &self,
        token: &Zeroizing<String>,
    ) -> Result<Vec<SiteSummary>, PublishApiError> {
        let resp = self
            .apply_common_headers(self.client.get(self.url("/v1/sites")), Some(token))
            .send()
            .map_err(map_reqwest_err)?;
        let wrapped: ListSitesResponse = parse_json_response(resp, MAX_JSON_RESPONSE_BYTES)?;
        Ok(wrapped.sites)
    }

    pub fn create_site(
        &self,
        token: &Zeroizing<String>,
        req: &CreateSiteRequest,
    ) -> Result<SiteSummary, PublishApiError> {
        let body =
            serde_json::to_vec(req).map_err(|e| PublishApiError::InvalidResponse(e.to_string()))?;
        let resp = self
            .apply_common_headers(self.client.post(self.url("/v1/sites")), Some(token))
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            .body(body)
            .send()
            .map_err(map_reqwest_err)?;
        let wrapped: SiteResponse = parse_json_response(resp, MAX_JSON_RESPONSE_BYTES)?;
        Ok(wrapped.site)
    }

    pub fn get_snapshot(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        if_none_match: Option<&str>,
    ) -> Result<SnapshotFetchResult, PublishApiError> {
        validate_path_id("site_id", site_id)?;
        let mut req = self.apply_common_headers(
            self.client
                .get(self.url(&format!("/v1/sites/{site_id}/snapshot"))),
            Some(token),
        );
        if let Some(etag) = if_none_match {
            req = req.header(IF_NONE_MATCH, etag);
        }
        let resp = req.send().map_err(map_reqwest_err)?;
        let status = resp.status();
        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        if status == StatusCode::NOT_MODIFIED {
            return Ok(SnapshotFetchResult::NotModified { etag });
        }
        let snapshot: SiteSnapshotResponse =
            parse_json_response(resp, MAX_SNAPSHOT_RESPONSE_BYTES)?;
        Ok(SnapshotFetchResult::Modified {
            snapshot: Box::new(snapshot),
            etag,
        })
    }

    pub fn preflight_release_raw(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        canonical_request_json: &str,
    ) -> Result<PublishPreflightResponse, PublishApiError> {
        validate_path_id("site_id", site_id)?;
        let resp = self
            .apply_common_headers(
                self.client
                    .post(self.url(&format!("/v1/sites/{site_id}/releases"))),
                Some(token),
            )
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            .body(canonical_request_json.as_bytes().to_vec())
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_response(resp, MAX_SNAPSHOT_RESPONSE_BYTES)
    }

    pub fn put_blob_once(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        release_id: &str,
        sha256: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<(), PublishApiError> {
        validate_path_id("site_id", site_id)?;
        validate_path_id("release_id", release_id)?;
        validate_sha256(sha256)?;
        let resp = self
            .apply_common_headers(
                self.client.put(self.url(&format!(
                    "/v1/sites/{site_id}/releases/{release_id}/blobs/{sha256}"
                ))),
                Some(token),
            )
            .header(CONTENT_TYPE, content_type)
            .header(CONTENT_LENGTH, bytes.len())
            .body(bytes.to_vec())
            .send()
            .map_err(map_reqwest_err)?;
        let status = resp.status();
        let retry = parse_retry_after(&resp);
        let body = read_bounded(resp, MAX_JSON_RESPONSE_BYTES)?;
        if status.is_success() {
            return Ok(());
        }
        Err(PublishApiError::from_http_error(
            status.as_u16(),
            &body,
            retry,
        ))
    }

    pub fn put_blob_with_retry(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        release_id: &str,
        sha256: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<(), PublishApiError> {
        let mut attempt = 0u32;
        loop {
            match self.put_blob_once(token, site_id, release_id, sha256, content_type, bytes) {
                Ok(()) => return Ok(()),
                Err(err) if attempt < 3 && err.is_retryable_blob_upload() => {
                    attempt += 1;
                    let delay_secs = err.retry_after_secs().unwrap_or(u64::from(attempt)).min(10);
                    std::thread::sleep(Duration::from_secs(delay_secs));
                }
                Err(err) => return Err(err),
            }
        }
    }

    pub fn commit_release(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        release_id: &str,
    ) -> Result<CommitReleaseResponse, PublishApiError> {
        validate_path_id("site_id", site_id)?;
        validate_path_id("release_id", release_id)?;
        let resp = self
            .apply_common_headers(
                self.client
                    .post(self.url(&format!("/v1/sites/{site_id}/releases/{release_id}/commit"))),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_response(resp, MAX_JSON_RESPONSE_BYTES)
    }

    pub fn abort_release(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        release_id: &str,
    ) -> Result<(), PublishApiError> {
        validate_path_id("site_id", site_id)?;
        validate_path_id("release_id", release_id)?;
        let resp = self
            .apply_common_headers(
                self.client
                    .delete(self.url(&format!("/v1/sites/{site_id}/releases/{release_id}"))),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        let status = resp.status();
        if status == StatusCode::NO_CONTENT || status.is_success() {
            return Ok(());
        }
        let retry = parse_retry_after(&resp);
        let body = read_bounded(resp, MAX_JSON_RESPONSE_BYTES)?;
        Err(PublishApiError::from_http_error(
            status.as_u16(),
            &body,
            retry,
        ))
    }

    pub fn rollback_site(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        req: &RollbackRequest,
    ) -> Result<CommitReleaseResponse, PublishApiError> {
        validate_path_id("site_id", site_id)?;
        let body =
            serde_json::to_vec(req).map_err(|e| PublishApiError::InvalidResponse(e.to_string()))?;
        let resp = self
            .apply_common_headers(
                self.client
                    .post(self.url(&format!("/v1/sites/{site_id}/rollback"))),
                Some(token),
            )
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            .body(body)
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_response(resp, MAX_JSON_RESPONSE_BYTES)
    }

    pub fn unpublish_site(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
    ) -> Result<SiteSummary, PublishApiError> {
        validate_path_id("site_id", site_id)?;
        let resp = self
            .apply_common_headers(
                self.client
                    .post(self.url(&format!("/v1/sites/{site_id}/unpublish"))),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        let wrapped: SiteResponse = parse_json_response(resp, MAX_JSON_RESPONSE_BYTES)?;
        Ok(wrapped.site)
    }

    pub fn delete_site(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
    ) -> Result<(), PublishApiError> {
        validate_path_id("site_id", site_id)?;
        let resp = self
            .apply_common_headers(
                self.client
                    .delete(self.url(&format!("/v1/sites/{site_id}"))),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        let status = resp.status();
        if status.is_success() {
            return Ok(());
        }
        let retry = parse_retry_after(&resp);
        let body = read_bounded(resp, MAX_JSON_RESPONSE_BYTES)?;
        Err(PublishApiError::from_http_error(
            status.as_u16(),
            &body,
            retry,
        ))
    }

    pub fn get_quote_source(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        node_id: &str,
    ) -> Result<QuoteSourceResponse, PublishApiError> {
        validate_base32_path_id("site_id", site_id)?;
        validate_path_id("node_id", node_id)?;
        let resp = self
            .apply_common_headers(
                self.client
                    .get(self.url(&format!("/v1/sites/{site_id}/nodes/{node_id}/quote-source"))),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_response(resp, MAX_QUOTE_SOURCE_RESPONSE_BYTES)
    }

    pub fn create_quote_link(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        req: &CreateQuoteLinkRequest,
    ) -> Result<CreateQuoteLinkResponse, PublishApiError> {
        validate_base32_path_id("site_id", site_id)?;
        let body =
            serde_json::to_vec(req).map_err(|e| PublishApiError::InvalidResponse(e.to_string()))?;
        let resp = self
            .apply_common_headers(
                self.client
                    .post(self.url(&format!("/v1/sites/{site_id}/quote-links"))),
                Some(token),
            )
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            .body(body)
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_response(resp, MAX_JSON_RESPONSE_BYTES)
    }

    pub fn list_quote_links(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
    ) -> Result<ListQuoteLinksResponse, PublishApiError> {
        validate_base32_path_id("site_id", site_id)?;
        let resp = self
            .apply_common_headers(
                self.client
                    .get(self.url(&format!("/v1/sites/{site_id}/quote-links"))),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        parse_json_response(resp, MAX_QUOTE_LINKS_LIST_RESPONSE_BYTES)
    }

    pub fn delete_quote_link(
        &self,
        token: &Zeroizing<String>,
        site_id: &str,
        quote_id: &str,
    ) -> Result<(), PublishApiError> {
        validate_base32_path_id("site_id", site_id)?;
        validate_base32_path_id("quote_id", quote_id)?;
        let resp = self
            .apply_common_headers(
                self.client
                    .delete(self.url(&format!("/v1/sites/{site_id}/quote-links/{quote_id}"))),
                Some(token),
            )
            .send()
            .map_err(map_reqwest_err)?;
        let status = resp.status();
        if status == StatusCode::NO_CONTENT || status.is_success() {
            return Ok(());
        }
        let retry = parse_retry_after(&resp);
        let body = read_bounded(resp, MAX_JSON_RESPONSE_BYTES)?;
        Err(PublishApiError::from_http_error(
            status.as_u16(),
            &body,
            retry,
        ))
    }
}

fn build_client(connect_timeout: Duration, timeout: Duration) -> Client {
    kalem_core::research::net::install_crypto_provider();
    Client::builder()
        .tls_backend_preconfigured(kalem_net::tls::client_config())
        .connect_timeout(connect_timeout)
        .timeout(timeout)
        .tcp_keepalive(Duration::from_secs(30))
        .tcp_keepalive_interval(Duration::from_secs(10))
        .tcp_keepalive_retries(3)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .referer(false)
        .build()
        .expect("a TLS client with the ring provider")
}

fn platform_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else {
        "linux"
    }
}

fn map_reqwest_err(err: reqwest::Error) -> PublishApiError {
    if err.is_timeout() {
        PublishApiError::Timeout
    } else {
        PublishApiError::Network(err.to_string())
    }
}

fn parse_retry_after(resp: &Response) -> Option<u64> {
    resp.headers()
        .get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
}

fn read_bounded(resp: Response, cap: usize) -> Result<Vec<u8>, PublishApiError> {
    let mut buf = Vec::new();
    resp.take((cap as u64).saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| PublishApiError::Network(e.to_string()))?;
    if buf.len() > cap {
        return Err(PublishApiError::InvalidResponse(format!(
            "response body exceeded {cap} byte cap"
        )));
    }
    Ok(buf)
}

fn parse_json_response<T: serde::de::DeserializeOwned>(
    resp: Response,
    cap: usize,
) -> Result<T, PublishApiError> {
    let status = resp.status();
    let retry = parse_retry_after(&resp);
    let body = read_bounded(resp, cap)?;
    if !status.is_success() {
        return Err(PublishApiError::from_http_error(
            status.as_u16(),
            &body,
            retry,
        ));
    }
    serde_json::from_slice(&body)
        .map_err(|e| PublishApiError::InvalidResponse(format!("JSON decode failed: {e}")))
}

fn read_bounded_secret(resp: Response, cap: usize) -> Result<Zeroizing<Vec<u8>>, PublishApiError> {
    let mut buf = Zeroizing::new(Vec::new());
    resp.take((cap as u64).saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| PublishApiError::Network(e.to_string()))?;
    if buf.len() > cap {
        return Err(PublishApiError::InvalidResponse(format!(
            "response body exceeded {cap} byte cap"
        )));
    }
    Ok(buf)
}

fn parse_json_secret_response<T: serde::de::DeserializeOwned>(
    resp: Response,
    cap: usize,
) -> Result<T, PublishApiError> {
    let status = resp.status();
    let retry = parse_retry_after(&resp);
    let body = read_bounded_secret(resp, cap)?;
    if !status.is_success() {
        return Err(PublishApiError::from_http_error(
            status.as_u16(),
            &body,
            retry,
        ));
    }
    serde_json::from_slice(&body).map_err(|_| {
        PublishApiError::InvalidResponse("invalid server response on auth endpoint".to_string())
    })
}

fn validate_base32_path_id(label: &str, value: &str) -> Result<(), PublishApiError> {
    if !crate::browser::is_valid_base32_id(value) {
        return Err(PublishApiError::InvalidResponse(format!(
            "invalid {label} identifier"
        )));
    }
    Ok(())
}

fn validate_path_id(label: &str, value: &str) -> Result<(), PublishApiError> {
    let ok = !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !ok {
        return Err(PublishApiError::InvalidResponse(format!(
            "invalid {label} identifier"
        )));
    }
    Ok(())
}

fn validate_sha256(value: &str) -> Result<(), PublishApiError> {
    let ok = value.len() == 64
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !ok {
        return Err(PublishApiError::InvalidResponse(
            "invalid sha256 digest".to_string(),
        ));
    }
    Ok(())
}
