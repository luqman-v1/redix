use crate::config::connection::ConnectionConfig;
use redis::{ClientTlsConfig, TlsCertificates};
use std::fs;
use std::future::Future;

/// TLS is on when the form toggle (`use_ssl`) is set or a saved `ssl`
/// block exists. The URL builder and most clients already use this rule;
/// standalone used to check `use_ssl` alone, so an `ssl`-only config
/// built a `rediss://` URL but connected in plaintext.
pub fn tls_mode(config: &ConnectionConfig) -> Option<redis::TlsMode> {
    if !config.use_ssl && config.ssl.is_none() {
        return None;
    }
    let skip_verify = config.ssl.as_ref().is_some_and(|ssl| ssl.skip_verify);
    Some(if skip_verify {
        redis::TlsMode::Insecure
    } else {
        redis::TlsMode::Secure
    })
}

pub fn use_tls(config: &ConnectionConfig) -> bool {
    tls_mode(config).is_some()
}

/// TLS identity override for connections made directly to the configured
/// host. The `redis` crate always derives the rustls `ServerName` from the
/// dial hostname, so a CNAME or SSH-tunnel entrypoint whose certificate only
/// covers a canonical name needs this override. Cluster nodes discovered via
/// CLUSTER SLOTS use their reported names and must not use it.
pub fn tls_server_name(config: &ConnectionConfig) -> Option<String> {
    config
        .ssl
        .as_ref()
        .and_then(|ssl| ssl.server_name.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// Native roots are loaded from the OS store once per process. The SNI
/// override path builds a rustls config per connection, and a cluster
/// connect opens several, so re-reading the store each time added up.
fn native_roots() -> rustls::RootCertStore {
    static ROOTS: std::sync::LazyLock<rustls::RootCertStore> = std::sync::LazyLock::new(|| {
        let mut roots = rustls::RootCertStore::empty();
        if let Ok(certs) = rustls_native_certs::load_native_certs() {
            for cert in certs {
                let _ = roots.add(cert);
            }
        }
        roots
    });
    ROOTS.clone()
}

pub fn build_rustls_config(
    config: &ConnectionConfig,
) -> Result<std::sync::Arc<rustls::ClientConfig>, String> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};

    let ssl = config.ssl.as_ref();
    let mut roots = rustls::RootCertStore::empty();
    match ssl.and_then(|s| s.ca_cert.as_deref()) {
        Some(ca_path) => {
            let pem = fs::read(ca_path).map_err(|e| format!("Failed to read CA cert: {}", e))?;
            let mut reader = std::io::BufReader::new(pem.as_slice());
            for cert in rustls_pemfile::certs(&mut reader) {
                let cert = cert.map_err(|e| format!("Failed to parse CA cert: {}", e))?;
                roots
                    .add(CertificateDer::from(cert.into_owned()))
                    .map_err(|e| format!("Failed to add CA cert: {}", e))?;
            }
        }
        None => roots = native_roots(),
    }

    let builder = rustls::ClientConfig::builder().with_root_certificates(roots);
    let builder = match (
        ssl.and_then(|s| s.client_cert.as_deref()),
        ssl.and_then(|s| s.client_key.as_deref()),
    ) {
        (Some(cert_path), Some(key_path)) => {
            let cert_pem =
                fs::read(cert_path).map_err(|e| format!("Failed to read client cert: {}", e))?;
            let key_pem =
                fs::read(key_path).map_err(|e| format!("Failed to read client key: {}", e))?;
            let certs: Vec<CertificateDer<'static>> =
                rustls_pemfile::certs(&mut std::io::BufReader::new(cert_pem.as_slice()))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("Failed to parse client cert: {}", e))?
                    .into_iter()
                    .map(CertificateDer::from)
                    .collect();
            let key: PrivateKeyDer<'static> =
                rustls_pemfile::private_key(&mut std::io::BufReader::new(key_pem.as_slice()))
                    .map_err(|e| format!("Failed to parse client key: {}", e))?
                    .ok_or_else(|| "client key must be PEM format".to_string())?;
            builder
                .with_client_auth_cert(certs, key)
                .map_err(|e| format!("Failed to build TLS client config: {}", e))?
        }
        _ => builder.with_no_client_auth(),
    };

    let mut rustls_config = builder;
    if matches!(tls_mode(config), Some(redis::TlsMode::Insecure)) {
        rustls_config.enable_sni = false;
        rustls_config
            .dangerous()
            .set_certificate_verifier(std::sync::Arc::new(NoCertificateVerification {
                supported: rustls::crypto::ring::default_provider()
                    .signature_verification_algorithms,
            }));
    }
    Ok(std::sync::Arc::new(rustls_config))
}

struct NoCertificateVerification {
    supported: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl rustls::client::danger::ServerCertVerifier for NoCertificateVerification {
    fn verify_server_cert(
        &self,
        _end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &rustls::pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &rustls::pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.supported.supported_schemes()
    }
}

impl std::fmt::Debug for NoCertificateVerification {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoCertificateVerification").finish()
    }
}

/// Connect a multiplexed connection to `config.host:port`, verifying TLS
/// against `server_name` (or the dial host when empty). The caller keeps
/// the returned driver future alive (spawn it); the connection is dropped
/// when the driver ends.
pub async fn connect_multiplexed_with_server_name(
    config: &ConnectionConfig,
    server_name: &str,
) -> Result<
    (
        redis::aio::MultiplexedConnection,
        impl Future<Output = ()> + Send + 'static,
    ),
    String,
> {
    use tokio::io::AsyncWriteExt;

    let tcp = tokio::net::TcpStream::connect((config.host.as_str(), config.port))
        .await
        .map_err(|e| format!("TCP connection failed: {}", e))?;
    let connector = tokio_rustls::TlsConnector::from(build_rustls_config(config)?);
    let server_name = rustls::pki_types::ServerName::try_from(server_name.to_string())
        .map_err(|e| format!("invalid TLS server name: {}", e))?;
    let mut tls_stream = connector
        .connect(server_name, tcp)
        .await
        .map_err(|e| format!("TLS handshake failed: {}", e))?;
    tls_stream
        .flush()
        .await
        .map_err(|e| format!("TLS handshake failed: {}", e))?;

    let redis_info = redis::RedisConnectionInfo {
        db: i64::from(config.db),
        username: config.username.clone(),
        password: config.password.clone(),
        protocol: redis::ProtocolVersion::RESP2,
    };
    let (conn, driver) = redis::aio::MultiplexedConnection::new(&redis_info, tls_stream)
        .await
        .map_err(|e| format!("Redis handshake failed: {}", e))?;
    Ok((conn, driver))
}

/// PubSub counterpart of [`connect_multiplexed_with_server_name`]. The
/// `redis` crate spawns the PubSub driver itself, so no driver future is
/// returned.
pub async fn connect_pubsub_with_server_name(
    config: &ConnectionConfig,
    server_name: &str,
) -> Result<redis::aio::PubSub, String> {
    let tcp = tokio::net::TcpStream::connect((config.host.as_str(), config.port))
        .await
        .map_err(|e| format!("TCP connection failed: {}", e))?;
    let connector = tokio_rustls::TlsConnector::from(build_rustls_config(config)?);
    let server_name = rustls::pki_types::ServerName::try_from(server_name.to_string())
        .map_err(|e| format!("invalid TLS server name: {}", e))?;
    let tls_stream = connector
        .connect(server_name, tcp)
        .await
        .map_err(|e| format!("TLS handshake failed: {}", e))?;

    let redis_info = redis::RedisConnectionInfo {
        db: i64::from(config.db),
        username: config.username.clone(),
        password: config.password.clone(),
        protocol: redis::ProtocolVersion::RESP2,
    };
    redis::aio::PubSub::new(&redis_info, tls_stream)
        .await
        .map_err(|e| format!("Redis handshake failed: {}", e))
}

pub fn build_tls_certificates(config: &ConnectionConfig) -> Result<TlsCertificates, String> {
    let ssl = match &config.ssl {
        Some(s) => s,
        None => {
            return Ok(TlsCertificates {
                client_tls: None,
                root_cert: None,
            })
        }
    };

    let root_cert = if let Some(ca_path) = &ssl.ca_cert {
        Some(fs::read(ca_path).map_err(|e| format!("Failed to read CA cert: {}", e))?)
    } else {
        None
    };

    let client_tls = if let (Some(cert_path), Some(key_path)) = (&ssl.client_cert, &ssl.client_key)
    {
        let client_cert =
            fs::read(cert_path).map_err(|e| format!("Failed to read client cert: {}", e))?;
        let client_key =
            fs::read(key_path).map_err(|e| format!("Failed to read client key: {}", e))?;
        Some(ClientTlsConfig {
            client_cert,
            client_key,
        })
    } else {
        None
    };

    Ok(TlsCertificates {
        client_tls,
        root_cert,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConnectionConfig;

    fn tls_config(use_ssl: bool, skip_verify: bool, with_ssl_block: bool) -> ConnectionConfig {
        let mut config = ConnectionConfig::new("t", "127.0.0.1", 6379);
        config.use_ssl = use_ssl;
        if with_ssl_block {
            config.ssl = Some(crate::config::SslConfig {
                skip_verify,
                ..Default::default()
            });
        }
        config
    }

    #[test]
    fn plain_config_has_no_tls() {
        let config = tls_config(false, false, false);
        assert!(tls_mode(&config).is_none());
        assert!(!use_tls(&config));
    }

    #[test]
    fn toggle_only_is_secure() {
        let config = tls_config(true, false, false);
        assert!(matches!(tls_mode(&config), Some(redis::TlsMode::Secure)));
        assert!(use_tls(&config));
    }

    #[test]
    fn ssl_block_only_is_secure() {
        // Saved configs can carry `ssl` without the toggle; the URL
        // builder already treats them as TLS, so mode must agree.
        let config = tls_config(false, false, true);
        assert!(matches!(tls_mode(&config), Some(redis::TlsMode::Secure)));
        assert!(use_tls(&config));
    }

    #[test]
    fn skip_verify_is_insecure() {
        let config = tls_config(true, true, true);
        assert!(matches!(tls_mode(&config), Some(redis::TlsMode::Insecure)));
        assert!(use_tls(&config));
    }

    #[test]
    fn server_name_override_is_trimmed() {
        let mut config = tls_config(true, false, true);
        config.ssl.as_mut().unwrap().server_name =
            Some("  clustercfg.example.cache.amazonaws.com  ".to_string());
        assert_eq!(
            tls_server_name(&config).as_deref(),
            Some("clustercfg.example.cache.amazonaws.com")
        );
    }

    #[test]
    fn blank_server_name_is_no_override() {
        let mut config = tls_config(true, false, true);
        config.ssl.as_mut().unwrap().server_name = Some("   ".to_string());
        assert!(tls_server_name(&config).is_none());
        let plain = tls_config(true, false, false);
        assert!(tls_server_name(&plain).is_none());
    }
}
