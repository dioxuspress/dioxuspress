//! Shared server-side SMTP mailer (`app_core::mailer`).
//!
//! Unifies email transport for both moderation admin alerts and passwordless
//! email OTP authentication, reusing a single set of `SMTP_*` environment
//! variables:
//! - `SMTP_HOST`: SMTP relay hostname (e.g. `smtpdm.aliyun.com`, `smtp.qcloudmail.com`, `smtp.resend.com`)
//! - `SMTP_PORT`: optional port, default `465` (implicit TLS); any other port uses STARTTLS (e.g. `587`)
//! - `SMTP_USERNAME`: SMTP authentication username
//! - `SMTP_PASSWORD`: SMTP authentication password / API key
//! - `SMTP_FROM`: optional sender mailbox (defaults to `SMTP_USERNAME`)

use lettre::message::header::ContentType;
use lettre::message::{Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::time::Duration;

/// Default implicit-TLS SMTP port.
pub const DEFAULT_SMTP_PORT: u16 = 465;

/// Explicit network timeout so a stalled SMTP relay never pins Axum workers indefinitely.
pub const SMTP_TIMEOUT_SECS: u64 = 10;

/// Resolved SMTP connection parameters from server environment variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailerConfig {
  pub host: String,
  pub port: u16,
  pub username: String,
  pub password: String,
  pub from: String,
}

impl MailerConfig {
  /// Load SMTP settings from environment variables (`SMTP_*`).
  ///
  /// Empty or whitespace-only values are treated as unset (matching `docker-compose.yml`
  /// `${SMTP_*:-}` defaults).
  pub fn from_env() -> Result<Self, String> {
    Self::from_lookup(|k| std::env::var(k).ok())
  }

  /// Pure lookup helper for deterministic unit testing without mutating process env.
  pub(crate) fn from_lookup<F>(lookup: F) -> Result<Self, String>
  where
    F: Fn(&str) -> Option<String>,
  {
    let var = |k: &str| {
      lookup(k).and_then(|v| {
        let trimmed = v.trim();
        if trimmed.is_empty() {
          None
        } else {
          Some(trimmed.to_string())
        }
      })
    };
    let need = |k: &str| var(k).ok_or_else(|| format!("{k} is not configured"));

    let host = need("SMTP_HOST")?;
    let username = need("SMTP_USERNAME")?;
    let password = need("SMTP_PASSWORD")?;
    let port = match var("SMTP_PORT") {
      Some(p) => p.parse::<u16>().map_err(|_| format!("SMTP_PORT is not a valid port: {p}"))?,
      None => DEFAULT_SMTP_PORT,
    };
    let from = var("SMTP_FROM").unwrap_or_else(|| username.clone());
    Ok(Self { host, port, username, password, from })
  }

  /// Whether all required `SMTP_*` environment variables are present and valid.
  pub fn is_configured() -> bool {
    Self::from_env().is_ok()
  }
}

fn validate_subject(subject: &str) -> Result<&str, String> {
  if subject.contains('\r') || subject.contains('\n') {
    return Err("email subject must not contain CR/LF".to_string());
  }
  Ok(subject)
}

fn parse_mailbox(label: &str, raw: &str) -> Result<Mailbox, String> {
  if raw.contains('\r') || raw.contains('\n') {
    return Err(format!("{label}: address must not contain CR/LF"));
  }
  raw.parse::<Mailbox>().map_err(|e| format!("{label}: {e}"))
}

pub(crate) fn build_text_message(
  from: &str,
  to: &str,
  subject: &str,
  text_body: String,
) -> Result<Message, String> {
  let from_mb = parse_mailbox("SMTP_FROM", from)?;
  let to_mb = parse_mailbox("recipient", to)?;
  let subject = validate_subject(subject)?;
  Message::builder()
    .from(from_mb)
    .to(to_mb)
    .subject(subject)
    .header(ContentType::TEXT_PLAIN)
    .body(text_body)
    .map_err(|e| e.to_string())
}

pub(crate) fn build_multipart_message(
  from: &str,
  to: &str,
  subject: &str,
  text_body: String,
  html_body: String,
) -> Result<Message, String> {
  let from_mb = parse_mailbox("SMTP_FROM", from)?;
  let to_mb = parse_mailbox("recipient", to)?;
  let subject = validate_subject(subject)?;
  let multipart = MultiPart::alternative()
    .singlepart(SinglePart::builder().header(ContentType::TEXT_PLAIN).body(text_body))
    .singlepart(SinglePart::builder().header(ContentType::TEXT_HTML).body(html_body));
  Message::builder()
    .from(from_mb)
    .to(to_mb)
    .subject(subject)
    .multipart(multipart)
    .map_err(|e| e.to_string())
}

fn build_transport(cfg: &MailerConfig) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
  let builder = if cfg.port == DEFAULT_SMTP_PORT {
    AsyncSmtpTransport::<Tokio1Executor>::relay(&cfg.host)
  } else {
    AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&cfg.host)
  }
  .map_err(|e| e.to_string())?;

  Ok(
    builder
      .port(cfg.port)
      .timeout(Some(Duration::from_secs(SMTP_TIMEOUT_SECS)))
      .credentials(Credentials::new(cfg.username.clone(), cfg.password.clone()))
      .build(),
  )
}

/// Send a plain-text email via SMTP over TLS (465 implicit TLS, other ports STARTTLS).
pub async fn send_text(
  cfg: &MailerConfig,
  to: &str,
  subject: &str,
  text_body: String,
) -> Result<(), String> {
  let message = build_text_message(&cfg.from, to, subject, text_body)?;
  let mailer = build_transport(cfg)?;
  mailer.send(message).await.map_err(|e| e.to_string())?;
  Ok(())
}

/// Send a `multipart/alternative` email with both plain-text and HTML bodies.
pub async fn send_multipart_html(
  cfg: &MailerConfig,
  to: &str,
  subject: &str,
  text_body: String,
  html_body: String,
) -> Result<(), String> {
  let message = build_multipart_message(&cfg.from, to, subject, text_body, html_body)?;
  let mailer = build_transport(cfg)?;
  mailer.send(message).await.map_err(|e| e.to_string())?;
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::collections::HashMap;

  fn map_lookup(entries: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> =
      entries.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
    move |k: &str| map.get(k).cloned()
  }

  #[test]
  fn mailer_config_parses_defaults_and_overrides() {
    let cfg = MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", " smtpdm.aliyun.com "),
      ("SMTP_USERNAME", "noreply@mail.example.com"),
      ("SMTP_PASSWORD", "secret-pass"),
    ]))
    .expect("valid minimal config");
    assert_eq!(cfg.host, "smtpdm.aliyun.com");
    assert_eq!(cfg.port, 465);
    assert_eq!(cfg.from, "noreply@mail.example.com");

    let custom = MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.resend.com"),
      ("SMTP_PORT", "587"),
      ("SMTP_USERNAME", "resend"),
      ("SMTP_PASSWORD", "re_123"),
      ("SMTP_FROM", "DioxusPress <noreply@mail.example.com>"),
    ]))
    .expect("valid custom config");
    assert_eq!(custom.port, 587);
    assert_eq!(custom.from, "DioxusPress <noreply@mail.example.com>");
  }

  #[test]
  fn mailer_config_rejects_missing_empty_or_bad_port() {
    assert!(MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", ""),
      ("SMTP_USERNAME", "u"),
      ("SMTP_PASSWORD", "p"),
    ]))
    .is_err());

    assert!(MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.example.com"),
      ("SMTP_PORT", "not-a-port"),
      ("SMTP_USERNAME", "u"),
      ("SMTP_PASSWORD", "p"),
    ]))
    .is_err());
  }

  #[test]
  fn build_messages_include_headers_and_block_crlf_injection() {
    let text = build_text_message(
      "noreply@mail.example.com",
      "user@example.com",
      "Hello",
      "Plain body".to_string(),
    )
    .expect("text message");
    let raw_text = String::from_utf8(text.formatted()).expect("utf8");
    assert!(raw_text.contains("Content-Type: text/plain"));
    assert!(raw_text.contains("Plain body"));

    let multi = build_multipart_message(
      "DioxusPress <noreply@mail.example.com>",
      "user@example.com",
      "Your sign-in code",
      "Code: 123456".to_string(),
      "<p>Code: <strong>123456</strong></p>".to_string(),
    )
    .expect("multipart message");
    let raw_multi = String::from_utf8(multi.formatted()).expect("utf8");
    assert!(raw_multi.contains("multipart/alternative"));
    assert!(raw_multi.contains("text/plain"));
    assert!(raw_multi.contains("text/html"));

    assert!(build_text_message(
      "noreply@mail.example.com",
      "user@example.com",
      "Line1\r\nBcc: evil@example.com",
      "body".to_string(),
    )
    .is_err());
    assert!(build_multipart_message(
      "noreply@mail.example.com",
      "user@example.com\r\nBcc: evil@example.com",
      "Subj",
      "text".to_string(),
      "<p>html</p>".to_string(),
    )
    .is_err());
  }
}
