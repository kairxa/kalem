#[cfg(not(target_os = "android"))]
use std::sync::Arc;

pub(crate) fn client_config() -> rustls::ClientConfig {
    crate::core::research::net::install_crypto_provider();
    #[cfg(target_os = "android")]
    let mut config = crate::mobile::tls_config();
    #[cfg(not(target_os = "android"))]
    let mut config = platform_config();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config
}

#[cfg(not(target_os = "android"))]
fn platform_config() -> rustls::ClientConfig {
    let provider = Arc::new(crate::core::research::net::crypto_provider());
    let verifier = rustls_platform_verifier::Verifier::new(provider.clone())
        .expect("the platform verifier builds on the hybrid PQ provider");
    rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(rustls::ALL_VERSIONS)
        .expect("TLS 1.2 and 1.3 are usable versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_tls_config_uses_pq_and_http11_alpn() {
        let a = client_config();
        let b = client_config();
        assert!(a.enable_sni);
        assert_eq!(a.alpn_protocols, vec![b"http/1.1".to_vec()]);
        assert_eq!(b.alpn_protocols, a.alpn_protocols);
        assert_eq!(
            a.crypto_provider().kx_groups.first().map(|g| g.name()),
            Some(rustls::NamedGroup::X25519MLKEM768)
        );
    }
}
