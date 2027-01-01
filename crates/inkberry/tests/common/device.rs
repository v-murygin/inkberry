//! A device at home that has made its own certificate, for tests.

use std::io::{BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use ::ring::digest::{SHA256, digest};
use ::ring::rand::SystemRandom;
use ::ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use inkberry_core::settings::Fingerprint;
use rustls::crypto::ring::{self, sign::any_ecdsa_type};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{ALL_VERSIONS, ServerConfig, ServerConnection, StreamOwned, SupportedProtocolVersion};

use super::server::{read_head, reply};

/// A certificate and the key that the device signs with.
#[derive(Clone, Debug)]
pub struct Identity {
    certificate: Vec<u8>,
    key: Vec<u8>,
}

impl Identity {
    pub fn new() -> Identity {
        Identity::until(b"400101000000Z")
    }

    /// The last day that stands in the certificate.
    pub fn until(end: &[u8]) -> Identity {
        let (random, kind) = (SystemRandom::new(), &ECDSA_P256_SHA256_ASN1_SIGNING);
        let key = EcdsaKeyPair::generate_pkcs8(kind, &random).unwrap();
        let key = key.as_ref().to_vec();
        let pair = EcdsaKeyPair::from_pkcs8(kind, &key, &random).unwrap();

        let ecdsa = [0x06, 7, 0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1];
        let p256 = [0x06, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 3, 1, 7];
        let ecdsa_with_sha256 = [0x06, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 3, 2];
        let common_name = [0x06, 3, 0x55, 4, 3];
        let sign = der(0x30, &[&ecdsa_with_sha256]);
        let name = der(0x30, &[&common_name, &der(0x0c, &[b"device"])]);
        let name = der(0x30, &[&der(0x31, &[&name])]);
        let times = [b"200101000000Z", end].map(|time| der(0x17, &[time]));
        let kind = der(0x30, &[&ecdsa, &p256]);
        let public = der(0x03, &[&[0], pair.public_key().as_ref()]);
        let content = der(
            0x30,
            &[
                &[0xa0, 3, 2, 1, 2], // version 3
                &[2, 1, 1],          // its number
                &sign,
                &name,
                &der(0x30, &[&times[0], &times[1]]),
                &name,
                &der(0x30, &[&kind, &public]),
            ],
        );
        let signature = pair.sign(&random, &content).unwrap();
        let signature = der(0x03, &[&[0], signature.as_ref()]);
        Identity {
            certificate: der(0x30, &[&content, &sign, &signature]),
            key,
        }
    }

    /// Shows the certificate of `other`, whose key it does not have.
    pub fn with_the_certificate_of(self, other: &Identity) -> Identity {
        Identity {
            certificate: other.certificate.clone(),
            ..self
        }
    }

    pub fn fingerprint(&self) -> Fingerprint {
        let hash = digest(&SHA256, &self.certificate);
        Fingerprint(hash.as_ref().try_into().unwrap())
    }
}

/// One value of a certificate: its type, its length and what is in it.
fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let content = parts.concat();
    let length = content.len();
    let mut value = vec![tag];
    match length {
        0..0x80 => value.push(length as u8),
        0x80..0x100 => value.extend([0x81, length as u8]),
        _ => value.extend([0x82, (length >> 8) as u8, length as u8]),
    }
    value.extend(content);
    value
}

pub struct Device {
    pub url: String,
    /// `host:port`.
    pub site: String,
    /// Can become another one.
    pub identity: Arc<Mutex<Identity>>,
    /// Can become another one too.
    pub reply: Arc<Mutex<Vec<u8>>>,
    /// The head of every request that has come through a handshake.
    pub heard: Arc<Mutex<Vec<String>>>,
}

#[derive(Debug)]
struct Always(Arc<CertifiedKey>);

impl ResolvesServerCert for Always {
    fn resolve(&self, _: ClientHello) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

/// Answers every request with this JSON.
pub fn device(json: &'static str) -> Device {
    device_with(json, ALL_VERSIONS)
}

/// The same, and speaks only these versions of TLS.
#[expect(deprecated, reason = "the program uses the same")]
pub fn device_with(
    json: &'static str,
    versions: &'static [&'static SupportedProtocolVersion],
) -> Device {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = listener.local_addr().unwrap().to_string();
    let device = Device {
        url: format!("https://{site}"),
        site,
        identity: Arc::new(Mutex::new(Identity::new())),
        reply: Arc::new(Mutex::new(reply(
            "200 OK\r\nContent-Type: application/json",
            json,
        ))),
        heard: Arc::default(),
    };
    let (identity, heard) = (device.identity.clone(), device.heard.clone());
    let answer = device.reply.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let its = identity.lock().unwrap().clone();
            let key = any_ecdsa_type(&PrivatePkcs8KeyDer::from(its.key).into()).unwrap();
            let key = CertifiedKey::new(vec![CertificateDer::from(its.certificate)], key);
            let config = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
                .with_protocol_versions(versions)
                .unwrap()
                .with_no_client_auth()
                .with_cert_resolver(Arc::new(Always(Arc::new(key))));
            let mut connection = ServerConnection::new(Arc::new(config)).unwrap();
            let mut stream = stream.unwrap();
            if connection.complete_io(&mut stream).is_err() {
                continue;
            }
            let mut stream = StreamOwned::new(connection, stream);
            let head = read_head(&mut BufReader::new(&mut stream));
            heard.lock().unwrap().push(head);
            // The other side may have gone.
            let _ = stream.write_all(&answer.lock().unwrap());
            stream.conn.send_close_notify();
            let _ = stream.flush();
        }
    });
    device
}
