use ml_kem::kem::{Ciphertext, Decapsulate, Encapsulate, Generate, KeyExport};
use ml_kem::{DecapsulationKey, EncapsulationKey, MlKem768};
use rand::rand_core::{TryCryptoRng, TryRng};
use rustls::crypto::{
    ActiveKeyExchange, CompletedKeyExchange, CryptoProvider, SharedSecret, SupportedKxGroup,
};
use rustls::ffdhe_groups::FfdheGroup;
use rustls::{Error, NamedGroup, PeerMisbehaved, ProtocolVersion};
use zeroize::Zeroizing;

const MLKEM768_EK_LEN: usize = 1184;
const MLKEM768_CT_LEN: usize = 1088;
const MLKEM768_SS_LEN: usize = 32;
const X25519_LEN: usize = 32;
const INVALID_KEY_SHARE: Error = Error::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare);

pub static X25519MLKEM768: &dyn SupportedKxGroup = &X25519MlKem768;

pub fn crypto_provider() -> CryptoProvider {
    let mut provider = rustls::crypto::ring::default_provider();
    let mut kx_groups = Vec::with_capacity(provider.kx_groups.len() + 1);
    kx_groups.push(X25519MLKEM768);
    kx_groups.extend(provider.kx_groups);
    provider.kx_groups = kx_groups;
    provider
}

#[derive(Debug)]
struct RngErr;

impl core::fmt::Display for RngErr {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("system random failed")
    }
}

impl std::error::Error for RngErr {}

impl From<RngErr> for Error {
    fn from(_: RngErr) -> Self {
        Error::from(rustls::crypto::GetRandomFailed)
    }
}

struct RingTryRng;

impl TryRng for RingTryRng {
    type Error = RngErr;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut buf = [0u8; 4];
        self.try_fill_bytes(&mut buf)?;
        Ok(u32::from_le_bytes(buf))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut buf = [0u8; 8];
        self.try_fill_bytes(&mut buf)?;
        Ok(u64::from_le_bytes(buf))
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Self::Error> {
        rustls::crypto::ring::default_provider()
            .secure_random
            .fill(dest)
            .map_err(|_| RngErr)
    }
}

impl TryCryptoRng for RingTryRng {}

struct FallibleBufferRng {
    buf: Zeroizing<[u8; MLKEM768_SS_LEN]>,
    offset: usize,
}

impl FallibleBufferRng {
    fn new() -> Result<Self, Error> {
        let mut buf = Zeroizing::new([0u8; MLKEM768_SS_LEN]);
        rustls::crypto::ring::default_provider()
            .secure_random
            .fill(&mut *buf)?;
        Ok(Self { buf, offset: 0 })
    }
}

impl TryRng for FallibleBufferRng {
    type Error = core::convert::Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut out = [0u8; 4];
        self.try_fill_bytes(&mut out)?;
        Ok(u32::from_le_bytes(out))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut out = [0u8; 8];
        self.try_fill_bytes(&mut out)?;
        Ok(u64::from_le_bytes(out))
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Self::Error> {
        let end = self.offset + dest.len();
        dest.copy_from_slice(&self.buf[self.offset..end]);
        self.offset = end;
        Ok(())
    }
}

impl TryCryptoRng for FallibleBufferRng {}

#[derive(Debug)]
struct X25519MlKem768;

impl SupportedKxGroup for X25519MlKem768 {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let classical = rustls::crypto::ring::kx_group::X25519.start()?;
        let mut rng = RingTryRng;
        let dk = DecapsulationKey::<MlKem768>::try_generate_from_rng(&mut rng)?;
        let ek_bytes = dk.encapsulation_key().to_bytes();

        let mut combined_pub_key = Vec::with_capacity(MLKEM768_EK_LEN + X25519_LEN);
        combined_pub_key.extend_from_slice(ek_bytes.as_slice());
        combined_pub_key.extend_from_slice(classical.pub_key());

        Ok(Box::new(ActiveX25519MlKem768 {
            classical,
            dk,
            combined_pub_key,
        }))
    }

    fn start_and_complete(&self, client_share: &[u8]) -> Result<CompletedKeyExchange, Error> {
        if client_share.len() != MLKEM768_EK_LEN + X25519_LEN {
            return Err(INVALID_KEY_SHARE);
        }
        let (mlkem_ek_bytes, x25519_share) = client_share.split_at(MLKEM768_EK_LEN);
        let ek_arr = mlkem_ek_bytes.try_into().map_err(|_| INVALID_KEY_SHARE)?;
        let ek = EncapsulationKey::<MlKem768>::new(&ek_arr).map_err(|_| INVALID_KEY_SHARE)?;

        let cl = rustls::crypto::ring::kx_group::X25519.start_and_complete(x25519_share)?;

        let mut encap_rng = FallibleBufferRng::new()?;
        let (ct, pq_ss_raw) = ek.encapsulate_with_rng(&mut encap_rng);
        let pq_ss = Zeroizing::new(pq_ss_raw);

        let mut combined_pub_key = Vec::with_capacity(MLKEM768_CT_LEN + cl.pub_key.len());
        combined_pub_key.extend_from_slice(ct.as_slice());
        combined_pub_key.extend_from_slice(&cl.pub_key);

        let mut secret = Zeroizing::new(Vec::with_capacity(
            MLKEM768_SS_LEN + cl.secret.secret_bytes().len(),
        ));
        secret.extend_from_slice(pq_ss.as_slice());
        secret.extend_from_slice(cl.secret.secret_bytes());

        Ok(CompletedKeyExchange {
            group: NamedGroup::X25519MLKEM768,
            pub_key: combined_pub_key,
            secret: SharedSecret::from(secret.as_slice()),
        })
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn fips(&self) -> bool {
        false
    }

    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

struct ActiveX25519MlKem768 {
    classical: Box<dyn ActiveKeyExchange>,
    dk: DecapsulationKey<MlKem768>,
    combined_pub_key: Vec<u8>,
}

impl ActiveKeyExchange for ActiveX25519MlKem768 {
    fn complete(self: Box<Self>, peer_pub_key: &[u8]) -> Result<SharedSecret, Error> {
        if peer_pub_key.len() != MLKEM768_CT_LEN + X25519_LEN {
            return Err(INVALID_KEY_SHARE);
        }
        let (mlkem_ct_bytes, x25519_share) = peer_pub_key.split_at(MLKEM768_CT_LEN);
        let cl = ActiveKeyExchange::complete(self.classical, x25519_share)?;
        let ct: Ciphertext<MlKem768> = mlkem_ct_bytes.try_into().map_err(|_| INVALID_KEY_SHARE)?;
        let pq_ss = Zeroizing::new(self.dk.decapsulate(&ct));

        let mut secret = Zeroizing::new(Vec::with_capacity(
            MLKEM768_SS_LEN + cl.secret_bytes().len(),
        ));
        secret.extend_from_slice(pq_ss.as_slice());
        secret.extend_from_slice(cl.secret_bytes());
        Ok(SharedSecret::from(secret.as_slice()))
    }

    fn hybrid_component(&self) -> Option<(NamedGroup, &[u8])> {
        Some((self.classical.group(), self.classical.pub_key()))
    }

    fn complete_hybrid_component(
        self: Box<Self>,
        peer_pub_key: &[u8],
    ) -> Result<SharedSecret, Error> {
        ActiveKeyExchange::complete(self.classical, peer_pub_key)
    }

    fn pub_key(&self) -> &[u8] {
        &self.combined_pub_key
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::sync::Arc;

    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
    use rustls::{ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection};

    use super::*;

    const TEST_CA_DER: &[u8] = &[
        0x30, 0x82, 0x01, 0x57, 0x30, 0x82, 0x01, 0x09, 0xa0, 0x03, 0x02, 0x01, 0x02, 0x02, 0x14,
        0x40, 0xfc, 0x33, 0x53, 0x4c, 0xe8, 0x4e, 0x13, 0x40, 0xff, 0xf1, 0x2c, 0xc9, 0x0a, 0x65,
        0xd7, 0x74, 0xe1, 0x39, 0x8e, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x30, 0x18, 0x31,
        0x16, 0x30, 0x14, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x0d, 0x4b, 0x61, 0x6c, 0x65, 0x6d,
        0x20, 0x54, 0x65, 0x73, 0x74, 0x20, 0x43, 0x41, 0x30, 0x20, 0x17, 0x0d, 0x32, 0x36, 0x31,
        0x32, 0x30, 0x35, 0x32, 0x31, 0x31, 0x35, 0x34, 0x36, 0x5a, 0x18, 0x0f, 0x32, 0x31, 0x32,
        0x36, 0x31, 0x31, 0x31, 0x31, 0x32, 0x31, 0x31, 0x35, 0x34, 0x36, 0x5a, 0x30, 0x18, 0x31,
        0x16, 0x30, 0x14, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x0d, 0x4b, 0x61, 0x6c, 0x65, 0x6d,
        0x20, 0x54, 0x65, 0x73, 0x74, 0x20, 0x43, 0x41, 0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b,
        0x65, 0x70, 0x03, 0x21, 0x00, 0x38, 0x89, 0x19, 0x21, 0xb6, 0x78, 0x56, 0x7a, 0x88, 0x9f,
        0x5f, 0x90, 0xe2, 0x39, 0xe2, 0x69, 0xad, 0xee, 0xc1, 0xe5, 0xa1, 0x36, 0xbb, 0x11, 0xa3,
        0x36, 0xda, 0x03, 0xbf, 0x0c, 0xfd, 0x29, 0xa3, 0x63, 0x30, 0x61, 0x30, 0x1d, 0x06, 0x03,
        0x55, 0x1d, 0x0e, 0x04, 0x16, 0x04, 0x14, 0x1b, 0x1e, 0x2f, 0x5c, 0x18, 0xe5, 0x3c, 0x57,
        0xd6, 0xad, 0x43, 0x15, 0xb4, 0x30, 0x8e, 0x6f, 0x85, 0x79, 0xeb, 0x1c, 0x30, 0x1f, 0x06,
        0x03, 0x55, 0x1d, 0x23, 0x04, 0x18, 0x30, 0x16, 0x80, 0x14, 0x1b, 0x1e, 0x2f, 0x5c, 0x18,
        0xe5, 0x3c, 0x57, 0xd6, 0xad, 0x43, 0x15, 0xb4, 0x30, 0x8e, 0x6f, 0x85, 0x79, 0xeb, 0x1c,
        0x30, 0x0f, 0x06, 0x03, 0x55, 0x1d, 0x13, 0x01, 0x01, 0xff, 0x04, 0x05, 0x30, 0x03, 0x01,
        0x01, 0xff, 0x30, 0x0e, 0x06, 0x03, 0x55, 0x1d, 0x0f, 0x01, 0x01, 0xff, 0x04, 0x04, 0x03,
        0x02, 0x02, 0x04, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x41, 0x00, 0xd8, 0xbc,
        0xc0, 0xfd, 0x80, 0xf8, 0x75, 0x94, 0xd4, 0xec, 0x75, 0x54, 0x54, 0x8e, 0x6b, 0x1a, 0xe0,
        0x0c, 0x02, 0xb5, 0x1a, 0x8c, 0x6c, 0x02, 0xc6, 0x43, 0x40, 0x17, 0x8e, 0xad, 0x44, 0x40,
        0x0f, 0xeb, 0xdd, 0x61, 0x68, 0xaa, 0x88, 0xc7, 0xb9, 0x13, 0x9e, 0x98, 0xcd, 0xac, 0x6e,
        0xa0, 0x57, 0x5d, 0x06, 0x4b, 0x2e, 0x70, 0xba, 0xbd, 0xfb, 0x11, 0x43, 0x56, 0x02, 0x8a,
        0x0d, 0x03,
    ];
    const TEST_LEAF_DER: &[u8] = &[
        0x30, 0x82, 0x01, 0x8f, 0x30, 0x82, 0x01, 0x41, 0xa0, 0x03, 0x02, 0x01, 0x02, 0x02, 0x14,
        0x5a, 0x9a, 0xcd, 0x7c, 0xf3, 0xf6, 0x37, 0x81, 0xe7, 0xe1, 0x35, 0x99, 0x19, 0x81, 0x48,
        0x50, 0xb9, 0xaf, 0x13, 0x8a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x30, 0x18, 0x31,
        0x16, 0x30, 0x14, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x0d, 0x4b, 0x61, 0x6c, 0x65, 0x6d,
        0x20, 0x54, 0x65, 0x73, 0x74, 0x20, 0x43, 0x41, 0x30, 0x20, 0x17, 0x0d, 0x32, 0x36, 0x31,
        0x32, 0x30, 0x35, 0x32, 0x31, 0x31, 0x35, 0x34, 0x36, 0x5a, 0x18, 0x0f, 0x32, 0x31, 0x32,
        0x36, 0x31, 0x31, 0x31, 0x31, 0x32, 0x31, 0x31, 0x35, 0x34, 0x36, 0x5a, 0x30, 0x1d, 0x31,
        0x1b, 0x30, 0x19, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x12, 0x74, 0x65, 0x73, 0x74, 0x2e,
        0x6b, 0x61, 0x6c, 0x65, 0x6d, 0x2e, 0x69, 0x6e, 0x76, 0x61, 0x6c, 0x69, 0x64, 0x30, 0x2a,
        0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00, 0x01, 0x57, 0xc1, 0x71, 0xd6,
        0x05, 0x63, 0x23, 0xa6, 0x29, 0xe2, 0xdc, 0xe2, 0x3a, 0x0b, 0xce, 0xd3, 0x5b, 0xe3, 0xee,
        0x35, 0xce, 0xac, 0x13, 0x2d, 0xf5, 0x9c, 0x12, 0x6c, 0x7c, 0x86, 0xb8, 0xa3, 0x81, 0x95,
        0x30, 0x81, 0x92, 0x30, 0x0c, 0x06, 0x03, 0x55, 0x1d, 0x13, 0x01, 0x01, 0xff, 0x04, 0x02,
        0x30, 0x00, 0x30, 0x0e, 0x06, 0x03, 0x55, 0x1d, 0x0f, 0x01, 0x01, 0xff, 0x04, 0x04, 0x03,
        0x02, 0x07, 0x80, 0x30, 0x13, 0x06, 0x03, 0x55, 0x1d, 0x25, 0x04, 0x0c, 0x30, 0x0a, 0x06,
        0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01, 0x30, 0x1d, 0x06, 0x03, 0x55, 0x1d,
        0x11, 0x04, 0x16, 0x30, 0x14, 0x82, 0x12, 0x74, 0x65, 0x73, 0x74, 0x2e, 0x6b, 0x61, 0x6c,
        0x65, 0x6d, 0x2e, 0x69, 0x6e, 0x76, 0x61, 0x6c, 0x69, 0x64, 0x30, 0x1d, 0x06, 0x03, 0x55,
        0x1d, 0x0e, 0x04, 0x16, 0x04, 0x14, 0x1f, 0x3f, 0xce, 0x9e, 0x2d, 0xf0, 0x87, 0x1f, 0xf9,
        0xc2, 0x2d, 0x1e, 0xe0, 0x1f, 0xb6, 0x88, 0xd6, 0xb4, 0xbe, 0x67, 0x30, 0x1f, 0x06, 0x03,
        0x55, 0x1d, 0x23, 0x04, 0x18, 0x30, 0x16, 0x80, 0x14, 0x1b, 0x1e, 0x2f, 0x5c, 0x18, 0xe5,
        0x3c, 0x57, 0xd6, 0xad, 0x43, 0x15, 0xb4, 0x30, 0x8e, 0x6f, 0x85, 0x79, 0xeb, 0x1c, 0x30,
        0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x41, 0x00, 0x28, 0x06, 0x3c, 0x72, 0x84, 0xfb,
        0xcf, 0xe8, 0x3a, 0x04, 0xe3, 0x3c, 0x71, 0xc9, 0x23, 0x26, 0xb4, 0xef, 0x20, 0x42, 0x75,
        0x59, 0x24, 0x6a, 0xbe, 0x69, 0x41, 0x13, 0x66, 0x60, 0xe5, 0xa1, 0xe3, 0x00, 0x71, 0x22,
        0x57, 0xc2, 0x30, 0x28, 0xa5, 0xdb, 0x9c, 0xfe, 0x4c, 0x54, 0xf0, 0x5f, 0xde, 0xc2, 0x6c,
        0x96, 0x18, 0xbc, 0xe8, 0x60, 0x89, 0xcc, 0xc5, 0x11, 0x3c, 0x7d, 0xb3, 0x04,
    ];
    const TEST_KEY_DER: &[u8] = &[
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20, 0x87, 0x22, 0x68, 0xca, 0x10, 0x2b, 0xe1, 0x18, 0x88, 0xda, 0xf0, 0xdc, 0x3a, 0xd6,
        0xd7, 0xbf, 0xc2, 0x2b, 0x8e, 0xf9, 0x74, 0xde, 0x21, 0x95, 0xd8, 0xb8, 0xbe, 0xdc, 0xd8,
        0x26, 0x57, 0xf7,
    ];

    fn run_handshake(
        client_cfg: Arc<ClientConfig>,
        server_cfg: Arc<ServerConfig>,
    ) -> (ClientConnection, ServerConnection) {
        let name = ServerName::try_from("test.kalem.invalid").unwrap();
        let mut client = ClientConnection::new(client_cfg, name).unwrap();
        let mut server = ServerConnection::new(server_cfg).unwrap();
        let mut buf = Vec::new();
        while client.is_handshaking() || server.is_handshaking() {
            buf.clear();
            client.write_tls(&mut buf).unwrap();
            if !buf.is_empty() {
                server.read_tls(&mut &buf[..]).unwrap();
                server.process_new_packets().unwrap();
            }
            buf.clear();
            server.write_tls(&mut buf).unwrap();
            if !buf.is_empty() {
                client.read_tls(&mut &buf[..]).unwrap();
                client.process_new_packets().unwrap();
            }
        }
        client.writer().write_all(b"ping").unwrap();
        buf.clear();
        client.write_tls(&mut buf).unwrap();
        server.read_tls(&mut &buf[..]).unwrap();
        server.process_new_packets().unwrap();
        let mut msg = [0u8; 4];
        server.reader().read_exact(&mut msg).unwrap();
        assert_eq!(&msg, b"ping");
        (client, server)
    }

    fn test_client_config(provider: Arc<CryptoProvider>) -> Arc<ClientConfig> {
        let mut roots = RootCertStore::empty();
        roots
            .add(CertificateDer::from(TEST_CA_DER.to_vec()))
            .unwrap();
        Arc::new(
            ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        )
    }

    fn test_server_config(
        provider: Arc<CryptoProvider>,
        versions: &[&'static rustls::SupportedProtocolVersion],
    ) -> Arc<ServerConfig> {
        let cert = CertificateDer::from(TEST_LEAF_DER.to_vec());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(TEST_KEY_DER.to_vec()));
        Arc::new(
            ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(versions)
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert], key)
                .unwrap(),
        )
    }

    #[test]
    fn hybrid_kx_roundtrip_and_invalid_inputs() {
        let active = X25519MLKEM768.start().unwrap();
        assert_eq!(active.group(), NamedGroup::X25519MLKEM768);
        assert_eq!(active.pub_key().len(), MLKEM768_EK_LEN + X25519_LEN);
        assert_eq!(
            active.hybrid_component().map(|(g, k)| (g, k.len())),
            Some((NamedGroup::X25519, X25519_LEN))
        );

        let completed = X25519MLKEM768.start_and_complete(active.pub_key()).unwrap();
        assert_eq!(completed.pub_key.len(), MLKEM768_CT_LEN + X25519_LEN);
        let client_secret = ActiveKeyExchange::complete(active, &completed.pub_key).unwrap();
        assert_eq!(
            client_secret.secret_bytes().len(),
            MLKEM768_SS_LEN + X25519_LEN
        );
        assert_eq!(
            client_secret.secret_bytes(),
            completed.secret.secret_bytes()
        );

        assert!(X25519MLKEM768.start_and_complete(&[0u8; 32]).is_err());
        let bad_ek = vec![0xffu8; MLKEM768_EK_LEN + X25519_LEN];
        assert!(X25519MLKEM768.start_and_complete(&bad_ek).is_err());
        assert!(!X25519MLKEM768.usable_for_version(ProtocolVersion::TLSv1_2));
        assert!(X25519MLKEM768.usable_for_version(ProtocolVersion::TLSv1_3));

        let active2 = X25519MLKEM768.start().unwrap();
        assert!(ActiveKeyExchange::complete(active2, &[0u8; 32]).is_err());
    }

    #[test]
    fn tls_handshake_negotiates_x25519mlkem768_and_falls_back_cleanly() {
        let pq_provider = Arc::new(crypto_provider());
        let ring_provider = Arc::new(rustls::crypto::ring::default_provider());
        let client_cfg = test_client_config(pq_provider.clone());

        let pq_server = test_server_config(pq_provider, &[&rustls::version::TLS13]);
        let (c_pq, s_pq) = run_handshake(client_cfg.clone(), pq_server);
        assert_eq!(c_pq.protocol_version(), Some(ProtocolVersion::TLSv1_3));
        assert_eq!(
            c_pq.negotiated_key_exchange_group().map(|g| g.name()),
            Some(NamedGroup::X25519MLKEM768)
        );
        assert_eq!(
            s_pq.negotiated_key_exchange_group().map(|g| g.name()),
            Some(NamedGroup::X25519MLKEM768)
        );

        let classic_13 = test_server_config(ring_provider.clone(), &[&rustls::version::TLS13]);
        let (c_cl, _) = run_handshake(client_cfg.clone(), classic_13);
        assert_eq!(c_cl.protocol_version(), Some(ProtocolVersion::TLSv1_3));
        assert_eq!(
            c_cl.negotiated_key_exchange_group().map(|g| g.name()),
            Some(NamedGroup::X25519)
        );

        let classic_12 = test_server_config(ring_provider, &[&rustls::version::TLS12]);
        let (c_12, _) = run_handshake(client_cfg, classic_12);
        assert_eq!(c_12.protocol_version(), Some(ProtocolVersion::TLSv1_2));
        assert_eq!(
            c_12.negotiated_key_exchange_group().map(|g| g.name()),
            Some(NamedGroup::X25519)
        );
    }
}
