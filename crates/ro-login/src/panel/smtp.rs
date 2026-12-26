//! The SMTP sender of the panel's mails (K309 (3); `docs/phase-8/web-panel.md`, section 7): `lettre` over
//! rustls with the aws-lc-rs provider of the workspace and the platform's root certificates. No native TLS,
//! no OpenSSL.
//!
//! **The mail is written here, not by lettre's builder.** The builder pulls in a crate whose licence the
//! workspace does not allow (`deny.toml`), and a panel mail is one plain text: [`formatted`] writes its
//! headers and its body (UTF-8, base64), and lettre carries the bytes ([`AsyncTransport::send_raw`]).
//!
//! **Secrets and personal data (R-SEC-1).** The server, the account, its password and the sender address
//! come from the environment ([`SmtpSettings`]); no `Debug` shows them. A failed sending is logged by its
//! kind and reply code only: the server's text may quote the recipient.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use jiff::Timestamp;
use lettre::address::{Address, Envelope};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::extension::ClientId;
use lettre::{AsyncSmtpTransport, AsyncTransport as _, Tokio1Executor};
use ro_util::Clock;

use super::mail::{Mail, MailError, MailFuture, MailSender};

/// How long one command of the mail server may take before the sending is given up (guessed).
pub const SMTP_TIMEOUT: Duration = Duration::from_secs(30);

/// The longest line of the base64 body (RFC 2045 6.8).
const BODY_LINE: usize = 76;
/// The longest header line we write unfolded (RFC 5322 2.1.1).
const HEADER_LINE: usize = 78;
/// UTF-8 bytes of one encoded word of the subject: 45 bytes are 60 base64 digits, and with `=?utf-8?B?`
/// and `?=` the word stays within the 75 of RFC 2047 2.
const WORD_BYTES: usize = 45;

/// How the connection to the mail server is protected. Never plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpTls {
    /// TLS from the first byte ("submissions", port 465 unless named).
    Wrapped,
    /// A plain start that must become TLS by STARTTLS before anything is sent (port 587 unless named).
    StartTls,
}

/// What the sender needs, from the environment (`RO_SMTP_HOST`, `RO_SMTP_USER`, `RO_SMTP_PASSWORD`,
/// `RO_MAIL_FROM`). `Debug` shows none of it.
#[derive(Clone, PartialEq, Eq)]
pub struct SmtpSettings {
    /// `host` or `host:port` of the mail server.
    pub server: String,
    /// The protection of the connection.
    pub tls: SmtpTls,
    /// The account at the mail server.
    pub user: String,
    /// Its password.
    pub password: String,
    /// The sender address of the mails.
    pub from: String,
}

impl std::fmt::Debug for SmtpSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmtpSettings")
            .field("tls", &self.tls)
            .finish_non_exhaustive()
    }
}

/// Why the SMTP sender cannot be made. The texts name the environment keys, never their values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SmtpSetupError {
    /// `RO_SMTP_HOST` is empty, or not `host` or `host:port` with a port from 1 to 65535.
    #[error("RO_SMTP_HOST must be `host` or `host:port` of the mail server")]
    Server,
    /// `RO_SMTP_USER` or `RO_SMTP_PASSWORD` is empty.
    #[error("RO_SMTP_USER and RO_SMTP_PASSWORD must both be set for the mail server")]
    Credentials,
    /// `RO_MAIL_FROM` is no plain ASCII address.
    #[error("RO_MAIL_FROM must be a plain e-mail address (printable ASCII, no name)")]
    From,
    /// lettre could not build the TLS settings.
    #[error("the TLS settings of the mail server could not be built")]
    Tls,
}

impl SmtpSettings {
    /// The host and the port named in [`SmtpSettings::server`], `None` for the protection's own port.
    ///
    /// # Errors
    /// [`SmtpSetupError::Server`].
    pub fn host_and_port(&self) -> Result<(&str, Option<u16>), SmtpSetupError> {
        let server = self.server.trim();
        let (host, port) = match server.rsplit_once(':') {
            Some((host, port)) => {
                let port = port
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port != 0)
                    .ok_or(SmtpSetupError::Server)?;
                (host, Some(port))
            }
            None => (server, None),
        };
        let is_name = !host.is_empty()
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
        if is_name {
            Ok((host, port))
        } else {
            Err(SmtpSetupError::Server)
        }
    }

    /// The sender address.
    ///
    /// # Errors
    /// [`SmtpSetupError::From`].
    fn sender(&self) -> Result<Address, SmtpSetupError> {
        plain_address(self.from.trim()).ok_or(SmtpSetupError::From)
    }

    /// Checks the settings without building anything, as the configuration's load does.
    ///
    /// # Errors
    /// [`SmtpSetupError`] but [`SmtpSetupError::Tls`].
    pub fn check(&self) -> Result<(), SmtpSetupError> {
        self.host_and_port()?;
        if self.user.trim().is_empty() || self.password.is_empty() {
            return Err(SmtpSetupError::Credentials);
        }
        self.sender().map(|_| ())
    }
}

/// `text` as an address of the envelope and of the headers: printable ASCII only, so no header can be
/// broken by it and no server needs SMTPUTF8; the panel's own check asks the same.
fn plain_address(text: &str) -> Option<Address> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    text.parse().ok()
}

/// Sends the panel's mails through one mail server. A connection per mail: they are few.
pub struct SmtpMail {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Address,
    clock: Arc<dyn Clock>,
    sent: AtomicU64,
}

impl std::fmt::Debug for SmtpMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmtpMail").finish_non_exhaustive()
    }
}

impl SmtpMail {
    /// The sender of `settings`; `clock` dates the mails. Nothing is connected yet.
    ///
    /// # Errors
    /// [`SmtpSetupError`].
    pub fn new(settings: SmtpSettings, clock: Arc<dyn Clock>) -> Result<Self, SmtpSetupError> {
        settings.check()?;
        let from = settings.sender()?;
        let (host, port) = settings.host_and_port()?;
        let builder = match settings.tls {
            SmtpTls::Wrapped => AsyncSmtpTransport::<Tokio1Executor>::relay(host),
            SmtpTls::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host),
        }
        .map_err(|_| SmtpSetupError::Tls)?;
        let builder = match port {
            Some(port) => builder.port(port),
            None => builder,
        };
        let transport = builder
            .credentials(Credentials::new(
                settings.user.trim().to_owned(),
                settings.password,
            ))
            // The greeting names the sender's domain rather than "localhost": some servers refuse that.
            .hello_name(ClientId::Domain(from.domain().to_owned()))
            .timeout(Some(SMTP_TIMEOUT))
            .build();
        Ok(Self {
            transport,
            from,
            clock,
            sent: AtomicU64::new(0),
        })
    }
}

impl MailSender for SmtpMail {
    fn send(&self, mail: Mail) -> MailFuture<'_> {
        Box::pin(async move {
            let Some(to) = plain_address(&mail.to) else {
                tracing::warn!("panel mail not sent: the address is not one SMTP takes");
                return Err(MailError);
            };
            let millis = self.clock.unix_millis();
            let at = Timestamp::from_millisecond(millis).unwrap_or(Timestamp::UNIX_EPOCH);
            let number = self.sent.fetch_add(1, Ordering::Relaxed);
            let id = format!("{millis}.{number}@{}", self.from.domain());
            let Some(text) = formatted(&self.from, &to, &mail, at, &id) else {
                tracing::error!("panel mail not sent: a header would break");
                return Err(MailError);
            };
            let envelope = Envelope::new(Some(self.from.clone()), vec![to]).map_err(|_| {
                tracing::error!("panel mail not sent: no envelope");
                MailError
            })?;
            match self.transport.send_raw(&envelope, text.as_bytes()).await {
                Ok(_) => {
                    tracing::info!("panel mail handed to the mail server");
                    Ok(())
                }
                Err(error) => {
                    // Not the error's text: a server's answer may quote the address.
                    let code = error.status().map(|code| code.to_string());
                    tracing::warn!(
                        permanent = error.is_permanent(),
                        transient = error.is_transient(),
                        timeout = error.is_timeout(),
                        tls = error.is_tls(),
                        code = code.as_deref().unwrap_or("-"),
                        "panel mail not handed to the mail server"
                    );
                    Err(MailError)
                }
            }
        })
    }
}

/// The whole mail as the server gets it: the headers, an empty line and the text as UTF-8 in base64, every
/// line ended by CRLF. `None` when the subject holds a control character, which could add a header.
pub fn formatted(
    from: &Address,
    to: &Address,
    mail: &Mail,
    at: Timestamp,
    message_id: &str,
) -> Option<String> {
    if mail.subject.chars().any(char::is_control) || message_id.chars().any(char::is_control) {
        return None;
    }
    let date = at.strftime("%a, %d %b %Y %H:%M:%S +0000");
    let subject = subject(&mail.subject);
    let text = mail.text.replace("\r\n", "\n").replace('\n', "\r\n");
    let encoded = STANDARD.encode(text.as_bytes());
    let mut body = String::with_capacity(encoded.len().saturating_mul(2));
    let mut rest = encoded.as_str();
    while !rest.is_empty() {
        // base64 is ASCII: any byte index is a character boundary.
        let (line, after) = rest.split_at(rest.len().min(BODY_LINE));
        body.push_str(line);
        body.push_str("\r\n");
        rest = after;
    }
    Some(format!(
        "Date: {date}\r\n\
         From: {from}\r\n\
         To: {to}\r\n\
         Subject: {subject}\r\n\
         Message-ID: <{message_id}>\r\n\
         Auto-Submitted: auto-generated\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Transfer-Encoding: base64\r\n\
         \r\n\
         {body}"
    ))
}

/// The subject as it is when it is short printable ASCII, else as encoded words (RFC 2047), one per
/// folded line. A word never splits a character.
fn subject(text: &str) -> String {
    let plain = text.bytes().all(|b| b == b' ' || b.is_ascii_graphic());
    if plain && "Subject: ".len().saturating_add(text.len()) <= HEADER_LINE {
        return text.to_owned();
    }
    let mut words = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if word.len().saturating_add(c.len_utf8()) > WORD_BYTES {
            words.push(std::mem::take(&mut word));
        }
        word.push(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
        .iter()
        .map(|word| format!("=?utf-8?B?{}?=", STANDARD.encode(word.as_bytes())))
        .collect::<Vec<_>>()
        .join("\r\n ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> Address {
        plain_address(text).unwrap()
    }

    fn settings(server: &str) -> SmtpSettings {
        SmtpSettings {
            server: server.to_owned(),
            tls: SmtpTls::Wrapped,
            user: "panel".to_owned(),
            password: "test-only-value".to_owned(),
            from: "panel@example.org".to_owned(),
        }
    }

    /// 2027-01-15 08:00:00 UTC.
    fn at() -> Timestamp {
        Timestamp::from_second(1_800_000_000).unwrap()
    }

    #[test]
    fn a_mail_is_plain_text_in_base64_with_its_headers() {
        let mail = Mail {
            to: "ali@example.org".to_owned(),
            subject: "Hesap şifrenin sıfırlanması".to_owned(),
            text: "Merhaba,\n\nbağlantı:\nhttps://account.example.org/panel/reset?token=00ff\n"
                .to_owned(),
        };
        let text = formatted(
            &address("panel@example.org"),
            &address("ali@example.org"),
            &mail,
            at(),
            "1800000000000.0@example.org",
        )
        .unwrap();
        assert_eq!(
            text,
            "Date: Fri, 15 Jan 2027 08:00:00 +0000\r\n\
             From: panel@example.org\r\n\
             To: ali@example.org\r\n\
             Subject: =?utf-8?B?SGVzYXAgxZ9pZnJlbmluIHPEsWbEsXJsYW5tYXPEsQ==?=\r\n\
             Message-ID: <1800000000000.0@example.org>\r\n\
             Auto-Submitted: auto-generated\r\n\
             MIME-Version: 1.0\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             TWVyaGFiYSwNCg0KYmHEn2xhbnTEsToNCmh0dHBzOi8vYWNjb3VudC5leGFtcGxlLm9yZy9wYW5l\r\n\
             bC9yZXNldD90b2tlbj0wMGZmDQo=\r\n"
        );
        let (_, body) = text.split_once("\r\n\r\n").unwrap();
        let decoded = STANDARD.decode(body.replace("\r\n", "")).unwrap();
        assert_eq!(
            String::from_utf8(decoded).unwrap(),
            "Merhaba,\r\n\r\nbağlantı:\r\nhttps://account.example.org/panel/reset?token=00ff\r\n",
            "the text, with CRLF line ends"
        );
    }

    #[test]
    fn a_short_ascii_subject_stays_and_a_long_one_is_folded_by_characters() {
        assert_eq!(
            subject("Reset of your account password"),
            "Reset of your account password"
        );
        let long = "E-posta adresini onayla: bu bağlantı yalnızca yirmi dört saat geçerlidir";
        assert_eq!(
            subject(long),
            "=?utf-8?B?RS1wb3N0YSBhZHJlc2luaSBvbmF5bGE6IGJ1IGJhxJ9sYW50xLEgeWFsbsSx?=\r\n \
             =?utf-8?B?emNhIHlpcm1pIGTDtnJ0IHNhYXQgZ2XDp2VybGlkaXI=?="
        );
        let ascii = "x".repeat(HEADER_LINE);
        assert!(
            subject(&ascii).starts_with("=?utf-8?B?"),
            "too long for one line"
        );
    }

    #[test]
    fn nothing_can_add_a_header() {
        let mail = |subject: &str| Mail {
            to: "ali@example.org".to_owned(),
            subject: subject.to_owned(),
            text: "x".to_owned(),
        };
        let (from, to) = (address("panel@example.org"), address("ali@example.org"));
        assert!(formatted(&from, &to, &mail("fine"), at(), "1@example.org").is_some());
        assert!(
            formatted(
                &from,
                &to,
                &mail("a\r\nBcc: x@example.org"),
                at(),
                "1@example.org"
            )
            .is_none()
        );
        assert!(formatted(&from, &to, &mail("fine"), at(), "1\r\nBcc: x").is_none());
        for bad in [
            "ali@example.org\r\nBcc: x@example.org",
            "ali @example.org",
            "Ali <ali@example.org>",
            "alı@example.org",
            "",
        ] {
            assert!(plain_address(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn the_settings_name_a_server_an_account_and_a_sender() {
        assert_eq!(
            settings("mail.example.org").host_and_port(),
            Ok(("mail.example.org", None))
        );
        assert_eq!(
            settings(" mail.example.org:2525 ").host_and_port(),
            Ok(("mail.example.org", Some(2525)))
        );
        assert_eq!(settings("mail.example.org").check(), Ok(()));
        for bad in [
            "",
            "mail.example.org:",
            "mail.example.org:0",
            "mail.example.org:x",
            "a b",
            ":25",
        ] {
            assert_eq!(
                settings(bad).check(),
                Err(SmtpSetupError::Server),
                "{bad:?}"
            );
        }
        let mut no_password = settings("mail.example.org");
        no_password.password.clear();
        assert_eq!(no_password.check(), Err(SmtpSetupError::Credentials));
        let mut named = settings("mail.example.org");
        named.from = "Panel <panel@example.org>".to_owned();
        assert_eq!(named.check(), Err(SmtpSetupError::From));
        let shown = format!("{:?}", settings("mail.example.org"));
        for secret in ["mail.example.org", "panel", "test-only-value"] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }
}
