use std::net::TcpStream;
#[cfg(not(target_os = "android"))]
use std::sync::Arc;
use std::time::Duration;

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

pub(crate) fn set_keepalive(stream: &TcpStream) -> std::io::Result<()> {
    let sock = socket2::SockRef::from(stream);
    sock.set_keepalive(true)?;
    sock.set_tcp_keepalive(
        &socket2::TcpKeepalive::new()
            .with_time(Duration::from_secs(30))
            .with_interval(Duration::from_secs(10)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_tls_config_builds_the_same_every_time() {
        let a = client_config();
        let b = client_config();
        assert!(a.enable_sni);
        assert_eq!(a.alpn_protocols, vec![b"http/1.1".to_vec()]);
        assert_eq!(b.alpn_protocols, a.alpn_protocols);
        assert_eq!(b.enable_sni, a.enable_sni);
        assert_eq!(
            a.crypto_provider().kx_groups.first().map(|g| g.name()),
            Some(rustls::NamedGroup::X25519MLKEM768)
        );
    }

    #[test]
    fn keepalive_reads_back_on_after_the_helper_runs() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        assert!(
            !socket2::SockRef::from(&stream).keepalive().unwrap(),
            "a fresh socket has no keepalive (the negative)"
        );
        set_keepalive(&stream).unwrap();
        assert!(socket2::SockRef::from(&stream).keepalive().unwrap());
    }

    #[test]
    #[ignore = "live network interop probe against Cloudflare PQ edge"]
    fn live_cloudflare_negotiates_x25519mlkem768() {
        use std::io::{Read, Write};
        use std::net::ToSocketAddrs;
        let cfg = std::sync::Arc::new(client_config());
        let name = rustls::pki_types::ServerName::try_from("cloudflare.com").unwrap();
        let mut conn = rustls::ClientConnection::new(cfg, name).unwrap();
        let addr = ("cloudflare.com", 443)
            .to_socket_addrs()
            .unwrap()
            .next()
            .unwrap();
        let mut sock = TcpStream::connect_timeout(&addr, Duration::from_secs(10)).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        sock.set_write_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut stream = rustls::Stream::new(&mut conn, &mut sock);
        stream
            .write_all(b"HEAD / HTTP/1.1\r\nHost: cloudflare.com\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut resp = [0u8; 32];
        let n = stream.read(&mut resp).unwrap();
        assert!(n > 0);
        assert_eq!(
            conn.protocol_version(),
            Some(rustls::ProtocolVersion::TLSv1_3)
        );
        assert_eq!(
            conn.negotiated_key_exchange_group().map(|g| g.name()),
            Some(rustls::NamedGroup::X25519MLKEM768)
        );
    }
}
