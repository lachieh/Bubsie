//! Talks to real TLS servers with certificates made by `openssl req -x509`,
//! the way people make them at home: for another name, and marked as a CA.
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
    sync::{Arc, Mutex},
    thread,
};

use super::*;

const WAIT: Duration = Duration::from_secs(5);

struct Home {
    directory: tempfile::TempDir,
}

struct Running {
    url: Url,
    fingerprint: String,
    /// Request lines that reached the server after a handshake.
    seen: Arc<Mutex<Vec<String>>>,
}

fn config() -> ureq::config::Config {
    Agent::config_builder()
        .timeout_global(Some(WAIT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
}

impl Home {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().unwrap(),
        }
    }

    fn trusted(&self) -> Trusted {
        Trusted::read(self.directory.path())
    }

    // `openssl s_server -www` answers any GET with 200 over the given port.
    fn serve(&self, name: &str) -> Running {
        let file = |kind: &str| self.directory.path().join(format!("{name}.{kind}"));
        let made = Command::new("openssl")
            .args([
                "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
            ])
            .args(["-subj", "/CN=somewhere-else"])
            .arg("-keyout")
            .arg(file("key"))
            .arg("-out")
            .arg(file("crt"))
            .output()
            .expect("openssl is installed");
        assert!(made.status.success());
        let printed = Command::new("openssl")
            .args(["x509", "-noout", "-fingerprint", "-sha256", "-in"])
            .arg(file("crt"))
            .output()
            .unwrap();
        let printed = String::from_utf8(printed.stdout).unwrap();
        let fingerprint = printed.trim().split('=').nth(1).unwrap().to_owned();

        let seen = Arc::new(Mutex::new(Vec::new()));
        let front = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("https://{}/", front.local_addr().unwrap())).unwrap();
        let identity = (file("crt"), file("key"));
        let log = seen.clone();
        thread::spawn(move || {
            for client in front.incoming().flatten() {
                let (certificate, key) = identity.clone();
                let log = log.clone();
                thread::spawn(move || server::answer(client, &certificate, &key, &log));
            }
        });
        Running {
            url,
            fingerprint,
            seen,
        }
    }
}

mod server {
    use super::*;

    pub fn answer(
        client: TcpStream,
        certificate: &Path,
        key: &Path,
        log: &Mutex<Vec<String>>,
    ) -> Option<()> {
        let mut stream = BufReader::new(accept(client, certificate, key)?);
        let mut line = String::new();
        stream.read_line(&mut line).ok()?;
        if line.is_empty() {
            return None;
        }
        log.lock().unwrap().push(line.trim().to_owned());
        let mut header = String::new();
        while stream.read_line(&mut header).ok()? > 2 {
            header.clear();
        }
        stream
            .get_mut()
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .ok()?;
        stream.get_mut().flush().ok()
    }

    #[cfg(not(target_vendor = "apple"))]
    fn accept(client: TcpStream, certificate: &Path, key: &Path) -> Option<impl Read + Write> {
        use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .ok()?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from_pem_file(certificate).ok()?],
                PrivateKeyDer::from_pem_file(key).ok()?,
            )
            .ok()?;
        let connection = rustls::ServerConnection::new(Arc::new(config)).ok()?;
        Some(rustls::StreamOwned::new(connection, client))
    }

    #[cfg(target_vendor = "apple")]
    fn accept(client: TcpStream, certificate: &Path, key: &Path) -> Option<impl Read + Write> {
        let bundle = certificate.with_extension("p12");
        if !bundle.exists() {
            Command::new("/usr/bin/openssl")
                .args(["pkcs12", "-export", "-passout", "pass:test", "-in"])
                .arg(certificate)
                .arg("-inkey")
                .arg(key)
                .arg("-out")
                .arg(&bundle)
                .output()
                .ok()?;
        }
        let identity = native_tls::Identity::from_pkcs12(&fs::read(&bundle).ok()?, "test").ok()?;
        native_tls::TlsAcceptor::new(identity)
            .ok()?
            .accept(client)
            .ok()
    }
}

fn get(agent: &Agent, url: &Url) -> bool {
    agent.get(url.as_str()).call().is_ok()
}

#[test]
fn a_home_certificate_is_refused_until_trusted_and_then_remembered() {
    let home = Home::new();
    let server = home.serve("home");
    let mut trusted = home.trusted();
    assert!(!get(&trusted.agent(config()), &server.url));

    let found = trusted
        .explain(&server.url, &config().new_agent(), WAIT)
        .unwrap();
    assert_eq!(found.fingerprint, server.fingerprint);
    assert!(!found.changed);
    assert!(server.seen.lock().unwrap().is_empty(), "nothing sent yet");

    trusted.add(&found).unwrap();
    assert!(get(&trusted.agent(config()), &server.url));
    assert!(get(&home.trusted().agent(config()), &server.url));
    assert_eq!(server.seen.lock().unwrap().len(), 2);
}

#[test]
fn another_certificate_at_a_trusted_address_receives_nothing() {
    let home = Home::new();
    let server = home.serve("home");
    let mut trusted = home.trusted();
    trusted
        .add(&Untrusted {
            address: address(&server.url).unwrap(),
            fingerprint: "00".into(),
            changed: false,
        })
        .unwrap();
    assert!(!get(&trusted.agent(config()), &server.url));
    assert!(server.seen.lock().unwrap().is_empty());

    let found = trusted
        .explain(&server.url, &config().new_agent(), WAIT)
        .unwrap();
    assert!(found.changed);
    assert_eq!(found.fingerprint, server.fingerprint);
}

#[test]
fn trusting_one_server_says_nothing_about_another() {
    let home = Home::new();
    let (first, second) = (home.serve("first"), home.serve("second"));
    let mut trusted = home.trusted();
    let found = trusted
        .explain(&first.url, &config().new_agent(), WAIT)
        .unwrap();
    trusted.add(&found).unwrap();
    let agent = trusted.agent(config());
    assert!(get(&agent, &first.url));
    assert!(!get(&agent, &second.url));
    assert!(second.seen.lock().unwrap().is_empty());
}

#[test]
fn a_stopped_server_or_a_plain_one_is_not_a_certificate_problem() {
    let home = Home::new();
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let stopped = Url::parse(&format!("https://{}/", free.local_addr().unwrap())).unwrap();
    drop(free);
    let mut trusted = home.trusted();
    let plain = config().new_agent();
    assert_eq!(trusted.explain(&stopped, &plain, WAIT), None);
}

#[test]
fn bubsies_own_servers_never_offer_an_exception() {
    for (url, expected) in [
        ("https://bubsie.app/", None),
        ("https://api.bubsie.app/graphql", None),
        ("https://review.bubsie.app/", None),
        ("http://home.test/", None),
        ("https://home.test/", Some("home.test:443")),
        ("https://notbubsie.app:8443/", Some("notbubsie.app:8443")),
        ("https://192.168.1.5:3000/", Some("192.168.1.5:3000")),
    ] {
        assert_eq!(address(&Url::parse(url).unwrap()).as_deref(), expected);
    }
}
