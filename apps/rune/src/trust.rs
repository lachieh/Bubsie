//! Certificates a caregiver has chosen to trust, for home servers that can't
//! get one from a public authority.
//!
//! Every server gets the platform's normal checks first. When those fail, the
//! app reads the certificate in a handshake that carries no request, and asks.
//! A trusted address must then present that exact certificate, and prove it
//! holds its key, before anything is sent.
use std::{
    collections::BTreeMap,
    fmt, fs, io,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    time::Duration,
};

use sha2::{Digest, Sha256};
use ureq::{
    Agent, Error,
    unversioned::{
        resolver::DefaultResolver,
        transport::{
            Buffers, ConnectionDetails, Connector, DefaultConnector, Either, LazyBuffers,
            NextTimeout, TcpConnector, Transport, TransportAdapter,
        },
    },
};
use url::{Host, Url};

use crate::api::Untrusted;

const FILE: &str = "trusted-servers.json";

/// Address (`host:port`) to the certificate's SHA-256 fingerprint.
#[derive(Clone, Default)]
pub struct Trusted {
    file: PathBuf,
    pins: BTreeMap<String, String>,
}

impl Trusted {
    pub fn read(directory: &Path) -> Self {
        let file = directory.join(FILE);
        let pins = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { file, pins }
    }

    pub fn add(&mut self, server: &Untrusted) -> io::Result<()> {
        self.change(|pins| {
            pins.insert(server.address.clone(), server.fingerprint.clone());
        })
    }

    fn change(&mut self, edit: impl FnOnce(&mut BTreeMap<String, String>)) -> io::Result<()> {
        let mut pins = self.pins.clone();
        edit(&mut pins);
        let draft = self.file.with_extension("draft");
        fs::write(&draft, serde_json::to_vec(&pins)?)?;
        fs::rename(&draft, &self.file)?;
        self.pins = pins;
        Ok(())
    }

    pub fn agent(&self, config: ureq::config::Config) -> Agent {
        if self.pins.is_empty() {
            return config.new_agent();
        }
        let connector = Pinned {
            pins: self.pins.clone(),
            tcp: TcpConnector::default(),
            standard: DefaultConnector::default(),
        };
        Agent::with_parts(config, connector, DefaultResolver::default())
    }

    /// Explains a failed connection. `None` means its certificate isn't why.
    pub fn explain(&mut self, url: &Url, plain: &Agent, wait: Duration) -> Option<Untrusted> {
        let address = address(url)?;
        let fingerprint = presented(url, wait)?;
        let pinned = self.pins.get(&address);
        if pinned == Some(&fingerprint) {
            return None;
        }
        // This request carries no account data and gets every normal check.
        if plain.get(url.origin().ascii_serialization()).call().is_ok() {
            if pinned.is_some() {
                let _ = self.change(|pins| {
                    pins.remove(&address);
                });
            }
            return None;
        }
        Some(Untrusted {
            changed: pinned.is_some(),
            address,
            fingerprint,
        })
    }
}

/// Bubsie's own servers always have public certificates, so a bad one there
/// is an attack or a mistake and never a choice.
fn address(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    if url.scheme() != "https" || host == "bubsie.app" || host.ends_with(".bubsie.app") {
        return None;
    }
    Some(format!("{host}:{}", url.port_or_known_default()?))
}

/// Traffic to this device never crosses a network.
pub fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn fingerprint(der: &[u8]) -> String {
    let pairs: Vec<_> = Sha256::digest(der)
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    pairs.join(":")
}

fn presented(url: &Url, wait: Duration) -> Option<String> {
    let host = url.host_str()?;
    let port = url.port_or_known_default()?;
    let name = host.trim_start_matches('[').trim_end_matches(']');
    (name, port).to_socket_addrs().ok()?.find_map(|socket| {
        let stream = TcpStream::connect_timeout(&socket, wait).ok()?;
        stream.set_read_timeout(Some(wait)).ok()?;
        stream.set_write_timeout(Some(wait)).ok()?;
        let (_, certificate) = tls::unchecked(name, stream).ok()?;
        Some(fingerprint(&certificate))
    })
}

struct Pinned {
    pins: BTreeMap<String, String>,
    tcp: TcpConnector,
    standard: DefaultConnector,
}

impl fmt::Debug for Pinned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pinned").finish_non_exhaustive()
    }
}

impl Connector for Pinned {
    type Out = Either<Box<dyn Transport>, PinnedTransport>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<()>,
    ) -> Result<Option<Self::Out>, Error> {
        let pin = Url::parse(&details.uri.to_string())
            .ok()
            .and_then(|url| Some((self.pins.get(&address(&url)?)?, url)));
        let Some((pin, url)) = pin else {
            return Ok(self.standard.connect(details, chained)?.map(Either::A));
        };
        let Some(tcp) = self.tcp.connect(details, chained)? else {
            return Err(Error::ConnectionFailed);
        };
        let mut stream = TransportAdapter::new(tcp.boxed(), details.current_time.clone());
        stream.set_timeout(details.timeout);
        let name = url.host_str().unwrap_or_default();
        let name = name.trim_start_matches('[').trim_end_matches(']');
        let (stream, certificate) = tls::unchecked(name, stream)?;
        if fingerprint(&certificate) != *pin {
            return Err(Error::Tls("The server's certificate changed"));
        }
        Ok(Some(Either::B(PinnedTransport {
            buffers: LazyBuffers::new(
                details.config.input_buffer_size(),
                details.config.output_buffer_size(),
            ),
            stream,
        })))
    }
}

struct PinnedTransport {
    buffers: LazyBuffers,
    stream: tls::Stream<TransportAdapter>,
}

impl fmt::Debug for PinnedTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PinnedTransport").finish_non_exhaustive()
    }
}

impl Transport for PinnedTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        self.stream.get_mut().set_timeout(timeout);
        self.stream.write_all(&self.buffers.output()[..amount])?;
        // TLS libraries can hold back a failed write until the next call.
        self.stream.flush()?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        self.stream.get_mut().set_timeout(timeout);
        let amount = self.stream.read(self.buffers.input_append_buf())?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

/// `unchecked` completes a handshake with any certificate and returns it. The
/// server still proves it holds that certificate's key. Callers must compare
/// the certificate before sending anything.
#[cfg(target_vendor = "apple")]
mod tls {
    use std::io::{self, Read, Write};

    pub type Stream<S> = native_tls::TlsStream<S>;

    pub fn unchecked<S: Read + Write>(name: &str, stream: S) -> io::Result<(Stream<S>, Vec<u8>)> {
        let connector = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true)
            .build()
            .map_err(io::Error::other)?;
        let stream = connector
            .connect(name, stream)
            .map_err(|_| io::Error::other("TLS handshake failed"))?;
        let certificate = stream
            .peer_certificate()
            .and_then(|found| found.map(|found| found.to_der()).transpose())
            .map_err(io::Error::other)?
            .ok_or_else(|| io::Error::other("No certificate"))?;
        Ok((stream, certificate))
    }
}

#[cfg(not(target_vendor = "apple"))]
mod tls {
    use std::{
        io::{self, Read, Write},
        sync::Arc,
    };

    use rustls::{
        ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned,
        client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature},
        pki_types::{CertificateDer, ServerName, UnixTime},
    };

    pub type Stream<S> = StreamOwned<ClientConnection, S>;

    pub fn unchecked<S: Read + Write>(
        name: &str,
        mut stream: S,
    ) -> io::Result<(Stream<S>, Vec<u8>)> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
            .with_no_client_auth();
        let name = ServerName::try_from(name.to_owned()).map_err(io::Error::other)?;
        let mut connection =
            ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
        while connection.is_handshaking() {
            connection.complete_io(&mut stream)?;
        }
        let certificate = connection
            .peer_certificates()
            .and_then(|chain| chain.first())
            .ok_or_else(|| io::Error::other("No certificate"))?
            .to_vec();
        Ok((StreamOwned::new(connection, stream), certificate))
    }

    #[derive(Debug)]
    struct AnyCertificate(Arc<CryptoProvider>);

    impl ServerCertVerifier for AnyCertificate {
        fn verify_server_cert(
            &self,
            _: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: &ServerName<'_>,
            _: &[u8],
            _: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            Ok(ServerCertVerified::assertion())
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            certificate: &CertificateDer<'_>,
            signature: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            verify_tls12_signature(
                message,
                certificate,
                signature,
                &self.0.signature_verification_algorithms,
            )
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            certificate: &CertificateDer<'_>,
            signature: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            verify_tls13_signature(
                message,
                certificate,
                signature,
                &self.0.signature_verification_algorithms,
            )
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.0.signature_verification_algorithms.supported_schemes()
        }
    }
}

#[cfg(test)]
#[path = "trust_tests.rs"]
mod tests;
