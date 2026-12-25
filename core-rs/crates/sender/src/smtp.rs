//! Building and submitting messages to the local Postfix.
//!
//! Headers go through lettre, which encodes them and rejects line breaks,
//! so a display name containing a newline cannot inject headers; every
//! message gets a plain-text part next to the HTML, since spam filters
//! penalise HTML-only mail; and the session upgrades to TLS when Postfix
//! offers it, so mailbox passwords are not sent in clear text inside the
//! Docker network.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use ferropost_domain::clock;
use ferropost_domain::relay::{self, Encryption};
use ferropost_domain::send_api::Attachment;
use lettre::message::header::{HeaderName, HeaderValue};
use lettre::message::{Attachment as Part, Mailbox, MultiPart};
use lettre::transport::smtp::PoolConfig;
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{AsyncSmtpConnection, Tls, TlsParameters};
use lettre::transport::smtp::commands::{Data, Mail, Rcpt};
use lettre::transport::smtp::extension::{ClientId, MailBodyParameter, MailParameter};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

/// A message ready to send.
#[derive(Debug, Clone, Default)]
pub struct Outgoing {
    pub from_email: String,
    /// Display name; defaults to the address's local part.
    pub from_name: Option<String>,
    pub to: Vec<String>,
    pub subject: String,
    pub html: String,
    /// Extra headers such as `List-Unsubscribe`.
    pub headers: Vec<(String, String)>,
    pub message_id: String,
    pub attachments: Arc<[Attachment]>,
}

/// `<unix-millis.32-hex@sender-domain>`.
pub fn message_id(from_email: &str) -> String {
    use rand::Rng;
    let mut random = [0u8; 16];
    rand::rng().fill_bytes(&mut random);
    let hex: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let domain = from_email.split_once('@').map_or("ferropost", |(_, d)| d);
    format!("<{}.{hex}@{domain}>", clock::now_millis())
}

/// Builds the MIME message.
pub fn build(mail: &Outgoing) -> Result<Message> {
    let name = mail
        .from_name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| {
            mail.from_email
                .split('@')
                .next()
                .unwrap_or_default()
                .to_owned()
        });
    let from = Mailbox::new(
        Some(name),
        mail.from_email.parse().context("invalid sender address")?,
    );
    let mut builder = Message::builder()
        .from(from)
        .subject(&mail.subject)
        .message_id(Some(mail.message_id.clone()))
        .date_now()
        .raw_header(HeaderValue::new(
            HeaderName::new_from_ascii_str("X-Mailer"),
            "Ferropost".to_owned(),
        ));
    if mail.to.is_empty() {
        bail!("no recipients");
    }
    for to in &mail.to {
        builder = builder.to(to
            .parse()
            .with_context(|| format!("invalid recipient {to:?}"))?);
    }
    for (name, value) in &mail.headers {
        if value.contains(['\r', '\n'])
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            bail!("refusing unsafe header {name:?}");
        }
        let name = HeaderName::new_from_ascii(name.clone()).context("invalid header name")?;
        builder = builder.raw_header(HeaderValue::new(name, value.clone()));
    }
    let text = MultiPart::alternative_plain_html(html_to_text(&mail.html), mail.html.clone());
    if mail.attachments.is_empty() {
        return Ok(builder.multipart(text)?);
    }
    let mut parts = MultiPart::mixed().multipart(text);
    for file in mail.attachments.iter() {
        let content_type = file
            .content_type
            .parse()
            .with_context(|| format!("invalid type of attachment {:?}", file.filename))?;
        parts = parts
            .singlepart(Part::new(file.filename.clone()).body(file.data.clone(), content_type));
    }
    Ok(builder.multipart(parts)?)
}

/// A plain-text rendering of the HTML for the `text/plain` part.
pub fn html_to_text(html: &str) -> String {
    use std::sync::LazyLock;
    static HIDDEN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<(style|script|head)[^>]*>.*?</(style|script|head)>")
            .expect("pattern")
    });
    static LINK: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(?is)<a\s[^>]*href\s*=\s*"([^"]+)"[^>]*>(.*?)</a>"#).expect("pattern")
    });
    static BREAK: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)<br\s*/?>|</(p|div|tr|h[1-6]|li|table)>").expect("pattern")
    });
    static TAG: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"<[^>]*>").expect("pattern"));

    let text = HIDDEN.replace_all(html, "");
    let text = LINK.replace_all(&text, |c: &regex::Captures| {
        let label = TAG.replace_all(&c[2], "").trim().to_owned();
        if label.is_empty() || label == c[1].trim() {
            c[1].to_owned()
        } else {
            format!("{label} ({})", &c[1])
        }
    });
    let text = BREAK.replace_all(&text, "\n");
    let text = TAG.replace_all(&text, "");
    let text = text
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let mut out = Vec::new();
    for line in text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
    {
        if !(line.is_empty() && out.last().is_some_and(String::is_empty)) {
            out.push(line);
        }
    }
    out.join("\n").trim().to_owned()
}

/// Credentials for a mailbox: a Dovecot hash and the reversible
/// hex-of-base64 copy the core logs in with.
///
/// Older installs wrote MD5-CRYPT, Dovecot's configured default scheme,
/// which is weak. New hashes are SHA512-CRYPT with
/// Dovecot's `{SCHEME}` prefix, which overrides the default, so both kinds
/// keep working side by side.
pub fn mailbox_credentials(password: &str) -> Result<(String, String)> {
    let hash = pwhash::sha512_crypt::hash(password).context("sha512-crypt")?;
    Ok((
        format!("{{SHA512-CRYPT}}{hash}"),
        encode_mailbox_password(password),
    ))
}

/// The reversible copy stored in `password_encode`.
pub fn encode_mailbox_password(password: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .encode(password)
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A random 16-character password.
pub fn random_password() -> String {
    use rand::RngExt;
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::rng();
    (0..16)
        .map(|_| char::from(CHARS[rng.random_range(0..CHARS.len())]))
        .collect()
}

/// Mailbox passwords are stored as hex of base64 of the password, so the
/// core can log in as the mailbox (not a hash; see the README).
pub fn decode_mailbox_password(encoded: &str) -> Result<String> {
    use base64::Engine;
    let raw = (0..encoded.len())
        .step_by(2)
        .map(|i| {
            encoded
                .get(i..i + 2)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        })
        .collect::<Option<Vec<u8>>>()
        .context("password is not hex")?;
    let plain = base64::engine::general_purpose::STANDARD
        .decode(raw)
        .context("password is not base64")?;
    String::from_utf8(plain).context("password is not UTF-8")
}

/// Where and as whom to submit.
#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

/// The internal host name never matches Postfix's certificate; TLS here
/// protects the password on the Docker network only.
fn internal_tls(host: &str) -> Result<TlsParameters> {
    Ok(TlsParameters::builder(host.to_owned())
        .dangerous_accept_invalid_certs(true)
        .dangerous_accept_invalid_hostnames(true)
        .build_rustls()?)
}

/// A pooled SMTP connection to Postfix for one sender mailbox.
#[derive(Clone)]
pub struct Mailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
}

impl Mailer {
    pub fn new(config: &SmtpConfig) -> Result<Self> {
        let tls = internal_tls(&config.host)?;
        let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host)
            .port(config.port)
            .tls(Tls::Opportunistic(tls))
            .credentials(Credentials::new(
                config.username.clone(),
                config.password.clone(),
            ))
            .authentication(vec![Mechanism::Plain, Mechanism::Login])
            .timeout(Some(Duration::from_secs(60)))
            .pool_config(PoolConfig::new().max_size(2))
            .build();
        Ok(Self { transport })
    }

    /// A mailer for an outside server (the blacklist alert sender). TLS is
    /// required and the certificate verified: implicit TLS on port 465 or 2465,
    /// STARTTLS elsewhere. Only a server on a loopback address is spoken to
    /// in clear, as the password then never leaves the machine.
    pub fn external(config: &SmtpConfig) -> Result<Self> {
        let host = config.host.trim();
        let loopback = host.eq_ignore_ascii_case("localhost")
            || host
                .trim_start_matches('[')
                .trim_end_matches(']')
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback());
        let tls = if loopback {
            Tls::None
        } else {
            let params = TlsParameters::builder(host.to_owned()).build_rustls()?;
            if relay::implicit_tls(config.port) {
                Tls::Wrapper(params)
            } else {
                Tls::Required(params)
            }
        };
        let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)
            .port(config.port)
            .tls(tls)
            .credentials(Credentials::new(
                config.username.clone(),
                config.password.clone(),
            ))
            .authentication(vec![Mechanism::Plain, Mechanism::Login])
            .timeout(Some(Duration::from_secs(20)))
            .pool_config(PoolConfig::new().max_size(1))
            .build();
        Ok(Self { transport })
    }

    /// Connects and logs in without sending anything.
    pub async fn test_connection(&self) -> Result<()> {
        if !self.transport.test_connection().await? {
            bail!("the server did not answer");
        }
        Ok(())
    }

    pub async fn send(&self, mail: &Outgoing) -> Result<()> {
        let message = build(mail)?;
        self.transport
            .send(message)
            .await
            .context("SMTP submission failed")?;
        Ok(())
    }
}

/// Why a message of a send queue was not submitted.
#[derive(Debug)]
pub enum SubmitError {
    /// The server cannot be reached or closed the session before it had
    /// the message: every message would fail, and sending again is safe.
    Unreachable(anyhow::Error),
    /// The server refused this message or login for now; sending again is
    /// safe.
    Temporary(anyhow::Error),
    /// Refused for good, or the answer to the message itself was lost: it
    /// may have been accepted, so it must not be sent again.
    Final(anyhow::Error),
}

impl SubmitError {
    pub fn error(&self) -> &anyhow::Error {
        match self {
            Self::Unreachable(e) | Self::Temporary(e) | Self::Final(e) => e,
        }
    }
}

/// Submits a send queue's messages as one mailbox over a few reused
/// sessions. Unlike [`Mailer`] it knows how far a failed submission got,
/// which decides whether it may be repeated.
#[derive(Clone)]
pub struct Submitter(Arc<Sessions>);

struct Sessions {
    config: SmtpConfig,
    tls: TlsParameters,
    /// Sessions kept open between messages.
    keep: usize,
    idle: Mutex<Vec<(AsyncSmtpConnection, Instant)>>,
}

/// A session idle for longer is not reused.
const SESSION_IDLE: Duration = Duration::from_secs(60);
/// Time to get from a session to the start of the message.
const STEP_TIMEOUT: Duration = Duration::from_secs(60);
/// Time to transfer a message and have it accepted, filters included.
const DATA_TIMEOUT: Duration = Duration::from_secs(180);

impl Submitter {
    pub fn new(config: SmtpConfig, connections: usize) -> Result<Self> {
        Ok(Self(Arc::new(Sessions {
            tls: internal_tls(&config.host)?,
            config,
            keep: connections.max(1),
            idle: Mutex::default(),
        })))
    }

    /// Whether the server takes the login, without sending anything.
    pub async fn check(&self) -> Result<(), SubmitError> {
        let conn = before_message(self.0.open()).await?;
        self.0.park(conn);
        Ok(())
    }

    pub async fn submit(&self, mail: &Outgoing) -> Result<(), SubmitError> {
        let message = build(mail).map_err(SubmitError::Final)?;
        let body = message.formatted();
        let mut conn = before_message(self.0.open()).await?;
        let envelope = async {
            let mut options = Vec::new();
            if !body.is_ascii() {
                options.push(MailParameter::Body(MailBodyParameter::EightBitMime));
            }
            let from = message.envelope().from().cloned();
            conn.command(Mail::new(from, options)).await?;
            for to in message.envelope().to() {
                conn.command(Rcpt::new(to.clone(), Vec::new())).await?;
            }
            conn.command(Data).await?;
            Ok::<(), StepError>(())
        };
        match before_message(envelope).await {
            Ok(()) => {}
            Err(SubmitError::Unreachable(err)) => return Err(SubmitError::Unreachable(err)),
            Err(err) => {
                // Refused in an orderly way: say goodbye.
                let _ = tokio::time::timeout(Duration::from_secs(5), conn.quit()).await;
                return Err(err);
            }
        }
        match tokio::time::timeout(DATA_TIMEOUT, conn.message(&body)).await {
            Ok(Ok(_)) => {
                self.0.park(conn);
                Ok(())
            }
            // A 4xx answer means the message was not accepted.
            Ok(Err(err)) if err.is_transient() => Err(SubmitError::Temporary(submission(err))),
            Ok(Err(err)) => Err(SubmitError::Final(submission(err))),
            Err(_) => Err(SubmitError::Final(anyhow::anyhow!(
                "SMTP submission failed: no answer to the message"
            ))),
        }
    }
}

fn submission(err: lettre::transport::smtp::Error) -> anyhow::Error {
    anyhow::Error::new(err).context("SMTP submission failed")
}

/// Runs the steps before the message is transferred, when nothing can have
/// been accepted yet.
async fn before_message<T>(
    steps: impl Future<Output = Result<T, StepError>>,
) -> Result<T, SubmitError> {
    match tokio::time::timeout(STEP_TIMEOUT, steps).await {
        Ok(Ok(done)) => Ok(done),
        Ok(Err(StepError::Login(err))) => Err(SubmitError::Temporary(submission(err))),
        Ok(Err(StepError::Smtp(err))) if err.is_permanent() => {
            Err(SubmitError::Final(submission(err)))
        }
        Ok(Err(StepError::Smtp(err))) if err.is_transient() => {
            Err(SubmitError::Temporary(submission(err)))
        }
        Ok(Err(StepError::Connect(err) | StepError::Smtp(err))) => {
            Err(SubmitError::Unreachable(submission(err)))
        }
        Err(_) => Err(SubmitError::Unreachable(anyhow::anyhow!(
            "SMTP submission failed: timed out"
        ))),
    }
}

/// Which step before the message failed.
enum StepError {
    /// No usable session; this says nothing about the message.
    Connect(lettre::transport::smtp::Error),
    /// The login was refused, which may be the password or a login server
    /// that is restarting.
    Login(lettre::transport::smtp::Error),
    Smtp(lettre::transport::smtp::Error),
}

impl From<lettre::transport::smtp::Error> for StepError {
    fn from(err: lettre::transport::smtp::Error) -> Self {
        Self::Smtp(err)
    }
}

impl Sessions {
    /// An idle session that still answers, or a new one, logged in.
    async fn open(&self) -> Result<AsyncSmtpConnection, StepError> {
        while let Some((mut conn, since)) = self.take() {
            if since.elapsed() < SESSION_IDLE && conn.test_connected().await {
                return Ok(conn);
            }
            conn.abort().await;
        }
        let hello = ClientId::default();
        let mut conn = AsyncSmtpConnection::connect_tokio1(
            (self.config.host.as_str(), self.config.port),
            Some(STEP_TIMEOUT),
            &hello,
            None,
            None,
        )
        .await
        .map_err(StepError::Connect)?;
        if conn.can_starttls() {
            conn.starttls(self.tls.clone(), &hello)
                .await
                .map_err(StepError::Connect)?;
        }
        let login = Credentials::new(self.config.username.clone(), self.config.password.clone());
        match conn
            .auth(&[Mechanism::Plain, Mechanism::Login], &login)
            .await
        {
            Ok(_) => Ok(conn),
            Err(err) => {
                let refused = err.is_permanent() || err.is_client();
                conn.abort().await;
                Err(if refused {
                    StepError::Login(err)
                } else {
                    StepError::Connect(err)
                })
            }
        }
    }

    fn take(&self) -> Option<(AsyncSmtpConnection, Instant)> {
        self.idle.lock().unwrap_or_else(|e| e.into_inner()).pop()
    }

    fn park(&self, conn: AsyncSmtpConnection) {
        let mut idle = self.idle.lock().unwrap_or_else(|e| e.into_inner());
        if idle.len() < self.keep {
            idle.push((conn, Instant::now()));
        }
    }
}

impl Drop for Sessions {
    fn drop(&mut self) {
        let idle = std::mem::take(self.idle.get_mut().unwrap_or_else(|e| e.into_inner()));
        if let Ok(runtime) = tokio::runtime::Handle::try_current()
            && !idle.is_empty()
        {
            runtime.spawn(async move {
                for (mut conn, _) in idle {
                    let _ = tokio::time::timeout(Duration::from_secs(5), conn.quit()).await;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail() -> Outgoing {
        Outgoing {
            from_email: "news@ex.com".into(),
            from_name: Some("Acmé News".into()),
            to: vec!["a@x.com".into()],
            subject: "Hello ✓".into(),
            html: "<html><head><style>p{}</style></head><body><p>Hi &amp; welcome</p>\
                   <a href=\"https://x.com/s\">Shop now</a><br>bye</body></html>"
                .into(),
            headers: vec![("List-Unsubscribe".into(), "<https://u.example/1>".into())],
            message_id: "<1.abc@ex.com>".into(),
            attachments: Arc::default(),
        }
    }

    #[test]
    fn builds_multipart_with_encoded_headers() {
        let raw = String::from_utf8(build(&mail()).expect("message").formatted()).expect("utf8");
        assert!(raw.contains("Message-ID: <1.abc@ex.com>"));
        assert!(raw.contains("List-Unsubscribe: <https://u.example/1>"));
        assert!(raw.contains("multipart/alternative"));
        assert!(raw.contains("text/plain") && raw.contains("text/html"));
        // RFC 2047 encoding of the non-ASCII words.
        assert!(raw.contains("Subject: Hello =?utf-8?b?4pyT?="), "{raw}");
        assert!(
            raw.contains("From: =?utf-8?b?QWNtw6kgTmV3cw==?= <news@ex.com>"),
            "{raw}"
        );
        assert!(raw.contains("<news@ex.com>"));
    }

    #[test]
    fn refuses_header_injection() {
        let mut bad = mail();
        bad.headers = vec![("X-Note".into(), "a\r\nBcc: victim@x.com".into())];
        assert!(build(&bad).is_err());
        let mut bad = mail();
        bad.to = vec!["not an address".into()];
        assert!(build(&bad).is_err());
    }

    #[test]
    fn plain_text_part() {
        assert_eq!(
            html_to_text(&mail().html),
            "Hi & welcome\nShop now (https://x.com/s)\nbye"
        );
    }

    #[test]
    fn message_ids_and_passwords() {
        let id = message_id("news@ex.com");
        assert!(id.starts_with('<') && id.ends_with("@ex.com>"));
        assert_ne!(id, message_id("news@ex.com"));
        // hex(base64("s3cret!"))
        assert_eq!(
            decode_mailbox_password("637a4e6a636d563049513d3d").expect("decode"),
            "s3cret!"
        );
        assert!(decode_mailbox_password("zz").is_err());

        let (hash, encoded) = mailbox_credentials("s3cret!").expect("credentials");
        let crypt = hash.strip_prefix("{SHA512-CRYPT}").expect("scheme prefix");
        assert!(crypt.starts_with("$6$"));
        assert!(pwhash::sha512_crypt::verify("s3cret!", crypt));
        // Same as `openssl passwd -6 -salt Ferropost1234567 's3cret!'`,
        // i.e. glibc crypt(3), which Dovecot uses to verify it.
        assert_eq!(
            pwhash::sha512_crypt::hash_with("$6$Ferropost1234567", "s3cret!").expect("hash"),
            "$6$Ferropost1234567$pYu9z8.F5mnJaUjMzI06v5bBVYvxfLOUFIQ9uWNWPB9VRC/D7G.PR80y0miNMfzlu5KjJ.6qZy6zO3wORXuYO/"
        );
        assert_eq!(encoded, "637a4e6a636d563049513d3d");
        assert_eq!(
            decode_mailbox_password(&encoded).expect("roundtrip"),
            "s3cret!"
        );
        assert_eq!(random_password().len(), 16);
    }
}

/// What a relay server answered to a connection test.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Probe {
    /// The name in the server's greeting.
    pub server_info: String,
    /// `SSL/TLS`, `STARTTLS` or `None`.
    pub tls_status: String,
    pub auth_status: String,
    pub connection_time_ms: i64,
    /// Login mechanisms offered, among those this client speaks.
    pub supported_auth: String,
}

/// A relay whose certificate cannot be verified, as the console says it.
pub const UNVERIFIED: &str = "The server's certificate cannot be verified. If you trust the server, allow this in the relay's settings.";
/// A relay without encryption, as the console says it.
pub const UNENCRYPTED: &str = "The server offers no encryption, so the password could be read on the way. Use another port, or allow a certificate that cannot be verified.";

/// Whether a connection failed because of the server's certificate.
fn is_certificate_error(err: &(dyn std::error::Error + 'static)) -> bool {
    let mut next = Some(err);
    while let Some(err) = next {
        // An I/O error's source is that of the error inside it.
        let inside = err
            .downcast_ref::<std::io::Error>()
            .and_then(|io| io.get_ref())
            .and_then(|inner| inner.downcast_ref::<rustls::Error>());
        if let Some(rustls::Error::InvalidCertificate(_)) =
            inside.or_else(|| err.downcast_ref::<rustls::Error>())
        {
            return true;
        }
        next = err.source();
    }
    false
}

fn connecting(err: lettre::transport::smtp::Error) -> anyhow::Error {
    let unverified = is_certificate_error(&err);
    let err = anyhow::Error::from(err);
    if unverified {
        err.context(UNVERIFIED)
    } else {
        err
    }
}

/// Connects to a relay the way Postfix will, with the same encryption, and
/// logs in when `login` is given.
pub async fn probe(
    host: &str,
    port: u16,
    login: Option<(&str, &str)>,
    any_certificate: bool,
    hello: &str,
) -> Result<Probe> {
    let encryption = relay::encryption(port, login.is_some(), any_certificate);
    let unchecked = encryption != Encryption::Checked;
    let started = std::time::Instant::now();
    let hello = ClientId::Domain(hello.to_owned());
    let tls = TlsParameters::builder(host.to_owned())
        .dangerous_accept_invalid_certs(unchecked)
        .dangerous_accept_invalid_hostnames(unchecked)
        .build_rustls()?;
    let wrapper = relay::implicit_tls(port);
    let connect = AsyncSmtpConnection::connect_tokio1(
        (host, port),
        Some(Duration::from_secs(10)),
        &hello,
        wrapper.then(|| tls.clone()),
        None,
    );
    let mut conn = tokio::time::timeout(Duration::from_secs(15), connect)
        .await
        .context("timed out")?
        .map_err(connecting)?;
    let mut tls_status = if wrapper { "SSL/TLS" } else { "None" };
    if conn.can_starttls() {
        conn.starttls(tls, &hello).await.map_err(connecting)?;
        tls_status = "STARTTLS";
    }
    if encryption != Encryption::Offered && !conn.is_encrypted() {
        conn.abort().await;
        bail!(UNENCRYPTED);
    }
    let info = conn.server_info();
    let supported: Vec<&str> = [
        (Mechanism::Plain, "PLAIN"),
        (Mechanism::Login, "LOGIN"),
        (Mechanism::Xoauth2, "XOAUTH2"),
    ]
    .into_iter()
    .filter(|(m, _)| info.supports_auth_mechanism(*m))
    .map(|(_, name)| name)
    .collect();
    let mut probe = Probe {
        server_info: info.name().to_owned(),
        tls_status: tls_status.to_owned(),
        supported_auth: supported.join(", "),
        ..Probe::default()
    };
    probe.auth_status = match login {
        Some((user, password)) => {
            let credentials = Credentials::new(user.to_owned(), password.to_owned());
            let auth = tokio::time::timeout(
                Duration::from_secs(15),
                conn.auth(&[Mechanism::Plain, Mechanism::Login], &credentials),
            )
            .await
            .context("login timed out")?;
            if let Err(err) = auth {
                conn.abort().await;
                bail!("authentication failed: {err}");
            }
            "Authentication succeeded.".to_owned()
        }
        None => "No authentication (direct connection).".to_owned(),
    };
    let _ = conn.quit().await;
    probe.connection_time_ms = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
    Ok(probe)
}
