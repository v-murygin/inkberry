//! The connection to a device at home with a certificate that it has made itself. `ureq` can only check
//! a certificate against the authorities or not at all, so the handshake with such a device is here.

use std::fmt;
use std::io::{Read, Write};
use std::sync::Arc;

use inkberry_core::home::is_home;
use inkberry_core::settings::Fingerprint;
use ring::digest::{SHA256, digest};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, OtherError,
    SignatureScheme, StreamOwned,
};
use ureq::Error;
use ureq::unversioned::transport::time::{Duration, Instant};
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, Transport,
    TransportAdapter,
};

use super::{Reach, Site, Where, crypto, own_for, where_is};

/// A device whose certificate no authority has signed and nobody has agreed to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stranger {
    pub site: Site,
    pub fingerprint: Fingerprint,
}

/// Goes before the connector of `ureq`, which leaves alone what is encrypted already and encrypts all
/// the rest.
#[derive(Debug)]
pub(super) struct Device {
    /// The one certificate of the asked site that a person has agreed to.
    pub trusted: Option<Fingerprint>,
    pub reach: Reach,
}

/// Whether a certificate without an authority can count there. In the internet anybody could be on the
/// way with one. The places alone do not tell: whoever answers for the names in a network can lead one
/// of the internet to a device of their own. No authority vouches for a host that `is_home`.
pub fn may_trust(host: &str, places: &[Where], reach: Reach) -> bool {
    let is_near = |place: &Where| match place {
        Where::Home => true,
        Where::Here => reach == Reach::ThisComputerToo,
        Where::Nowhere | Where::Internet => false,
    };
    is_home(host) && !places.is_empty() && places.iter().all(is_near)
}

impl<In: Transport> Connector<In> for Device {
    type Out = Either<In, Encrypted>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, Error> {
        let Some(transport) = chained else {
            return Ok(None);
        };
        let host = details.uri.host().unwrap_or_default();
        let places = details.addrs.iter();
        let places = places.map(|address| where_is(address.ip(), own_for(*address)));
        if !details.needs_tls() || !may_trust(host, &places.collect::<Vec<_>>(), self.reach) {
            return Ok(Some(Either::A(transport)));
        }
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let host = ServerName::try_from(host.to_owned());
        let host = host.map_err(|_| Error::Tls("not the name of a host"))?;
        let mut conn = ClientConnection::new(Arc::new(config(self.trusted)?), host)?;
        let mut sock = TransportAdapter::new(transport.boxed(), details.current_time.clone());
        sock.set_timeout(left(details));
        conn.complete_io(&mut sock)?;
        let config = details.config;
        Ok(Some(Either::B(Encrypted {
            buffers: LazyBuffers::new(config.input_buffer_size(), config.output_buffer_size()),
            stream: StreamOwned { conn, sock },
        })))
    }
}

/// What the way to the device has left of the time.
fn left(details: &ConnectionDetails) -> NextTimeout {
    let mut timeout = details.timeout;
    if let (Duration::Exact(after), Instant::Exact(begun)) = (timeout.after, details.now) {
        timeout.after = Duration::Exact(after.saturating_sub(begun.elapsed()));
    }
    timeout
}

fn config(trusted: Option<Fingerprint>) -> Result<ClientConfig, rustls::Error> {
    let crypto = crypto();
    let verifier = Verifier {
        trusted,
        algorithms: crypto.signature_verification_algorithms,
    };
    let config = ClientConfig::builder_with_provider(Arc::new(crypto));
    let config = config.with_safe_default_protocol_versions()?.dangerous();
    let config = config.with_custom_certificate_verifier(Arc::new(verifier));
    Ok(config.with_no_client_auth())
}

/// Takes this one certificate, whatever names and dates are in it: a person has compared it. The device
/// still has to sign with the key of it.
#[derive(Debug)]
struct Verifier {
    trusted: Option<Fingerprint>,
    algorithms: WebPkiSupportedAlgorithms,
}

/// Ends a handshake, before anything else is sent.
#[derive(Debug)]
pub(super) struct Unknown(pub Fingerprint);

impl fmt::Display for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "nobody has agreed to its certificate, SHA-256 {}",
            self.0
        )
    }
}

impl std::error::Error for Unknown {}

/// If it is such a certificate that is in the way.
pub(super) fn unknown(error: &Error) -> Option<&Unknown> {
    let Error::Io(error) = error else {
        return None;
    };
    match error.get_ref()?.downcast_ref()? {
        rustls::Error::InvalidCertificate(CertificateError::Other(OtherError(error))) => {
            error.downcast_ref()
        }
        _ => None,
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer,
        _: &[CertificateDer],
        _: &ServerName,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let hash = digest(&SHA256, certificate);
        let fingerprint = Fingerprint(hash.as_ref().try_into().expect("SHA-256 has 32 bytes"));
        if self.trusted == Some(fingerprint) {
            return Ok(ServerCertVerified::assertion());
        }
        // With one that cannot be read no signature can be checked, so nobody need agree to it.
        ParsedCertificate::try_from(certificate)?;
        let unknown = CertificateError::Other(OtherError(Arc::new(Unknown(fingerprint))));
        Err(unknown.into())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, certificate, signature, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, certificate, signature, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// After the handshake.
pub(super) struct Encrypted {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl fmt::Debug for Encrypted {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Encrypted").finish_non_exhaustive()
    }
}

impl Transport for Encrypted {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        self.stream.sock.set_timeout(timeout);
        self.stream.write_all(&self.buffers.output()[..amount])?;
        // Writing alone does not say that the other side has gone.
        self.stream.flush()?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        self.stream.sock.set_timeout(timeout);
        let amount = self.stream.read(self.buffers.input_append_buf())?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.sock.get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}
