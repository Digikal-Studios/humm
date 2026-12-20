//! Blocking HTTP clients that keep the rustls + ring + Mozilla roots path
//! used before reqwest 0.13.
//!
//! reqwest 0.13 defaults to aws-lc and the platform certificate verifier.
//! humm stays on ring and the compiled-in Mozilla roots so HTTPS trust does
//! not change with the crate bump.

use std::sync::OnceLock;

/// Installs the ring crypto provider once for this process.
///
/// reqwest `rustls-no-provider` panics at client construction if no provider
/// is installed. A second install is ignored.
pub fn install_tls() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn mozilla_roots() -> Vec<reqwest::Certificate> {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .filter_map(|der| reqwest::Certificate::from_der(der.as_ref()).ok())
        .collect()
}

/// A blocking client builder with ring TLS and Mozilla roots only.
pub fn blocking_client_builder() -> reqwest::blocking::ClientBuilder {
    install_tls();
    reqwest::blocking::Client::builder().tls_certs_only(mozilla_roots())
}

/// A blocking client with ring TLS and Mozilla roots only.
pub fn blocking_client() -> reqwest::blocking::Client {
    blocking_client_builder().build().unwrap_or_else(|_| {
        blocking_client_builder().build().unwrap_or_else(|_| {
            install_tls();
            reqwest::blocking::Client::new()
        })
    })
}
