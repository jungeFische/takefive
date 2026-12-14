//! HTTPS for the local interface (Phase 13), off unless `[http] tls_cert`
//! and `tls_key` name a certificate and its key (PEM).
//!
//! The certificate is for names in the home network's own DNS (`[http]
//! hosts`), fetched and renewed on the device by a separate service.
//! `localhost`, `.local` names and IP addresses have no certificate and stay
//! with HTTP (`api`).
//!
//! The files are checked once a minute. A new certificate is taken for new
//! connections without a restart; one that does not load (half written,
//! wrong key) leaves the one in use in place. From 14 days before the end of
//! its validity the core warns once a day: renewal should have happened 30
//! days before.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use log::{info, warn};
use rustls::client::verify_server_name;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::server::{ClientHello, ParsedCertificate, ResolvesServerCert};
use rustls::sign::CertifiedKey;

/// How often the files are checked.
const CHECK_EVERY: Duration = Duration::from_secs(60);
/// Warn this long before the certificate ends.
const WARN_BEFORE: u64 = 14 * 86_400;
/// At most one warning about the end of validity in this time.
const WARN_EVERY: u64 = 86_400;

/// The certificate in use and where it comes from.
#[derive(Debug)]
pub struct Tls {
    cert: PathBuf,
    key: PathBuf,
    /// The names from `[http] hosts`, lower case, without a trailing dot.
    hosts: Vec<String>,
    current: RwLock<Option<Loaded>>,
    /// Modification times of the files at the last attempt to load them
    /// (inner `None`: a file was missing), so that a broken or missing file
    /// is reported once, not every minute. `None`: no attempt yet.
    tried: Mutex<Option<Option<Stamp>>>,
    /// When the end of validity was last warned about.
    warned: Mutex<u64>,
}

type Stamp = (SystemTime, SystemTime);

#[derive(Debug)]
struct Loaded {
    key: Arc<CertifiedKey>,
    /// The configured names the certificate covers.
    names: Vec<String>,
    /// End of validity, seconds since the epoch.
    not_after: u64,
}

impl Tls {
    pub fn new(cert: &str, key: &str, hosts: &[String]) -> Arc<Self> {
        Arc::new(Tls {
            cert: cert.into(),
            key: key.into(),
            hosts: hosts.iter().map(|h| normalize(h)).collect(),
            current: RwLock::default(),
            tried: Mutex::default(),
            warned: Mutex::default(),
        })
    }

    /// The rustls configuration: HTTP/1.1, the certificate from here.
    pub fn server_config(self: &Arc<Self>) -> rustls::ServerConfig {
        let mut config = rustls::ServerConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .expect("ring supports the default protocol versions")
            .with_no_client_auth()
            .with_cert_resolver(self.clone());
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        config
    }

    /// True if a valid certificate covers `host` (a `Host` header, port
    /// allowed): then requests for it belong on HTTPS.
    pub fn covers(&self, host: &str) -> bool {
        let host = normalize(crate::api::strip_port(host));
        let now = now();
        let current = self.current.read().unwrap_or_else(|e| e.into_inner());
        current
            .as_ref()
            .is_some_and(|l| now < l.not_after && l.names.contains(&host))
    }

    /// Checks the files every minute, forever.
    pub async fn watch(self: Arc<Self>) {
        let mut tick = tokio::time::interval(CHECK_EVERY);
        loop {
            tick.tick().await;
            self.reload();
            self.warn_if_ending(now());
        }
    }

    /// Loads the files if they changed since the last attempt.
    pub fn reload(&self) {
        let stamp = stamp(&self.cert).zip(stamp(&self.key));
        let first = {
            let mut tried = self.tried.lock().unwrap_or_else(|e| e.into_inner());
            if *tried == Some(stamp) {
                return;
            }
            tried.replace(stamp).is_none()
        };
        if stamp.is_none() {
            let (cert, key) = (self.cert.display(), self.key.display());
            if first {
                info!("https: waiting for {cert} and {key}");
            } else {
                warn!("https: {cert} or {key} is gone; keeping what was loaded");
            }
            return;
        }
        match load(&self.cert, &self.key, &self.hosts) {
            Ok(loaded) => {
                let days = loaded.not_after.saturating_sub(now()) / 86_400;
                if loaded.names.is_empty() {
                    warn!(
                        "https: {} covers none of [http] hosts; HTTPS answers, but nothing is redirected to it",
                        self.cert.display()
                    );
                } else {
                    info!(
                        "https: certificate for {}, valid for {days} more days",
                        loaded.names.join(", ")
                    );
                }
                *self.current.write().unwrap_or_else(|e| e.into_inner()) = Some(loaded);
            }
            Err(e) => {
                let keep = if self.current.read().map(|c| c.is_some()).unwrap_or(true) {
                    "; keeping the certificate in use"
                } else {
                    ""
                };
                warn!("https: {e}{keep}");
            }
        }
    }

    /// Warns once a day from 14 days before the end of validity.
    fn warn_if_ending(&self, now: u64) {
        let Some(not_after) = self
            .current
            .read()
            .ok()
            .and_then(|c| c.as_ref().map(|l| l.not_after))
        else {
            return;
        };
        if now + WARN_BEFORE < not_after {
            return;
        }
        let mut warned = self.warned.lock().unwrap_or_else(|e| e.into_inner());
        if *warned != 0 && now < *warned + WARN_EVERY {
            return;
        }
        *warned = now;
        if now >= not_after {
            warn!(
                "https: the certificate has expired; HTTP is used for every name until it is renewed"
            );
        } else {
            let days = (not_after - now) / 86_400;
            warn!("https: the certificate ends in {days} days and has not been renewed");
        }
    }
}

impl ResolvesServerCert for Tls {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let current = self.current.read().ok()?;
        current.as_ref().map(|l| l.key.clone())
    }
}

/// ring: C and assembly without a system library, builds in the container.
/// rustls deprecates it since 0.23.48 for lacking post-quantum key exchange,
/// which guards recorded traffic against decryption in years to come; for
/// the controls of a player in the home network that is not worth aws-lc-rs,
/// a much larger C library and a larger core.
#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn normalize(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

fn stamp(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Reads certificate chain and key, checks that they belong together and
/// which of `hosts` the certificate covers.
fn load(cert: &Path, key: &Path, hosts: &[String]) -> Result<Loaded, String> {
    let chain = CertificateDer::pem_file_iter(cert)
        .and_then(|certs| certs.collect::<Result<Vec<_>, _>>())
        .map_err(|e| format!("cannot read {}: {}", cert.display(), pem_error(e)))?;
    if chain.is_empty() {
        return Err(format!("no certificate in {}", cert.display()));
    }
    let private = PrivateKeyDer::from_pem_file(key)
        .map_err(|e| format!("cannot read {}: {}", key.display(), pem_error(e)))?;
    let certified = CertifiedKey::from_der(chain, private, &provider())
        .map_err(|e| format!("{} and {}: {e}", cert.display(), key.display()))?;
    let end = &certified.cert[0];
    let parsed = ParsedCertificate::try_from(end)
        .map_err(|e| format!("cannot parse {}: {e}", cert.display()))?;
    let names = hosts
        .iter()
        .filter(|h| {
            ServerName::try_from(h.as_str())
                .is_ok_and(|name| verify_server_name(&parsed, &name).is_ok())
        })
        .cloned()
        .collect();
    let not_after = not_after(end.as_ref())
        .ok_or_else(|| format!("cannot read the validity of {}", cert.display()))?;
    Ok(Loaded {
        key: Arc::new(certified),
        names,
        not_after,
    })
}

/// A PEM error in words; the library shows a missing END line as bytes.
fn pem_error(e: rustls::pki_types::pem::Error) -> String {
    use rustls::pki_types::pem::Error;
    match e {
        Error::MissingSectionEnd { .. } => "incomplete, the END line is missing".into(),
        Error::NoItemsFound => "no PEM item of the expected kind".into(),
        other => other.to_string(),
    }
}

/// One DER element: tag, contents and what follows.
fn der(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = input.split_first()?;
    let (&first, mut rest) = rest.split_first()?;
    let len = if first < 0x80 {
        usize::from(first)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 4 || rest.len() < n {
            return None;
        }
        let (bytes, after) = rest.split_at(n);
        rest = after;
        bytes.iter().fold(0, |len, &b| len << 8 | usize::from(b))
    };
    (rest.len() >= len).then(|| {
        let (contents, rest) = rest.split_at(len);
        (tag, contents, rest)
    })
}

/// The end of a certificate's validity, as seconds since the epoch. rustls
/// does not expose it; the path through the certificate is short:
/// Certificate → TBSCertificate → (version, serial, signature algorithm,
/// issuer) → Validity → notAfter.
fn not_after(cert: &[u8]) -> Option<u64> {
    const SEQUENCE: u8 = 0x30;
    let Some((SEQUENCE, cert, _)) = der(cert) else {
        return None;
    };
    let Some((SEQUENCE, mut tbs, _)) = der(cert) else {
        return None;
    };
    if tbs.first() == Some(&0xa0) {
        tbs = der(tbs)?.2;
    }
    for _ in 0..3 {
        tbs = der(tbs)?.2;
    }
    let Some((SEQUENCE, validity, _)) = der(tbs) else {
        return None;
    };
    let (_, _, rest) = der(validity)?;
    let (tag, time, _) = der(rest)?;
    asn1_time(tag, time)
}

/// UTCTime (`YYMMDDhhmmssZ`) or GeneralizedTime (`YYYYMMDDhhmmssZ`), as
/// certificates use them, to seconds since the epoch.
fn asn1_time(tag: u8, time: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(time).ok()?.strip_suffix('Z')?;
    let (year, rest) = match tag {
        0x17 => {
            let yy: i64 = text.get(..2)?.parse().ok()?;
            (if yy < 50 { 2000 + yy } else { 1900 + yy }, text.get(2..)?)
        }
        0x18 => (text.get(..4)?.parse().ok()?, text.get(4..)?),
        _ => return None,
    };
    if rest.len() != 10 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let field = |i: usize| rest[i..i + 2].parse::<i64>().unwrap_or(0);
    let days = days_from_civil(year, field(0), field(2));
    u64::try_from(days * 86_400 + field(4) * 3_600 + field(6) * 60 + field(8)).ok()
}

/// Days since 1970-01-01 for a date in the proleptic Gregorian calendar
/// (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A self-signed certificate for `names`, valid until `until`
    /// (year, month, day), and its key, both PEM.
    pub fn certificate(names: &[&str], until: (i32, u8, u8)) -> (String, String) {
        let mut params =
            rcgen::CertificateParams::new(names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
                .unwrap();
        params.not_after = rcgen::date_time_ymd(until.0, until.1, until.2);
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = params.self_signed(&key).unwrap();
        (cert.pem(), key.serialize_pem())
    }

    pub fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tf-tls-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn hosts() -> Vec<String> {
        vec!["t1000.example.org".into(), "other.example.org".into()]
    }

    #[test]
    fn dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(asn1_time(0x17, b"270301120000Z"), Some(1_803_902_400));
        assert_eq!(asn1_time(0x18, b"20510101000000Z"), Some(2_556_144_000));
        assert_eq!(asn1_time(0x17, b"990101000000Z"), Some(915_148_800));
        assert_eq!(asn1_time(0x17, b"2703011200Z"), None);
        assert_eq!(asn1_time(0x04, b"270301120000Z"), None);
        assert_eq!(der(&[0x30, 0x82, 0x01]), None);
    }

    #[test]
    fn loads_a_certificate_and_finds_its_names() {
        let dir = temp_dir("load");
        let (cert, key) = certificate(&["t1000.example.org"], (2031, 5, 17));
        std::fs::write(dir.join("cert.pem"), cert).unwrap();
        std::fs::write(dir.join("key.pem"), key).unwrap();
        let loaded = load(&dir.join("cert.pem"), &dir.join("key.pem"), &hosts()).unwrap();
        assert_eq!(loaded.names, ["t1000.example.org"]);
        assert_eq!(
            loaded.not_after,
            u64::try_from(days_from_civil(2031, 5, 17) * 86_400).unwrap()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_foreign_key_or_a_broken_file_is_refused() {
        let dir = temp_dir("refuse");
        let (cert, _) = certificate(&["t1000.example.org"], (2031, 5, 17));
        let (_, other_key) = certificate(&["t1000.example.org"], (2031, 5, 17));
        std::fs::write(dir.join("cert.pem"), &cert).unwrap();
        std::fs::write(dir.join("key.pem"), other_key).unwrap();
        let mismatch = load(&dir.join("cert.pem"), &dir.join("key.pem"), &hosts());
        assert!(mismatch.is_err(), "{mismatch:?}");
        std::fs::write(dir.join("cert.pem"), &cert[..cert.len() / 2]).unwrap();
        let half = load(&dir.join("cert.pem"), &dir.join("key.pem"), &hosts()).unwrap_err();
        assert!(
            half.ends_with("incomplete, the END line is missing"),
            "{half}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_certificate_replaces_the_old_but_a_broken_one_does_not() {
        let dir = temp_dir("reload");
        let (cert_path, key_path) = (dir.join("cert.pem"), dir.join("key.pem"));
        let tls = Tls::new(
            cert_path.to_str().unwrap(),
            key_path.to_str().unwrap(),
            &hosts(),
        );
        // No files yet: nothing is covered.
        tls.reload();
        assert!(!tls.covers("t1000.example.org"));

        let (cert, key) = certificate(&["t1000.example.org"], (2031, 5, 17));
        std::fs::write(&cert_path, cert).unwrap();
        std::fs::write(&key_path, key).unwrap();
        tls.reload();
        assert!(tls.covers("T1000.example.org.:443"));
        assert!(!tls.covers("other.example.org"));
        assert!(!tls.covers("t1000.local"));

        // Half a file, as while it is being written: the old one stays.
        std::fs::write(&cert_path, "-----BEGIN CERTIFICATE-----\nAAAA").unwrap();
        bump(&cert_path);
        tls.reload();
        assert!(tls.covers("t1000.example.org"));

        // A new pair for the other name takes over.
        let (cert, key) = certificate(&["other.example.org"], (2031, 5, 17));
        std::fs::write(&cert_path, cert).unwrap();
        std::fs::write(&key_path, key).unwrap();
        bump(&cert_path);
        tls.reload();
        assert!(tls.covers("other.example.org"));
        assert!(!tls.covers("t1000.example.org"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_expired_certificate_covers_nothing() {
        let dir = temp_dir("expired");
        let (cert, key) = certificate(&["t1000.example.org"], (2020, 1, 1));
        std::fs::write(dir.join("cert.pem"), cert).unwrap();
        std::fs::write(dir.join("key.pem"), key).unwrap();
        let tls = Tls::new(
            dir.join("cert.pem").to_str().unwrap(),
            dir.join("key.pem").to_str().unwrap(),
            &hosts(),
        );
        tls.reload();
        assert!(tls.current.read().unwrap().is_some());
        assert!(!tls.covers("t1000.example.org"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_end_of_validity_is_warned_about_once_a_day() {
        let dir = temp_dir("warn");
        let (cert, key) = certificate(&["t1000.example.org"], (2031, 5, 17));
        std::fs::write(dir.join("cert.pem"), cert).unwrap();
        std::fs::write(dir.join("key.pem"), key).unwrap();
        let tls = Tls::new(
            dir.join("cert.pem").to_str().unwrap(),
            dir.join("key.pem").to_str().unwrap(),
            &hosts(),
        );
        tls.reload();
        let end = u64::try_from(days_from_civil(2031, 5, 17) * 86_400).unwrap();
        let warned = || *tls.warned.lock().unwrap();
        // Far from the end: quiet.
        tls.warn_if_ending(end - 30 * 86_400);
        assert_eq!(warned(), 0);
        // Within 14 days: once, then again a day later.
        let t = end - 10 * 86_400;
        tls.warn_if_ending(t);
        assert_eq!(warned(), t);
        tls.warn_if_ending(t + 3_600);
        assert_eq!(warned(), t);
        tls.warn_if_ending(t + 86_400);
        assert_eq!(warned(), t + 86_400);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Moves the modification time on, so that a rewrite within the same
    /// clock tick counts as a change.
    fn bump(path: &Path) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static LATER: AtomicU64 = AtomicU64::new(10);
        let later = SystemTime::now() + Duration::from_secs(LATER.fetch_add(10, Ordering::Relaxed));
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(later)
            .unwrap();
    }
}
