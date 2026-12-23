//! The connection to the other mail server, always encrypted.

use std::sync::Arc;
use std::time::Duration;

use async_imap::error::Error as ImapError;
use async_imap::{Client, Session};
use ferropost_domain::mail_copy::{Problem, Security};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use super::{Failure, said};

pub type Imap = Session<TlsStream<TcpStream>>;

/// Where to sign in. The password is only ever in memory.
#[derive(Clone)]
pub struct Account {
    pub host: String,
    pub port: u16,
    pub security: Security,
    /// Goes on with a certificate that cannot be verified.
    pub any_certificate: bool,
    pub login: String,
    pub password: String,
}

/// The longest wait for an answer.
const ANSWER: Duration = Duration::from_secs(120);
const CONNECT: Duration = Duration::from_secs(30);

/// Waits for an answer of the server, but not forever.
pub async fn answer<T, E: Into<ImapError>>(
    work: impl Future<Output = Result<T, E>>,
) -> Result<T, ImapError> {
    match tokio::time::timeout(ANSWER, work).await {
        Ok(done) => done.map_err(Into::into),
        Err(_) => Err(ImapError::Io(std::io::ErrorKind::TimedOut.into())),
    }
}

/// Signs in.
pub async fn connect(account: &Account) -> Result<Imap, Failure> {
    let unreachable = |err: std::io::Error| Failure::new(Problem::Unreachable, err);
    let tcp = tokio::time::timeout(
        CONNECT,
        TcpStream::connect((account.host.as_str(), account.port)),
    )
    .await
    .map_err(|_| unreachable(std::io::ErrorKind::TimedOut.into()))?
    .map_err(unreachable)?;

    let client = match account.security {
        Security::Tls => {
            let mut client = Client::new(encrypt(account, tcp).await?);
            greeting(&mut client).await?;
            client
        }
        Security::StartTls => {
            let mut plain = Client::new(tcp);
            greeting(&mut plain).await?;
            answer(plain.run_command_and_check_ok("STARTTLS", None))
                .await
                .map_err(|err| Failure::new(Problem::Unreachable, err))?;
            // What came before the encryption is dropped with `plain`.
            Client::new(encrypt(account, plain.into_inner()).await?)
        }
    };
    let signing_in = client.login(&account.login, &account.password);
    match tokio::time::timeout(ANSWER, signing_in).await {
        Ok(Ok(session)) => Ok(session),
        Ok(Err((ImapError::No(text) | ImapError::Bad(text), _))) => {
            Err(Failure::new(Problem::Login, said(&text)))
        }
        Ok(Err((err, _))) => Err(Failure::new(Problem::Unreachable, err)),
        Err(_) => Err(unreachable(std::io::ErrorKind::TimedOut.into())),
    }
}

async fn greeting<T>(client: &mut Client<T>) -> Result<(), Failure>
where
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + std::fmt::Debug + Send,
{
    match answer(client.read_response()).await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(Failure::new(
            Problem::Unreachable,
            ImapError::ConnectionLost,
        )),
        Err(err) => Err(Failure::new(Problem::Unreachable, err)),
    }
}

async fn encrypt(account: &Account, tcp: TcpStream) -> Result<TlsStream<TcpStream>, Failure> {
    let name = ServerName::try_from(account.host.clone())
        .map_err(|err| Failure::new(Problem::Unreachable, err))?;
    let config = tls(account.any_certificate).map_err(|err| Failure::new(Problem::Other, err))?;
    let connecting = TlsConnector::from(Arc::new(config)).connect(name, tcp);
    let err = match tokio::time::timeout(CONNECT, connecting).await {
        Ok(Ok(stream)) => return Ok(stream),
        Ok(Err(err)) => err,
        Err(_) => std::io::ErrorKind::TimedOut.into(),
    };
    let refused = err
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<rustls::Error>())
        .is_some_and(|inner| matches!(inner, rustls::Error::InvalidCertificate(_)));
    let problem = if refused {
        Problem::Certificate
    } else {
        Problem::Unreachable
    };
    Err(Failure::new(problem, err))
}

fn tls(any_certificate: bool) -> Result<ClientConfig, rustls::Error> {
    let provider = Arc::new(crate::certs::crypto_provider());
    let builder = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?;
    Ok(if any_certificate {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
            .with_no_client_auth()
    } else {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        builder.with_root_certificates(roots).with_no_client_auth()
    })
}

/// Takes every certificate, for old servers with one they made themselves;
/// an administrator allows it for one copy.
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
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
