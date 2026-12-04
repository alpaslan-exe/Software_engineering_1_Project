//! Author: Alpaslan Arslan (P4 Accounts, platform & time off)
//!
//! `EmailNotifier`, boundary class #14: sends every notification by email over
//! SMTP (IR-3.1). Development sends to Mailpit in Docker Compose.
//!
//! Interface (ARCHITECTURE §8): `state.mailer.send(Email { to, subject, body })`.
//! Sending is non-blocking and never fails the request: the message is handed
//! to a background task and any SMTP error is only logged.

use std::sync::{Arc, Mutex};

use lettre::{message::Mailbox, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::config::Config;

/// One outgoing email.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Email {
    pub to: String,
    pub subject: String,
    pub body: String,
}

#[derive(Clone)]
enum Transport {
    /// Real SMTP (Mailpit in development, the provider in production).
    Smtp(AsyncSmtpTransport<Tokio1Executor>),
    /// No SMTP host configured: log each email instead of sending it.
    Log,
    /// Tests: keep every email in memory so tests can assert on it.
    Capture(Arc<Mutex<Vec<Email>>>),
}

/// Sends notification emails without ever blocking or failing a request.
#[derive(Clone)]
pub struct EmailNotifier {
    transport: Transport,
    from: String,
}

impl EmailNotifier {
    /// Builds the notifier from config: SMTP when `SMTP_HOST` is set, else a log stub.
    pub fn from_config(cfg: &Config) -> Self {
        let transport = match &cfg.smtp_host {
            Some(host) => Transport::Smtp(
                AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host.as_str())
                    .port(cfg.smtp_port)
                    .build(),
            ),
            None => Transport::Log,
        };
        Self {
            transport,
            from: cfg.mail_from.clone(),
        }
    }

    /// A notifier that records emails in memory; read them with [`sent`](Self::sent).
    pub fn capture() -> Self {
        Self {
            transport: Transport::Capture(Arc::new(Mutex::new(Vec::new()))),
            from: "ShiftDeck <no-reply@shiftdeck.local>".into(),
        }
    }

    /// Emails recorded by a capture notifier (empty for the other kinds).
    pub fn sent(&self) -> Vec<Email> {
        match &self.transport {
            Transport::Capture(store) => store.lock().map(|v| v.clone()).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Queues `email` for delivery. Returns at once; failures are logged only.
    pub fn send(&self, email: Email) {
        match &self.transport {
            Transport::Capture(store) => {
                if let Ok(mut v) = store.lock() {
                    v.push(email);
                }
            }
            Transport::Log => {
                tracing::info!(to = %email.to, subject = %email.subject, "email (no SMTP configured)");
            }
            Transport::Smtp(smtp) => {
                let smtp = smtp.clone();
                let from = self.from.clone();
                tokio::spawn(async move {
                    match build_message(&from, &email) {
                        Ok(message) => {
                            if let Err(err) = smtp.send(message).await {
                                tracing::warn!(to = %email.to, error = %err, "email send failed");
                            }
                        }
                        Err(err) => {
                            tracing::warn!(to = %email.to, error = %err, "email not built");
                        }
                    }
                });
            }
        }
    }
}

fn build_message(from: &str, email: &Email) -> Result<Message, String> {
    let from: Mailbox = from.parse().map_err(|e| format!("bad from address: {e}"))?;
    let to: Mailbox = email
        .to
        .parse()
        .map_err(|e| format!("bad to address: {e}"))?;
    Message::builder()
        .from(from)
        .to(to)
        .subject(email.subject.clone())
        .body(email.body.clone())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email(to: &str) -> Email {
        Email {
            to: to.into(),
            subject: "Hi".into(),
            body: "Body".into(),
        }
    }

    #[test]
    fn capture_records_sent_emails() {
        let mailer = EmailNotifier::capture();
        mailer.send(email("ana@example.com"));
        assert_eq!(mailer.sent(), vec![email("ana@example.com")]);
    }

    #[test]
    fn log_stub_never_fails() {
        let mailer = EmailNotifier::from_config(&Config::for_tests());
        mailer.send(email("not-an-address"));
        assert!(mailer.sent().is_empty());
    }

    #[test]
    fn build_message_rejects_a_bad_address() {
        assert!(build_message("ShiftDeck <a@b.c>", &email("nope")).is_err());
        assert!(build_message("ShiftDeck <a@b.c>", &email("ana@example.com")).is_ok());
    }
}
