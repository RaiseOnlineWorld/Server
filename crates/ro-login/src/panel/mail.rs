//! The mails of the panel: the link that resets a forgotten account password (K308 (7)) and the link that
//! confirms a new e-mail address (K309 (4)). The panel hands a finished [`Mail`] to a [`MailSender`]; which
//! one runs is the server's configuration (`docs/phase-8/web-panel.md`, section 7).
//!
//! A live server sends by SMTP ([`super::smtp::SmtpMail`], K309 (3)); a development server logs that a mail
//! was due ([`LogOnlyMail`]) or writes it into a folder ([`FileMail`]).
//!
//! A mail's address is personal data and its text carries a secret link: neither ever reaches a log line
//! (R-SEC-1). [`Mail`]'s `Debug` shows neither.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ro_util::Clock;

/// One plain-text mail to one address.
#[derive(Clone, PartialEq, Eq)]
pub struct Mail {
    /// The address. Personal data: never logged.
    pub to: String,
    /// The subject line.
    pub subject: String,
    /// The text. It may hold a secret link: never logged.
    pub text: String,
}

impl std::fmt::Debug for Mail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mail")
            .field("to", &"<redacted>")
            .field("subject", &self.subject)
            .field("text", &"<redacted>")
            .finish()
    }
}

/// Why a mail was not handed over. The sender logged the cause, without the address or the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the mail was not handed over")]
pub struct MailError;

/// A boxed future of a sender.
pub type MailFuture<'a> = Pin<Box<dyn Future<Output = Result<(), MailError>> + Send + 'a>>;

/// What hands a mail on. The panel sends in a task of its own, so a slow sender never shows in the
/// answer's time: the answer to a reset request must not tell whether a mail went out.
pub trait MailSender: Send + Sync + 'static {
    /// Hands `mail` on.
    fn send(&self, mail: Mail) -> MailFuture<'_>;
}

/// Development: sends nothing. The log says that a mail was due, never to whom or with which link.
#[derive(Debug, Clone, Copy, Default)]
pub struct LogOnlyMail;

impl MailSender for LogOnlyMail {
    fn send(&self, _mail: Mail) -> MailFuture<'_> {
        tracing::info!("panel mail not sent: the mail sender only logs (development)");
        Box::pin(std::future::ready(Ok(())))
    }
}

/// Development: writes each mail as a text file into a folder of this machine, where the developer opens
/// the link. The files hold live links: the folder must stay out of git (the default `tmp/panel-mail` is
/// ignored) and the server refuses this sender in production.
pub struct FileMail {
    dir: PathBuf,
    clock: Arc<dyn Clock>,
    written: AtomicU64,
}

impl std::fmt::Debug for FileMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileMail")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl FileMail {
    /// A sender that writes into `dir`, made when the first mail comes; files are named by `clock`'s time.
    pub fn new(dir: PathBuf, clock: Arc<dyn Clock>) -> Self {
        Self {
            dir,
            clock,
            written: AtomicU64::new(0),
        }
    }
}

impl MailSender for FileMail {
    fn send(&self, mail: Mail) -> MailFuture<'_> {
        let number = self.written.fetch_add(1, Ordering::Relaxed);
        let path = self
            .dir
            .join(format!("mail-{}-{number}.txt", self.clock.unix_millis()));
        Box::pin(async move {
            let failed = |error: std::io::Error| {
                tracing::error!(%error, "panel mail not written to its folder");
                MailError
            };
            tokio::fs::create_dir_all(&self.dir).await.map_err(failed)?;
            let content = format!(
                "To: {}\nSubject: {}\n\n{}\n",
                mail.to, mail.subject, mail.text
            );
            tokio::fs::write(&path, content).await.map_err(failed)?;
            tracing::info!(file = %path.display(), "panel mail written to its folder (development)");
            Ok(())
        })
    }
}
