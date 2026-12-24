//! Shared server-side SMTP mailer (`app_core::mailer`).
//!
//! Unifies email transport for both moderation admin alerts and passwordless
//! email OTP authentication. Supports a required default `SMTP_*` channel and
//! an optional China-domestic `SMTP_CN_*` channel with recipient-domain routing
//! and automatic single-hop failover:
//!
//! Default channel (required):
//! - `SMTP_HOST`: SMTP relay hostname (e.g. `smtp.resend.com`, `smtpdm.aliyun.com`)
//! - `SMTP_PORT`: optional port, default `465` (implicit TLS); any other port uses STARTTLS (`587`)
//! - `SMTP_USERNAME`: SMTP authentication username
//! - `SMTP_PASSWORD`: SMTP authentication password / API key
//! - `SMTP_FROM`: optional sender mailbox (defaults to `SMTP_USERNAME`; must be a valid mailbox)
//!
//! Optional China-domestic channel (all empty = disabled; any non-empty requires HOST/USER/PASS):
//! - `SMTP_CN_HOST`, `SMTP_CN_PORT`, `SMTP_CN_USERNAME`, `SMTP_CN_PASSWORD`, `SMTP_CN_FROM`
//!
//! When `SMTP_CN_*` is configured, recipients on `.cn` or major China-domestic mailbox providers
//! route to `SMTP_CN_*` first and fail over once to `SMTP_*`; all other recipients route to
//! `SMTP_*` first and fail over once to `SMTP_CN_*`. Each attempt builds the RFC 5322 message
//! with its own channel's `From:` header so SPF/DKIM alignment holds across providers.

use lettre::message::header::ContentType;
use lettre::message::{Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::fmt;
use std::future::Future;
use std::time::Duration;

/// Default implicit-TLS SMTP port.
pub const DEFAULT_SMTP_PORT: u16 = 465;

/// Explicit network timeout so a stalled SMTP relay never pins Axum workers indefinitely.
pub const SMTP_TIMEOUT_SECS: u64 = 10;

/// Major China-domestic consumer and enterprise mailbox root domains routed to `SMTP_CN_*`.
const CN_RECIPIENT_DOMAINS: &[&str] = &[
  "qq.com",
  "foxmail.com",
  "163.com",
  "126.com",
  "yeah.net",
  "netease.com",
  "sina.com",
  "sohu.com",
  "aliyun.com",
  "139.com",
  "21cn.com",
  "tom.com",
  "188.com",
  "dingtalk.com",
];

/// Returns `true` when `domain` belongs to a `.cn` TLD or a major China-domestic mailbox provider.
///
/// Matching is case-insensitive, strips a trailing DNS root dot, and matches both exact root
/// domains (`qq.com`) and subdomains (`vip.qq.com`, `vip.163.com`), while rejecting partial
/// substring matches (`myqq.com`) and malformed leading-dot labels (`.cn`, `.qq.com`).
pub fn is_cn_recipient_domain(domain: &str) -> bool {
  let normalized = domain.trim().trim_end_matches('.').to_ascii_lowercase();
  if normalized.is_empty() || normalized.starts_with('.') {
    return false;
  }
  if normalized.ends_with(".cn") && normalized.len() > 3 {
    return true;
  }
  CN_RECIPIENT_DOMAINS.iter().any(|&root| {
    normalized
      .strip_suffix(root)
      .is_some_and(|prefix| prefix.is_empty() || (prefix.len() > 1 && prefix.ends_with('.')))
  })
}

/// Resolved connection parameters for a single SMTP relay channel.
#[derive(Clone, PartialEq, Eq)]
pub struct SmtpEndpoint {
  pub host: String,
  pub port: u16,
  pub username: String,
  pub password: String,
  pub from: String,
}

impl fmt::Debug for SmtpEndpoint {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("SmtpEndpoint")
      .field("host", &self.host)
      .field("port", &self.port)
      .field("username", &self.username)
      .field("password", &"[REDACTED]")
      .field("from", &self.from)
      .finish()
  }
}

/// Resolved SMTP configuration from server environment variables.
///
/// Always loads the default `SMTP_*` channel and optionally enables a dedicated
/// China-domestic `SMTP_CN_*` channel for recipient-domain routing and failover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailerConfig {
  pub default: SmtpEndpoint,
  pub cn: Option<SmtpEndpoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MailRoute<'a> {
  pub(crate) label: &'static str,
  pub(crate) endpoint: &'a SmtpEndpoint,
}

fn has_any_prefixed_var<F>(prefix: &str, lookup: &F) -> bool
where
  F: Fn(&str) -> Option<String>,
{
  const SUFFIXES: &[&str] = &["HOST", "PORT", "USERNAME", "PASSWORD", "FROM"];
  SUFFIXES.iter().any(|suffix| {
    let key = format!("{prefix}_{suffix}");
    lookup(&key).is_some_and(|v| !v.trim().is_empty())
  })
}

fn parse_endpoint<F>(prefix: &str, lookup: &F) -> Result<SmtpEndpoint, String>
where
  F: Fn(&str) -> Option<String>,
{
  let var = |suffix: &str| {
    let key = format!("{prefix}_{suffix}");
    lookup(&key).and_then(|v| {
      let trimmed = v.trim();
      if trimmed.is_empty() {
        None
      } else {
        Some(trimmed.to_string())
      }
    })
  };
  let need =
    |suffix: &str| var(suffix).ok_or_else(|| format!("{prefix}_{suffix} is not configured"));

  let host = need("HOST")?;
  let username = need("USERNAME")?;
  let password = need("PASSWORD")?;
  let port = match var("PORT") {
    Some(p) => match p.parse::<u16>() {
      Ok(port) if port > 0 => port,
      _ => return Err(format!("{prefix}_PORT is not a valid port: {p}")),
    },
    None => DEFAULT_SMTP_PORT,
  };
  let from = var("FROM").unwrap_or_else(|| username.clone());
  // Fail fast if sender mailbox is invalid (e.g. `SMTP_USERNAME=resend` without `SMTP_FROM`).
  let _ = parse_mailbox(&format!("{prefix}_FROM"), &from)?;
  Ok(SmtpEndpoint { host, port, username, password, from })
}

impl MailerConfig {
  /// Load SMTP settings from environment variables (`SMTP_*` and optional `SMTP_CN_*`).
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
    let default = parse_endpoint("SMTP", &lookup)?;
    let cn = if has_any_prefixed_var("SMTP_CN", &lookup) {
      Some(parse_endpoint("SMTP_CN", &lookup)?)
    } else {
      None
    };
    Ok(Self { default, cn })
  }

  /// Whether all required `SMTP_*` (and any partially-set `SMTP_CN_*`) env vars are valid.
  pub fn is_configured() -> bool {
    Self::from_env().is_ok()
  }

  /// Select primary and optional single-hop fallback route for the given recipient domain.
  pub(crate) fn select_routes<'a>(
    &'a self,
    recipient_domain: &str,
  ) -> (MailRoute<'a>, Option<MailRoute<'a>>) {
    let default_route = MailRoute { label: "default", endpoint: &self.default };
    match &self.cn {
      Some(cn_ep) => {
        let cn_route = MailRoute { label: "cn", endpoint: cn_ep };
        if is_cn_recipient_domain(recipient_domain) {
          (cn_route, Some(default_route))
        } else {
          (default_route, Some(cn_route))
        }
      }
      None => (default_route, None),
    }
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

fn build_transport(endpoint: &SmtpEndpoint) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
  let builder = if endpoint.port == DEFAULT_SMTP_PORT {
    AsyncSmtpTransport::<Tokio1Executor>::relay(&endpoint.host)
  } else {
    AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&endpoint.host)
  }
  .map_err(|e| e.to_string())?;

  Ok(
    builder
      .port(endpoint.port)
      .timeout(Some(Duration::from_secs(SMTP_TIMEOUT_SECS)))
      .credentials(Credentials::new(endpoint.username.clone(), endpoint.password.clone()))
      .build(),
  )
}

async fn send_once(endpoint: &SmtpEndpoint, message: Message) -> Result<(), String> {
  let mailer = build_transport(endpoint)?;
  mailer.send(message).await.map_err(|e| e.to_string())?;
  Ok(())
}

async fn dispatch_with_failover<'a, BuildFn, SendFn, SendFut>(
  cfg: &'a MailerConfig,
  to: &str,
  subject: &str,
  build_for_from: BuildFn,
  send_fn: SendFn,
) -> Result<(), String>
where
  BuildFn: Fn(&str) -> Result<Message, String>,
  SendFn: Fn(&'a SmtpEndpoint, Message) -> SendFut,
  SendFut: Future<Output = Result<(), String>>,
{
  let to_mb = parse_mailbox("recipient", to)?;
  let _ = validate_subject(subject)?;
  let (primary, fallback) = cfg.select_routes(to_mb.email.domain());

  let primary_msg = build_for_from(&primary.endpoint.from)?;
  match send_fn(primary.endpoint, primary_msg).await {
    Ok(()) => {
      tracing::info!(route = primary.label, host = %primary.endpoint.host, "mailer: email sent");
      Ok(())
    }
    Err(primary_err) => {
      let Some(fb) = fallback else {
        return Err(primary_err);
      };
      tracing::warn!(
        primary_route = primary.label,
        primary_host = %primary.endpoint.host,
        fallback_route = fb.label,
        fallback_host = %fb.endpoint.host,
        error = %primary_err,
        "mailer: primary SMTP channel failed, retrying via fallback"
      );
      let fallback_msg = build_for_from(&fb.endpoint.from)?;
      match send_fn(fb.endpoint, fallback_msg).await {
        Ok(()) => {
          tracing::info!(
            route = fb.label,
            host = %fb.endpoint.host,
            fallback = true,
            "mailer: email sent via fallback"
          );
          Ok(())
        }
        Err(fallback_err) => Err(format!(
          "primary ({}) failed: {primary_err}; fallback ({}) failed: {fallback_err}",
          primary.label, fb.label
        )),
      }
    }
  }
}

/// Send a plain-text email via SMTP over TLS (465 implicit TLS, other ports STARTTLS),
/// routing China-domestic domains to `SMTP_CN_*` when configured with single-hop failover.
pub async fn send_text(
  cfg: &MailerConfig,
  to: &str,
  subject: &str,
  text_body: String,
) -> Result<(), String> {
  dispatch_with_failover(
    cfg,
    to,
    subject,
    |from| build_text_message(from, to, subject, text_body.clone()),
    send_once,
  )
  .await
}

/// Send a `multipart/alternative` email with both plain-text and HTML bodies,
/// routing China-domestic domains to `SMTP_CN_*` when configured with single-hop failover.
pub async fn send_multipart_html(
  cfg: &MailerConfig,
  to: &str,
  subject: &str,
  text_body: String,
  html_body: String,
) -> Result<(), String> {
  dispatch_with_failover(
    cfg,
    to,
    subject,
    |from| build_multipart_message(from, to, subject, text_body.clone(), html_body.clone()),
    send_once,
  )
  .await
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::collections::HashMap;
  use std::sync::Mutex;

  fn map_lookup(entries: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> =
      entries.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
    move |k: &str| map.get(k).cloned()
  }

  fn dual_channel_cfg() -> MailerConfig {
    MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.resend.com"),
      ("SMTP_PORT", "465"),
      ("SMTP_USERNAME", "resend"),
      ("SMTP_PASSWORD", "re_secret"),
      ("SMTP_FROM", "Site <noreply@mail.example.com>"),
      ("SMTP_CN_HOST", "smtpdm.aliyun.com"),
      ("SMTP_CN_PORT", "465"),
      ("SMTP_CN_USERNAME", "noreply@mail-cn.example.com"),
      ("SMTP_CN_PASSWORD", "ali_secret"),
      ("SMTP_CN_FROM", "Site <noreply@mail-cn.example.com>"),
    ]))
    .expect("valid dual-channel config")
  }

  #[test]
  fn mailer_config_parses_single_channel_defaults_and_overrides() {
    let cfg = MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", " smtpdm.aliyun.com "),
      ("SMTP_USERNAME", "noreply@mail.example.com"),
      ("SMTP_PASSWORD", "secret-pass"),
    ]))
    .expect("valid minimal config");
    assert_eq!(cfg.default.host, "smtpdm.aliyun.com");
    assert_eq!(cfg.default.port, 465);
    assert_eq!(cfg.default.from, "noreply@mail.example.com");
    assert!(cfg.cn.is_none());

    // Blank SMTP_CN_* values (as produced by docker-compose `${SMTP_CN_*:-}`) stay disabled.
    let blank_cn = MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.resend.com"),
      ("SMTP_PORT", "587"),
      ("SMTP_USERNAME", "resend"),
      ("SMTP_PASSWORD", "re_123"),
      ("SMTP_FROM", "DioxusPress <noreply@mail.example.com>"),
      ("SMTP_CN_HOST", "   "),
      ("SMTP_CN_PORT", ""),
      ("SMTP_CN_USERNAME", ""),
      ("SMTP_CN_PASSWORD", ""),
      ("SMTP_CN_FROM", ""),
    ]))
    .expect("valid custom config with blank cn");
    assert_eq!(blank_cn.default.port, 587);
    assert_eq!(blank_cn.default.from, "DioxusPress <noreply@mail.example.com>");
    assert!(blank_cn.cn.is_none());
  }

  #[test]
  fn mailer_config_parses_dual_channel_and_redacts_debug_passwords() {
    let cfg = dual_channel_cfg();
    assert_eq!(cfg.default.host, "smtp.resend.com");
    assert_eq!(cfg.default.from, "Site <noreply@mail.example.com>");
    let cn = cfg.cn.as_ref().expect("cn channel configured");
    assert_eq!(cn.host, "smtpdm.aliyun.com");
    assert_eq!(cn.port, 465);
    assert_eq!(cn.from, "Site <noreply@mail-cn.example.com>");

    let dbg = format!("{cfg:?}");
    assert!(!dbg.contains("re_secret"));
    assert!(!dbg.contains("ali_secret"));
    assert!(dbg.contains("[REDACTED]"));
  }

  #[test]
  fn mailer_config_rejects_missing_partial_bad_port_or_invalid_from() {
    assert!(MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", ""),
      ("SMTP_USERNAME", "noreply@example.com"),
      ("SMTP_PASSWORD", "p"),
    ]))
    .is_err());

    assert!(MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.example.com"),
      ("SMTP_PORT", "not-a-port"),
      ("SMTP_USERNAME", "noreply@example.com"),
      ("SMTP_PASSWORD", "p"),
    ]))
    .is_err());

    assert!(MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.example.com"),
      ("SMTP_PORT", "0"),
      ("SMTP_USERNAME", "noreply@example.com"),
      ("SMTP_PASSWORD", "p"),
    ]))
    .is_err());

    // Resend uses literal username "resend"; omitting SMTP_FROM must fail fast at load time.
    assert!(MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.resend.com"),
      ("SMTP_USERNAME", "resend"),
      ("SMTP_PASSWORD", "re_123"),
    ]))
    .is_err());

    // Partial SMTP_CN_* must fail fast rather than silently dropping the CN channel.
    assert!(MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.resend.com"),
      ("SMTP_USERNAME", "resend"),
      ("SMTP_PASSWORD", "re_123"),
      ("SMTP_FROM", "noreply@mail.example.com"),
      ("SMTP_CN_HOST", "smtpdm.aliyun.com"),
    ]))
    .is_err());

    assert!(MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.resend.com"),
      ("SMTP_USERNAME", "resend"),
      ("SMTP_PASSWORD", "re_123"),
      ("SMTP_FROM", "noreply@mail.example.com"),
      ("SMTP_CN_HOST", "smtpdm.aliyun.com"),
      ("SMTP_CN_USERNAME", "not-an-email"),
      ("SMTP_CN_PASSWORD", "ali_secret"),
    ]))
    .is_err());
  }

  #[test]
  fn is_cn_recipient_domain_matches_cn_tld_and_major_providers() {
    for domain in [
      "qq.com",
      "QQ.COM",
      "vip.qq.com",
      "foxmail.com",
      "163.com",
      "vip.163.com",
      "126.com",
      "yeah.net",
      "netease.com",
      "sina.com",
      "sina.com.cn",
      "sohu.com",
      "aliyun.com",
      "139.com",
      "21cn.com",
      "tom.com",
      "188.com",
      "dingtalk.com",
      "189.cn",
      "wo.cn",
      "tsinghua.edu.cn",
      "corp.example.cn.",
    ] {
      assert!(is_cn_recipient_domain(domain), "expected CN match for {domain}");
    }

    for domain in [
      "gmail.com",
      "outlook.com",
      "hotmail.com",
      "icloud.com",
      "proton.me",
      "example.com",
      "myqq.com",
      "not163.com",
      "cn.example.com",
      "",
      ".",
      ".cn",
      ".qq.com",
    ] {
      assert!(!is_cn_recipient_domain(domain), "expected global match for {domain}");
    }
  }

  #[test]
  fn select_routes_chooses_expected_primary_and_fallback() {
    let single = MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.resend.com"),
      ("SMTP_USERNAME", "resend"),
      ("SMTP_PASSWORD", "re_123"),
      ("SMTP_FROM", "noreply@mail.example.com"),
    ]))
    .expect("single-channel config");

    for domain in ["qq.com", "gmail.com", "edu.cn"] {
      let (primary, fallback) = single.select_routes(domain);
      assert_eq!(primary.label, "default");
      assert!(fallback.is_none());
    }

    let dual = dual_channel_cfg();
    let (p_cn, f_cn) = dual.select_routes("vip.qq.com");
    assert_eq!(p_cn.label, "cn");
    assert_eq!(p_cn.endpoint.host, "smtpdm.aliyun.com");
    let f_cn = f_cn.expect("cn fallback");
    assert_eq!(f_cn.label, "default");
    assert_eq!(f_cn.endpoint.host, "smtp.resend.com");

    let (p_gl, f_gl) = dual.select_routes("gmail.com");
    assert_eq!(p_gl.label, "default");
    assert_eq!(p_gl.endpoint.host, "smtp.resend.com");
    let f_gl = f_gl.expect("global fallback");
    assert_eq!(f_gl.label, "cn");
    assert_eq!(f_gl.endpoint.host, "smtpdm.aliyun.com");
  }

  #[tokio::test]
  async fn dispatch_with_failover_rebuilds_from_header_on_channel_switch() {
    let dual = dual_channel_cfg();

    // 1. CN recipient succeeds directly on CN channel without touching default.
    let calls: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    dispatch_with_failover(
      &dual,
      "alice@qq.com",
      "Code",
      |from| build_text_message(from, "alice@qq.com", "Code", "123456".to_string()),
      |ep, msg| {
        let raw = String::from_utf8(msg.formatted()).expect("utf8");
        calls.lock().expect("lock").push((ep.host.clone(), raw));
        async { Ok(()) }
      },
    )
    .await
    .expect("cn direct send");
    let recorded = calls.lock().expect("lock").clone();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].0, "smtpdm.aliyun.com");
    assert!(recorded[0].1.contains("noreply@mail-cn.example.com"));

    // 2. CN recipient fails on Aliyun -> fails over once to Resend with Resend's From header.
    let calls: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    dispatch_with_failover(
      &dual,
      "bob@163.com",
      "Code",
      |from| build_text_message(from, "bob@163.com", "Code", "654321".to_string()),
      |ep, msg| {
        let host = ep.host.clone();
        let raw = String::from_utf8(msg.formatted()).expect("utf8");
        calls.lock().expect("lock").push((host.clone(), raw));
        async move {
          if host == "smtpdm.aliyun.com" {
            Err("simulated cn timeout".to_string())
          } else {
            Ok(())
          }
        }
      },
    )
    .await
    .expect("cn->default failover");
    let recorded = calls.lock().expect("lock").clone();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[0].0, "smtpdm.aliyun.com");
    assert!(recorded[0].1.contains("noreply@mail-cn.example.com"));
    assert_eq!(recorded[1].0, "smtp.resend.com");
    assert!(recorded[1].1.contains("noreply@mail.example.com"));

    // 3. Display-name global recipient fails on Resend -> fails over once to Aliyun.
    let calls: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    dispatch_with_failover(
      &dual,
      "Carol <carol@gmail.com>",
      "Code",
      |from| build_text_message(from, "Carol <carol@gmail.com>", "Code", "111222".to_string()),
      |ep, msg| {
        let host = ep.host.clone();
        let raw = String::from_utf8(msg.formatted()).expect("utf8");
        calls.lock().expect("lock").push((host.clone(), raw));
        async move {
          if host == "smtp.resend.com" {
            Err("simulated resend 429".to_string())
          } else {
            Ok(())
          }
        }
      },
    )
    .await
    .expect("default->cn failover");
    let recorded = calls.lock().expect("lock").clone();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[0].0, "smtp.resend.com");
    assert!(recorded[0].1.contains("noreply@mail.example.com"));
    assert_eq!(recorded[1].0, "smtpdm.aliyun.com");
    assert!(recorded[1].1.contains("noreply@mail-cn.example.com"));

    // 4. Both channels fail -> combined error naming both channels.
    let err = dispatch_with_failover(
      &dual,
      "dave@gmail.com",
      "Code",
      |from| build_text_message(from, "dave@gmail.com", "Code", "000000".to_string()),
      |ep, _| {
        let host = ep.host.clone();
        async move { Err(format!("{host} down")) }
      },
    )
    .await
    .expect_err("both channels failed");
    assert!(err.contains("primary (default)"));
    assert!(err.contains("fallback (cn)"));

    // 5. Single-channel failure does not retry and returns the primary error verbatim.
    let single = MailerConfig::from_lookup(map_lookup(&[
      ("SMTP_HOST", "smtp.resend.com"),
      ("SMTP_USERNAME", "resend"),
      ("SMTP_PASSWORD", "re_secret"),
      ("SMTP_FROM", "Site <noreply@mail.example.com>"),
    ]))
    .expect("single-channel config");
    let calls: Mutex<usize> = Mutex::new(0);
    let err = dispatch_with_failover(
      &single,
      "alice@qq.com",
      "Code",
      |from| build_text_message(from, "alice@qq.com", "Code", "000000".to_string()),
      |_, _| {
        *calls.lock().expect("lock") += 1;
        async { Err("single relay refused".to_string()) }
      },
    )
    .await
    .expect_err("single channel failed");
    assert_eq!(err, "single relay refused");
    assert_eq!(*calls.lock().expect("lock"), 1);

    // 6. Invalid recipient or CRLF-injected subject fails before touching any transport.
    let calls: Mutex<usize> = Mutex::new(0);
    let err = dispatch_with_failover(
      &dual,
      "not-a-mailbox",
      "Code",
      |from| build_text_message(from, "not-a-mailbox", "Code", "000000".to_string()),
      |_, _| {
        *calls.lock().expect("lock") += 1;
        async { Ok(()) }
      },
    )
    .await
    .expect_err("invalid recipient");
    assert!(err.contains("recipient"));
    assert_eq!(*calls.lock().expect("lock"), 0);

    let err = dispatch_with_failover(
      &dual,
      "alice@qq.com",
      "Code\r\nBcc: evil@example.com",
      |from| build_text_message(from, "alice@qq.com", "Code\r\nBcc: evil@example.com", "0".into()),
      |_, _| {
        *calls.lock().expect("lock") += 1;
        async { Ok(()) }
      },
    )
    .await
    .expect_err("crlf subject");
    assert!(err.contains("CR/LF"));
    assert_eq!(*calls.lock().expect("lock"), 0);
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
