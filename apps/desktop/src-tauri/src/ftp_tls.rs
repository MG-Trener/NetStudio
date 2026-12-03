//! TLS transport for the control channel and every protected passive data channel.
use super::fail;
use netstudio_core::ErrorDto;
use serde::{Deserialize, Serialize};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
};
use tokio_rustls::{
    client::TlsStream,
    rustls::{self, pki_types::ServerName, ClientConfig, RootCertStore},
    TlsConnector,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Plain,
    Explicit,
    Implicit,
}
impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Explicit => "explicit",
            Self::Implicit => "implicit",
        }
    }
    pub fn parse(value: &str) -> Result<Self, ErrorDto> {
        match value {
            "plain" => Ok(Self::Plain),
            "explicit" => Ok(Self::Explicit),
            "implicit" => Ok(Self::Implicit),
            _ => Err(ErrorDto::validation("Invalid FTP security mode")),
        }
    }
}
fn allowed_ip(ip: IpAddr) -> bool {
    !ip.is_unspecified()
        && !ip.is_multicast()
        && !matches!(ip,IpAddr::V4(v) if v.is_broadcast())
        && !matches!(ip,IpAddr::V6(v) if v.to_ipv4_mapped().is_some_and(|v|v.is_unspecified()||v.is_multicast()||v.is_broadcast()))
}
pub fn canonical_host(raw: &str) -> Result<String, ErrorDto> {
    if let Ok(ip) = raw.parse::<IpAddr>() {
        return if allowed_ip(ip) {
            Ok(ip.to_string())
        } else {
            Err(ErrorDto::validation("Invalid FTP IP address"))
        };
    }
    // ASCII DNS only; reject URLs, zone IDs, wildcard names, and ambiguous numeric strings.
    let name = raw.to_ascii_lowercase();
    if name.len() > 253
        || !name.contains('.')
        || name.ends_with('.')
        || !name.bytes().any(|b| b.is_ascii_alphabetic())
        || name.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(ErrorDto::validation(
            "Enter an IP address or fully qualified ASCII DNS hostname",
        ));
    }
    Ok(name)
}
pub async fn resolve(host: &str, port: u16) -> Result<SocketAddr, ErrorDto> {
    if port == 0 {
        return Err(ErrorDto::validation("Invalid FTP port"));
    }
    let host = canonical_host(host)?;
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    let mut answers = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| fail("FTP DNS lookup failed"))?;
    let mut chosen = None;
    for (i, address) in answers.by_ref().enumerate() {
        if i >= 16 || !allowed_ip(address.ip()) {
            return Err(fail(
                "FTP DNS returned unsupported addresses or too many results",
            ));
        }
        if chosen.is_none() {
            chosen = Some(address);
        }
    }
    chosen.ok_or_else(|| fail("FTP DNS returned no address"))
}

pub(super) enum Wire {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}
impl AsyncRead for Wire {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}
impl AsyncWrite for Wire {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_flush(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

pub(super) struct Security {
    connector: TlsConnector,
    name: ServerName<'static>,
    control_leaf: Option<Vec<u8>>,
}
impl Security {
    pub(super) fn new(host: &str) -> Result<Self, ErrorDto> {
        let name = ServerName::try_from(host.to_owned())
            .map_err(|_| ErrorDto::validation("Invalid TLS server identity"))?;
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(|_| fail("TLS configuration unavailable"))?
                .with_root_certificates(roots)
                .with_no_client_auth();
        Ok(Self {
            connector: TlsConnector::from(Arc::new(config)),
            name,
            control_leaf: None,
        })
    }
    async fn handshake(&self, socket: TcpStream) -> Result<TlsStream<TcpStream>, ErrorDto> {
        self.connector
            .connect(self.name.clone(), socket)
            .await
            .map_err(|_| ErrorDto {
                code: "ftp_tls",
                message: "FTPS TLS handshake or certificate validation failed",
                retryable: false,
            })
    }
    pub(super) async fn control(&mut self, socket: TcpStream) -> Result<Wire, ErrorDto> {
        let stream = self.handshake(socket).await?;
        let leaf = stream
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|certs| certs.first())
            .ok_or_else(|| fail("FTPS peer certificate missing"))?;
        self.control_leaf = Some(leaf.as_ref().to_vec());
        Ok(Wire::Tls(Box::new(stream)))
    }
    pub(super) async fn data(&self, socket: TcpStream) -> Result<Wire, ErrorDto> {
        let stream = self.handshake(socket).await?;
        let leaf = stream
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|certs| certs.first())
            .ok_or_else(|| fail("FTPS data peer certificate missing"))?;
        if self.control_leaf.as_deref() != Some(leaf.as_ref()) {
            return Err(ErrorDto {
                code: "ftp_tls",
                message: "FTPS data certificate differs from control certificate",
                retryable: false,
            });
        }
        Ok(Wire::Tls(Box::new(stream)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_and_mode_validation() {
        assert_eq!(
            canonical_host("FTP.Example.test").unwrap(),
            "ftp.example.test"
        );
        assert_eq!(canonical_host("2001:0db8::1").unwrap(), "2001:db8::1");
        for invalid in [
            "https://ftp.example.test",
            "ftp.example.test:21",
            "0.0.0.0",
            "224.1.2.3",
            "::ffff:0.0.0.0",
            "255.255.255.255",
            "a..test",
            "192.168.001.1",
            "*.example.test",
            "localhost",
        ] {
            assert!(canonical_host(invalid).is_err(), "{invalid}");
        }
        assert_eq!(Mode::parse("explicit").unwrap(), Mode::Explicit);
        assert!(Mode::parse("fallback").is_err());
    }
}
