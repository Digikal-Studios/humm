//! Blocking HTTP clients that keep the rustls + ring + Mozilla roots path
//! used before reqwest 0.13.
//!
//! reqwest 0.13 defaults to aws-lc and the platform certificate verifier.
//! humm stays on ring and the compiled-in Mozilla roots so HTTPS trust does
//! not change with the crate bump.

use std::sync::OnceLock;

/// Ring provider with the key-exchange order rustls 0.23.47 used.
///
/// `ring::default_provider` is deprecated in 0.23.48 because ring has no
/// post-quantum groups. It is still the public constructor for the ring
/// provider. 0.23.48 also moved P-384 ahead of X25519; restore the previous
/// order so HTTPS handshakes keep the same preference.
#[allow(deprecated)]
fn ring_provider() -> rustls::crypto::CryptoProvider {
    let mut provider = rustls::crypto::ring::default_provider();
    provider.kx_groups = vec![
        rustls::crypto::ring::kx_group::X25519,
        rustls::crypto::ring::kx_group::SECP256R1,
        rustls::crypto::ring::kx_group::SECP384R1,
    ];
    provider
}

/// Installs the ring crypto provider once for this process.
///
/// reqwest `rustls-no-provider` panics at client construction if no provider
/// is installed. A second install is ignored.
pub fn install_tls() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let _ = ring_provider().install_default();
    });
}

fn mozilla_roots() -> Vec<reqwest::Certificate> {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .filter_map(|der| reqwest::Certificate::from_der(der.as_ref()).ok())
        .collect()
}

/// An async client builder with ring TLS and Mozilla roots only.
pub fn async_client_builder() -> reqwest::ClientBuilder {
    install_tls();
    reqwest::Client::builder().tls_certs_only(mozilla_roots())
}

/// A blocking client builder with ring TLS and Mozilla roots only.
pub fn blocking_client_builder() -> reqwest::blocking::ClientBuilder {
    install_tls();
    reqwest::blocking::Client::builder().tls_certs_only(mozilla_roots())
}

/// A blocking client with ring TLS and Mozilla roots only.
///
/// Retries the same Mozilla-roots builder. Never falls back to
/// [`reqwest::blocking::Client::new`], which in reqwest 0.13 uses the
/// platform certificate verifier.
pub fn blocking_client() -> reqwest::blocking::Client {
    loop {
        match blocking_client_builder().build() {
            Ok(client) => return client,
            Err(e) => {
                log::error!("failed to build an HTTP client with Mozilla roots ({e}); retrying");
            }
        }
    }
}
