//! Passwordless 6-digit email OTP authentication and account email binding.
//!
//! Security properties:
//! - Generates 6-digit codes exclusively from `rand::rngs::OsRng`.
//! - Stores only domain-separated `HMAC-SHA256` hashes (never plaintext codes
//!   in PostgreSQL or tracing logs) and compares digests in constant time.
//! - Enforces per-email 60s cooldown, 5 sends/hour per email, 15 sends/hour
//!   per hashed client IP, single-use atomic consumption, and 5-attempt lockout.
//! - Masks numeric-only email local parts (such as QQ or phone numbers) when
//!   deriving initial display nicknames for newly registered users.

use chrono::{Duration, Utc};
use sea_orm::sea_query::Expr;
use sea_orm::{
  ColumnTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
  SqlErr, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::auth::{crypto, sync_user_identity, EMAIL_PROVIDER_ID};
use crate::entities::{email_otp_code, user, user_identity};
use crate::error::{AppError, AppResult};
use crate::i18n::Language;
use crate::mailer::{self, MailerConfig};

/// OTP validity window (10 minutes).
pub const OTP_TTL_SECS: i64 = 10 * 60;
/// Minimum interval between consecutive sends to the same email (60 seconds).
pub const RESEND_COOLDOWN_SECS: i64 = 60;
/// Maximum OTP emails sent to a single normalized address within 1 hour.
pub const MAX_SENDS_PER_EMAIL_PER_HOUR: u64 = 5;
/// Maximum OTP emails initiated by a single client IP hash within 1 hour.
pub const MAX_SENDS_PER_IP_PER_HOUR: u64 = 15;
/// Maximum failed verification attempts before a code is locked/consumed.
pub const MAX_VERIFY_ATTEMPTS: i32 = 5;
/// Expired records older than this age are pruned opportunistically on send.
pub const CLEANUP_AGE_HOURS: i64 = 24;

const OTP_HMAC_DOMAIN_TAG: &[u8] = b"rustineverything::email-otp-hmac-v1";
const MAX_EMAIL_LEN: usize = 254;
const MAX_LOCAL_LEN: usize = 64;
const MAX_DOMAIN_LEN: usize = 253;
const MAX_NICKNAME_LEN: usize = 32;

/// Domain-separated purpose tag stored alongside each OTP code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtpPurpose {
  Login,
  Bind,
}

impl OtpPurpose {
  pub fn as_str(self) -> &'static str {
    match self {
      OtpPurpose::Login => "login",
      OtpPurpose::Bind => "bind",
    }
  }
}

/// Metadata returned to the client after a verification email is accepted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SendOtpOutcome {
  pub cooldown_secs: u64,
  pub expires_in_secs: u64,
}

/// A single linked sign-in identity belonging to an authenticated account.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountIdentityRecord {
  pub provider: String,
  pub display_label: String,
  pub detail: Option<String>,
  pub created_at: String,
}

/// Full self-service profile snapshot for `/me/account`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountProfile {
  pub id: i32,
  pub nickname: String,
  pub avatar_url: Option<String>,
  pub role: String,
  pub created_at: String,
  pub bound_email: Option<String>,
  pub identities: Vec<AccountIdentityRecord>,
}

/// Validate and trim a user-chosen display nickname (`1..=32` chars, no control chars).
pub fn validate_nickname(raw: &str, lang: Language) -> AppResult<String> {
  let trimmed = raw.trim();
  let len = trimmed.chars().count();
  if len == 0 {
    return Err(AppError::validation(lang.pick("昵称不能为空", "Display name cannot be empty")));
  }
  if len > MAX_NICKNAME_LEN {
    return Err(AppError::validation(
      lang.pick("昵称长度不能超过 32 个字符", "Display name must be 32 characters or fewer"),
    ));
  }
  if trimmed.chars().any(|c| c.is_control()) {
    return Err(AppError::validation(
      lang.pick("昵称不能包含控制字符", "Display name contains invalid control characters"),
    ));
  }
  Ok(trimmed.to_string())
}

/// Fetch an authenticated user's profile and linked sign-in identities.
pub async fn get_account_profile(
  db: &DatabaseConnection,
  user_id: i32,
) -> AppResult<AccountProfile> {
  let db_user = user::Entity::find_by_id(user_id)
    .one(db)
    .await?
    .ok_or_else(|| AppError::auth("用户已不存在"))?;

  let rows = user_identity::Entity::find()
    .filter(user_identity::Column::UserId.eq(user_id))
    .order_by_asc(user_identity::Column::CreatedAt)
    .all(db)
    .await?;

  let mut bound_email = None;
  let mut identities = Vec::with_capacity(rows.len());
  for row in rows {
    let (display_label, detail) = if row.provider == EMAIL_PROVIDER_ID {
      if bound_email.is_none() {
        bound_email = Some(row.provider_uid.clone());
      }
      ("Email".to_string(), Some(row.provider_uid))
    } else if let Some(p) = crate::auth::Provider::from_id(&row.provider) {
      (p.display().display_name, None)
    } else {
      (row.provider.clone(), None)
    };
    identities.push(AccountIdentityRecord {
      provider: row.provider,
      display_label,
      detail,
      created_at: row.created_at.format("%Y-%m-%d").to_string(),
    });
  }

  Ok(AccountProfile {
    id: db_user.id,
    nickname: db_user.nickname,
    avatar_url: db_user.avatar_url,
    role: db_user.role,
    created_at: db_user.created_at.format("%Y-%m-%d").to_string(),
    bound_email,
    identities,
  })
}

/// Update an authenticated user's display nickname and return the updated model.
pub async fn update_user_nickname(
  db: &DatabaseConnection,
  user_id: i32,
  raw_nickname: &str,
  lang: Language,
) -> AppResult<user::Model> {
  let nickname = validate_nickname(raw_nickname, lang)?;
  let db_user = user::Entity::find_by_id(user_id)
    .one(db)
    .await?
    .ok_or_else(|| AppError::auth(lang.pick("用户不存在", "Account not found")))?;
  let mut active: user::ActiveModel = db_user.into();
  active.nickname = Set(nickname);
  active.updated_at = Set(Utc::now().fixed_offset());
  let updated = user::Entity::update(active).exec(db).await?;
  Ok(updated)
}

/// Normalize and strictly validate an email address (ASCII lowercase, RFC 5321
/// length bounds, anti-header-injection, and `lettre::message::Mailbox` check).
pub fn normalize_and_validate_email(raw: &str) -> AppResult<String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() || trimmed.len() > MAX_EMAIL_LEN {
    return Err(AppError::validation("请输入有效的邮箱地址"));
  }
  if trimmed
    .chars()
    .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '<' | '>' | '"' | ',' | ';' | '\\'))
  {
    return Err(AppError::validation("邮箱地址包含非法字符"));
  }

  let Some((local, domain)) = trimmed.split_once('@') else {
    return Err(AppError::validation("请输入有效的邮箱地址"));
  };
  if domain.contains('@') {
    return Err(AppError::validation("请输入有效的邮箱地址"));
  }
  if local.is_empty() || local.len() > MAX_LOCAL_LEN {
    return Err(AppError::validation("请输入有效的邮箱地址"));
  }
  if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
    return Err(AppError::validation("请输入有效的邮箱地址"));
  }
  if !local.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-/=?^_`{|}~.".contains(&b)) {
    return Err(AppError::validation("请输入有效的邮箱地址"));
  }

  if domain.is_empty() || domain.len() > MAX_DOMAIN_LEN || !domain.contains('.') {
    return Err(AppError::validation("请输入有效的邮箱域名"));
  }
  let labels: Vec<&str> = domain.split('.').collect();
  if labels.len() < 2 {
    return Err(AppError::validation("请输入有效的邮箱域名"));
  }
  for label in &labels {
    if label.is_empty()
      || label.len() > 63
      || label.starts_with('-')
      || label.ends_with('-')
      || !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
      return Err(AppError::validation("请输入有效的邮箱域名"));
    }
  }
  let tld = labels.last().copied().unwrap_or("");
  if tld.len() < 2 || !tld.bytes().all(|b| b.is_ascii_alphabetic()) {
    return Err(AppError::validation("请输入有效的邮箱域名"));
  }

  let normalized = format!("{}@{}", local.to_ascii_lowercase(), domain.to_ascii_lowercase());
  if normalized.parse::<lettre::message::Mailbox>().is_err() {
    return Err(AppError::validation("请输入有效的邮箱地址"));
  }
  Ok(normalized)
}

/// Normalize a user-entered 6-digit OTP code (ignoring surrounding or grouping spaces).
pub fn normalize_otp_code(raw: &str, lang: Language) -> AppResult<String> {
  let digits: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
  if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_digit()) {
    return Err(AppError::validation(
      lang.pick("请输入 6 位数字验证码", "Please enter the 6-digit verification code"),
    ));
  }
  Ok(digits)
}

/// Derive a privacy-safe default nickname from a normalized email address.
///
/// - Never exposes `@domain`.
/// - Masks middle digits when the local part is all numeric and at least 7
///   digits long (protecting QQ numbers and mobile-number mailboxes).
/// - Sanitizes and caps ordinary local parts at 32 characters.
pub fn default_nickname_from_email(normalized_email: &str) -> String {
  let local = normalized_email.split('@').next().unwrap_or("");
  if local.len() >= 7 && local.bytes().all(|b| b.is_ascii_digit()) {
    let len = local.len();
    if len >= 11 {
      return format!("{}****{}", &local[..3], &local[len - 4..]);
    }
    if len >= 8 {
      return format!("{}***{}", &local[..3], &local[len - 3..]);
    }
    return format!("{}***{}", &local[..2], &local[len - 2..]);
  }

  let cleaned: String =
    local.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')).collect();
  let trimmed = cleaned.trim_matches(|c| matches!(c, '.' | '-' | '_'));
  let capped: String = trimmed.chars().take(MAX_NICKNAME_LEN).collect();
  if capped.is_empty() {
    "user".to_string()
  } else {
    capped
  }
}

/// Mask an email address for safe structured logging (never logs raw local part).
pub fn mask_email_for_log(normalized_email: &str) -> String {
  let Some((local, domain)) = normalized_email.split_once('@') else {
    return "***".to_string();
  };
  let prefix: String = local.chars().take(2).collect();
  format!("{prefix}***@{domain}")
}

/// Pure RFC 2104 HMAC-SHA256 using workspace `sha2::Sha256` (zero extra crates).
pub(crate) fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
  const BLOCK_SIZE: usize = 64;
  let mut k0 = [0u8; BLOCK_SIZE];
  if key.len() > BLOCK_SIZE {
    let hashed = Sha256::digest(key);
    k0[..32].copy_from_slice(&hashed);
  } else {
    k0[..key.len()].copy_from_slice(key);
  }

  let mut ipad = [0x36u8; BLOCK_SIZE];
  let mut opad = [0x5cu8; BLOCK_SIZE];
  for i in 0..BLOCK_SIZE {
    ipad[i] ^= k0[i];
    opad[i] ^= k0[i];
  }

  let mut inner = Sha256::new();
  inner.update(ipad);
  inner.update(data);
  let inner_digest = inner.finalize();

  let mut outer = Sha256::new();
  outer.update(opad);
  outer.update(inner_digest);
  let outer_digest = outer.finalize();

  let mut out = [0u8; 32];
  out.copy_from_slice(&outer_digest);
  out
}

fn hex_encode(bytes: &[u8]) -> String {
  let mut s = String::with_capacity(bytes.len() * 2);
  for &b in bytes {
    use std::fmt::Write as _;
    let _ = write!(&mut s, "{b:02x}");
  }
  s
}

/// Constant-time byte-slice comparison to avoid timing side channels.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
  if a.len() != b.len() {
    return false;
  }
  let mut diff = 0u8;
  for (&x, &y) in a.iter().zip(b.iter()) {
    diff |= x ^ y;
  }
  diff == 0
}

fn derive_otp_hmac_key() -> [u8; 32] {
  crypto::derive_domain_key(OTP_HMAC_DOMAIN_TAG)
}

/// Domain-separated HMAC-SHA256 hex digest of an OTP code using an explicit key.
pub fn hash_otp_code_with_key(
  key: &[u8; 32],
  purpose: OtpPurpose,
  normalized_email: &str,
  code: &str,
) -> String {
  let payload = format!("email-otp-v1:{}:{}:{}", purpose.as_str(), normalized_email, code);
  hex_encode(&hmac_sha256(key, payload.as_bytes()))
}

/// Domain-separated HMAC-SHA256 hex digest of an OTP code using the runtime key.
pub fn hash_otp_code(purpose: OtpPurpose, normalized_email: &str, code: &str) -> String {
  hash_otp_code_with_key(&derive_otp_hmac_key(), purpose, normalized_email, code)
}

/// Keyed hash of a client IP string for hourly DB rate limiting without storing raw IPs.
pub fn hash_client_ip_with_key(key: &[u8; 32], client_ip: &str) -> String {
  let payload = format!("email-otp-ip-v1:{}", client_ip.trim());
  hex_encode(&hmac_sha256(key, payload.as_bytes()))
}

pub fn hash_client_ip(client_ip: &str) -> String {
  hash_client_ip_with_key(&derive_otp_hmac_key(), client_ip)
}

/// Generate a cryptographically secure 6-digit OTP code from `OsRng`.
pub fn generate_otp_code() -> String {
  use rand::{rngs::OsRng, Rng, TryRngCore};
  let n: u32 = OsRng.unwrap_err().random_range(0u32..1_000_000);
  format!("{n:06}")
}

fn sanitize_header_text(raw: &str) -> String {
  raw.chars().filter(|c| !matches!(c, '\r' | '\n')).collect::<String>().trim().to_string()
}

fn escape_html(raw: &str) -> String {
  let mut out = String::with_capacity(raw.len());
  for c in raw.chars() {
    match c {
      '&' => out.push_str("&amp;"),
      '<' => out.push_str("&lt;"),
      '>' => out.push_str("&gt;"),
      '"' => out.push_str("&quot;"),
      '\'' => out.push_str("&#39;"),
      _ => out.push(c),
    }
  }
  out
}

/// Render `(subject, plain_text_body, html_body)` for a verification code email.
pub fn render_otp_email(
  site_name: &str,
  lang: Language,
  purpose: OtpPurpose,
  code: &str,
) -> (String, String, String) {
  let clean_site = sanitize_header_text(site_name);
  let display_site = if clean_site.is_empty() { "DioxusPress" } else { clean_site.as_str() };
  let escaped_site = escape_html(display_site);
  let escaped_code = escape_html(code);
  let ttl_minutes = OTP_TTL_SECS / 60;

  let (subject, heading, lead, expire_note, ignore_note) = match (lang, purpose) {
    (Language::Zh, OtpPurpose::Login) => (
      format!("[{display_site}] 登录验证码：{code}"),
      format!("{escaped_site} 登录验证码"),
      "您正在通过邮箱验证码登录或注册账号，请在页面中输入以下 6 位验证码：",
      format!("验证码在 {ttl_minutes} 分钟内有效，且仅可使用一次。"),
      "如果这不是您本人的操作，请直接忽略本邮件，您的账号安全不会受到影响。",
    ),
    (Language::Zh, OtpPurpose::Bind) => (
      format!("[{display_site}] 绑定邮箱验证码：{code}"),
      format!("{escaped_site} 绑定邮箱验证"),
      "您正在将此邮箱绑定到当前账号，请在页面中输入以下 6 位验证码完成验证：",
      format!("验证码在 {ttl_minutes} 分钟内有效，且仅可使用一次。"),
      "如果这不是您本人的操作，请忽略本邮件，切勿将验证码告知他人。",
    ),
    (Language::En, OtpPurpose::Login) => (
      format!("[{display_site}] Your sign-in code: {code}"),
      format!("Sign in to {escaped_site}"),
      "Enter the following 6-digit verification code to sign in or create your account:",
      format!("This code expires in {ttl_minutes} minutes and can only be used once."),
      "If you did not request this email, you can safely ignore it.",
    ),
    (Language::En, OtpPurpose::Bind) => (
      format!("[{display_site}] Verify your email: {code}"),
      format!("Link email to {escaped_site}"),
      "Enter the following 6-digit verification code to link this email address to your account:",
      format!("This code expires in {ttl_minutes} minutes and can only be used once."),
      "If you did not request this email, you can safely ignore it and never share this code.",
    ),
  };

  let text_body = format!("{display_site}\n\n{lead}\n\n{code}\n\n{expire_note}\n{ignore_note}\n");

  let html_body = format!(
    r#"<!DOCTYPE html>
<html lang="{html_lang}">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"></head>
<body style="margin:0;padding:24px;background-color:#f4f6f8;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;color:#111827;">
  <div style="max-width:480px;margin:0 auto;background:#ffffff;border:1px solid #e5e7eb;border-radius:12px;padding:32px;">
    <h1 style="margin:0 0 12px;font-size:20px;line-height:1.4;color:#111827;">{heading}</h1>
    <p style="margin:0 0 20px;font-size:14px;line-height:1.6;color:#4b5563;">{lead}</p>
    <div style="margin:0 0 20px;padding:16px;background:#f9fafb;border:1px solid #e5e7eb;border-radius:10px;text-align:center;font-family:ui-monospace,SFMono-Regular,Menlo,Monaco,Consolas,monospace;font-size:32px;font-weight:700;letter-spacing:8px;color:#111827;">{escaped_code}</div>
    <p style="margin:0 0 8px;font-size:13px;line-height:1.6;color:#4b5563;">{expire_note}</p>
    <p style="margin:0;font-size:12px;line-height:1.6;color:#6b7280;">{ignore_note}</p>
  </div>
</body>
</html>"#,
    html_lang = lang.pick("zh-CN", "en"),
  );

  (subject, text_body, html_body)
}

/// Core passwordless email OTP workflow service (DB + SMTP).
pub struct EmailOtpService;

impl EmailOtpService {
  /// Validate email, enforce cooldown and hourly limits, issue a fresh hashed
  /// OTP code, and deliver it via SMTP.
  #[allow(clippy::too_many_arguments)]
  pub async fn request_code(
    db: &DatabaseConnection,
    mailer_cfg: &MailerConfig,
    site_name: &str,
    lang: Language,
    raw_email: &str,
    purpose: OtpPurpose,
    bind_user_id: Option<i32>,
    client_ip: &str,
  ) -> AppResult<SendOtpOutcome> {
    let email = normalize_and_validate_email(raw_email)?;
    let now = Utc::now().fixed_offset();

    if purpose == OtpPurpose::Bind {
      let uid = bind_user_id
        .ok_or_else(|| AppError::auth(lang.pick("请先登录", "Please sign in first")))?;
      check_bind_preconditions(db, uid, &email, lang).await?;
    }

    // 1. Per-email 60-second cooldown
    if let Some(latest) = email_otp_code::Entity::find()
      .filter(email_otp_code::Column::Email.eq(&email))
      .order_by_desc(email_otp_code::Column::CreatedAt)
      .one(db)
      .await?
    {
      let elapsed = now.signed_duration_since(latest.created_at).num_seconds();
      if elapsed < RESEND_COOLDOWN_SECS {
        let wait = (RESEND_COOLDOWN_SECS - elapsed).clamp(1, RESEND_COOLDOWN_SECS);
        let msg = match lang {
          Language::Zh => format!("发送过于频繁，请 {wait} 秒后再试"),
          Language::En => format!("Please wait {wait} seconds before requesting another code"),
        };
        return Err(AppError::validation(msg));
      }
    }

    // 2. Per-email 1-hour quota
    let one_hour_ago = now - Duration::hours(1);
    let email_count = email_otp_code::Entity::find()
      .filter(email_otp_code::Column::Email.eq(&email))
      .filter(email_otp_code::Column::CreatedAt.gt(one_hour_ago))
      .count(db)
      .await?;
    if email_count >= MAX_SENDS_PER_EMAIL_PER_HOUR {
      return Err(AppError::validation(lang.pick(
        "该邮箱请求验证码次数过多，请 1 小时后再试",
        "Too many verification codes requested for this email. Please try again in an hour.",
      )));
    }

    // 3. Per-IP-hash 1-hour quota
    let ip_hash = hash_client_ip(client_ip);
    let ip_count = email_otp_code::Entity::find()
      .filter(email_otp_code::Column::IpHash.eq(&ip_hash))
      .filter(email_otp_code::Column::CreatedAt.gt(one_hour_ago))
      .count(db)
      .await?;
    if ip_count >= MAX_SENDS_PER_IP_PER_HOUR {
      return Err(AppError::validation(lang.pick(
        "当前网络请求验证码过于频繁，请稍后再试",
        "Too many verification requests from your network. Please try again later.",
      )));
    }

    // 4. Opportunistic cleanup of stale expired rows (> 24h old)
    let cleanup_before = now - Duration::hours(CLEANUP_AGE_HOURS);
    if let Err(err) = email_otp_code::Entity::delete_many()
      .filter(email_otp_code::Column::ExpiresAt.lt(cleanup_before))
      .exec(db)
      .await
    {
      tracing::warn!(error = %err, "email_otp: opportunistic cleanup failed");
    }

    // 5. Invalidate prior unconsumed codes for (email, purpose) and insert fresh hash
    let code = generate_otp_code();
    let code_hash = hash_otp_code(purpose, &email, &code);
    let expires_at = now + Duration::seconds(OTP_TTL_SECS);

    let txn = db.begin().await?;
    email_otp_code::Entity::update_many()
      .col_expr(email_otp_code::Column::ConsumedAt, Expr::value(now))
      .filter(email_otp_code::Column::Email.eq(&email))
      .filter(email_otp_code::Column::Purpose.eq(purpose.as_str()))
      .filter(email_otp_code::Column::ConsumedAt.is_null())
      .exec(&txn)
      .await?;

    let inserted = email_otp_code::Entity::insert(email_otp_code::ActiveModel {
      email: Set(email.clone()),
      purpose: Set(purpose.as_str().to_string()),
      user_id: Set(if purpose == OtpPurpose::Bind { bind_user_id } else { None }),
      code_hash: Set(code_hash),
      attempts: Set(0),
      ip_hash: Set(ip_hash),
      created_at: Set(now),
      expires_at: Set(expires_at),
      consumed_at: Set(None),
      ..Default::default()
    })
    .exec(&txn)
    .await?;
    txn.commit().await?;

    // 6. Send email over SMTP; on relay error mark code consumed so it cannot be guessed
    let (subject, text_body, html_body) = render_otp_email(site_name, lang, purpose, &code);
    if let Err(err) =
      mailer::send_multipart_html(mailer_cfg, &email, &subject, text_body, html_body).await
    {
      tracing::error!(
        error = %err,
        email = %mask_email_for_log(&email),
        purpose = purpose.as_str(),
        "email_otp: SMTP delivery failed"
      );
      let _ = email_otp_code::Entity::update_many()
        .col_expr(email_otp_code::Column::ConsumedAt, Expr::value(Utc::now().fixed_offset()))
        .filter(email_otp_code::Column::Id.eq(inserted.last_insert_id))
        .exec(db)
        .await;
      return Err(AppError::other(lang.pick(
        "验证码邮件发送失败，请稍后重试",
        "Failed to send verification email. Please try again later.",
      )));
    }

    tracing::info!(
      email = %mask_email_for_log(&email),
      purpose = purpose.as_str(),
      "email_otp: verification code dispatched"
    );

    Ok(SendOtpOutcome {
      cooldown_secs: RESEND_COOLDOWN_SECS as u64,
      expires_in_secs: OTP_TTL_SECS as u64,
    })
  }

  /// Verify a `"login"` OTP code, atomically consume it, and sign in or create
  /// the user via `sync_user_identity` (inheriting ban checks & atomic creation).
  pub async fn verify_and_login(
    db: &DatabaseConnection,
    raw_email: &str,
    raw_code: &str,
    lang: Language,
  ) -> AppResult<user::Model> {
    let email = normalize_and_validate_email(raw_email)?;
    consume_verified_code(db, &email, OtpPurpose::Login, None, raw_code, lang).await?;
    let nickname = default_nickname_from_email(&email);
    sync_user_identity(db, EMAIL_PROVIDER_ID, email, nickname, None).await
  }

  /// Verify a `"bind"` OTP code pinned to `user_id`, atomically consume it, and
  /// link `user_identities(provider = "email", provider_uid = email)` to `user_id`.
  pub async fn verify_and_bind(
    db: &DatabaseConnection,
    user_id: i32,
    raw_email: &str,
    raw_code: &str,
    lang: Language,
  ) -> AppResult<String> {
    let email = normalize_and_validate_email(raw_email)?;
    consume_verified_code(db, &email, OtpPurpose::Bind, Some(user_id), raw_code, lang).await?;

    let txn = db.begin().await?;
    let db_user = user::Entity::find_by_id(user_id)
      .one(&txn)
      .await?
      .ok_or_else(|| AppError::auth(lang.pick("用户不存在", "Account not found")))?;
    if db_user.is_banned() {
      return Err(AppError::auth(lang.pick("账号已被封禁", "Account has been suspended")));
    }

    // Re-check inside transaction for race safety
    if let Some(existing) = user_identity::Entity::find()
      .filter(user_identity::Column::Provider.eq(EMAIL_PROVIDER_ID))
      .filter(user_identity::Column::ProviderUid.eq(&email))
      .one(&txn)
      .await?
    {
      if existing.user_id == user_id {
        txn.commit().await?;
        return Ok(email);
      }
      return Err(AppError::validation(lang.pick(
        "该邮箱已被其他账号绑定",
        "This email address is already linked to another account",
      )));
    }

    if user_identity::Entity::find()
      .filter(user_identity::Column::UserId.eq(user_id))
      .filter(user_identity::Column::Provider.eq(EMAIL_PROVIDER_ID))
      .one(&txn)
      .await?
      .is_some()
    {
      return Err(AppError::validation(
        lang.pick("当前账号已绑定邮箱", "Your account already has a linked email address"),
      ));
    }

    let insert_res = user_identity::Entity::insert(user_identity::ActiveModel {
      user_id: Set(user_id),
      provider: Set(EMAIL_PROVIDER_ID.to_string()),
      provider_uid: Set(email.clone()),
      created_at: Set(Utc::now().fixed_offset()),
      ..Default::default()
    })
    .exec(&txn)
    .await;

    match insert_res {
      Ok(_) => {
        txn.commit().await?;
        tracing::info!(
          user_id,
          email = %mask_email_for_log(&email),
          "email_otp: email linked to existing account"
        );
        Ok(email)
      }
      Err(err) if matches!(err.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
        Err(AppError::validation(lang.pick(
          "该邮箱已被其他账号绑定",
          "This email address is already linked to another account",
        )))
      }
      Err(err) => Err(AppError::Db(err)),
    }
  }
}

async fn check_bind_preconditions(
  db: &DatabaseConnection,
  user_id: i32,
  normalized_email: &str,
  lang: Language,
) -> AppResult<()> {
  if let Some(existing) = user_identity::Entity::find()
    .filter(user_identity::Column::Provider.eq(EMAIL_PROVIDER_ID))
    .filter(user_identity::Column::ProviderUid.eq(normalized_email))
    .one(db)
    .await?
  {
    if existing.user_id == user_id {
      return Err(AppError::validation(
        lang.pick("当前账号已绑定该邮箱", "This email address is already linked to your account"),
      ));
    }
    return Err(AppError::validation(
      lang
        .pick("该邮箱已被其他账号绑定", "This email address is already linked to another account"),
    ));
  }

  if user_identity::Entity::find()
    .filter(user_identity::Column::UserId.eq(user_id))
    .filter(user_identity::Column::Provider.eq(EMAIL_PROVIDER_ID))
    .one(db)
    .await?
    .is_some()
  {
    return Err(AppError::validation(lang.pick(
      "当前账号已绑定邮箱，暂不支持重复绑定",
      "Your account already has a linked email address",
    )));
  }
  Ok(())
}

async fn consume_verified_code(
  db: &DatabaseConnection,
  normalized_email: &str,
  purpose: OtpPurpose,
  expected_user_id: Option<i32>,
  raw_code: &str,
  lang: Language,
) -> AppResult<()> {
  let code = normalize_otp_code(raw_code, lang)?;
  let now = Utc::now().fixed_offset();

  let mut query = email_otp_code::Entity::find()
    .filter(email_otp_code::Column::Email.eq(normalized_email))
    .filter(email_otp_code::Column::Purpose.eq(purpose.as_str()))
    .filter(email_otp_code::Column::ConsumedAt.is_null())
    .filter(email_otp_code::Column::ExpiresAt.gt(now));

  if let Some(uid) = expected_user_id {
    query = query.filter(email_otp_code::Column::UserId.eq(uid));
  } else {
    query = query.filter(email_otp_code::Column::UserId.is_null());
  }

  let Some(record) = query.order_by_desc(email_otp_code::Column::CreatedAt).one(db).await? else {
    return Err(AppError::auth(lang.pick(
      "验证码错误或已过期，请重新获取",
      "Verification code is invalid or expired. Please request a new code.",
    )));
  };

  if record.attempts >= MAX_VERIFY_ATTEMPTS {
    let _ = email_otp_code::Entity::update_many()
      .col_expr(email_otp_code::Column::ConsumedAt, Expr::value(now))
      .filter(email_otp_code::Column::Id.eq(record.id))
      .filter(email_otp_code::Column::ConsumedAt.is_null())
      .exec(db)
      .await;
    return Err(AppError::auth(lang.pick(
      "验证码错误次数过多，请重新获取",
      "Too many invalid attempts. Please request a new verification code.",
    )));
  }

  let expected_hash = hash_otp_code(purpose, normalized_email, &code);
  if !constant_time_eq(record.code_hash.as_bytes(), expected_hash.as_bytes()) {
    let next_attempts = record.attempts.saturating_add(1);
    let mut update = email_otp_code::Entity::update_many()
      .col_expr(
        email_otp_code::Column::Attempts,
        Expr::col(email_otp_code::Column::Attempts).add(1),
      )
      .filter(email_otp_code::Column::Id.eq(record.id))
      .filter(email_otp_code::Column::ConsumedAt.is_null());
    if next_attempts >= MAX_VERIFY_ATTEMPTS {
      update = update.col_expr(email_otp_code::Column::ConsumedAt, Expr::value(now));
    }
    let _ = update.exec(db).await;

    if next_attempts >= MAX_VERIFY_ATTEMPTS {
      return Err(AppError::auth(lang.pick(
        "验证码错误次数过多，请重新获取",
        "Too many invalid attempts. Please request a new verification code.",
      )));
    }
    return Err(AppError::auth(
      lang.pick("验证码错误或已过期", "Invalid or expired verification code"),
    ));
  }

  // Atomic single-use consume guarded against concurrent replay and lockout races
  let res = email_otp_code::Entity::update_many()
    .col_expr(email_otp_code::Column::ConsumedAt, Expr::value(now))
    .filter(email_otp_code::Column::Id.eq(record.id))
    .filter(email_otp_code::Column::ConsumedAt.is_null())
    .filter(email_otp_code::Column::Attempts.lt(MAX_VERIFY_ATTEMPTS))
    .filter(email_otp_code::Column::ExpiresAt.gt(now))
    .exec(db)
    .await?;

  if res.rows_affected != 1 {
    return Err(AppError::auth(lang.pick(
      "验证码已使用或已过期，请重新获取",
      "Verification code has already been used or expired.",
    )));
  }

  Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
  use super::*;

  #[test]
  fn rfc4231_hmac_sha256_test_vectors() {
    // Test Case 1
    let key1 = [0x0bu8; 20];
    assert_eq!(
      hex_encode(&hmac_sha256(&key1, b"Hi There")),
      "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );

    // Test Case 2
    assert_eq!(
      hex_encode(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
      "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );

    // Test Case 3
    let key3 = [0xaau8; 20];
    let data3 = [0xddu8; 50];
    assert_eq!(
      hex_encode(&hmac_sha256(&key3, &data3)),
      "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe"
    );

    // Test Case 6 (key longer than block size 64 -> 131 bytes)
    let key6 = [0xaau8; 131];
    assert_eq!(
      hex_encode(&hmac_sha256(&key6, b"Test Using Larger Than Block-Size Key - Hash Key First")),
      "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
    );
  }

  #[test]
  fn constant_time_eq_checks_exact_bytes() {
    assert!(constant_time_eq(b"abcdef01", b"abcdef01"));
    assert!(!constant_time_eq(b"abcdef01", b"abcdef02"));
    assert!(!constant_time_eq(b"abcdef", b"abcdef01"));
  }

  #[test]
  fn normalize_email_accepts_valid_and_lowercases() {
    assert_eq!(
      normalize_and_validate_email("  Alice.Dev+rust@Example.COM  ").unwrap(),
      "alice.dev+rust@example.com"
    );
    assert_eq!(normalize_and_validate_email("123456789@QQ.com").unwrap(), "123456789@qq.com");
  }

  #[test]
  fn normalize_email_rejects_malformed_and_header_injection() {
    let invalid = [
      "",
      "   ",
      "plain-string",
      "a@b@c.com",
      "@example.com",
      "user@",
      "user@localhost",
      ".user@example.com",
      "user.@example.com",
      "u..ser@example.com",
      "user@-example.com",
      "user@example-.com",
      "user@example.c",
      "user@example.123",
      "user@example.com\r\nBcc: evil@attacker.com",
      "user\n@example.com",
      "Alice <alice@example.com>",
      "user name@example.com",
    ];
    for bad in invalid {
      assert!(normalize_and_validate_email(bad).is_err(), "should reject {bad:?}");
    }

    let long_local = format!("{}@example.com", "a".repeat(65));
    assert!(normalize_and_validate_email(&long_local).is_err());

    let long_total = format!("{}@{}.com", "a".repeat(60), "b".repeat(200));
    assert!(normalize_and_validate_email(&long_total).is_err());
  }

  #[test]
  fn default_nickname_masks_numeric_mailboxes_and_sanitizes_regular_ones() {
    // 11-digit mobile mailbox
    assert_eq!(default_nickname_from_email("13812345678@163.com"), "138****5678");
    // 9-digit QQ mailbox
    assert_eq!(default_nickname_from_email("123456789@qq.com"), "123***789");
    // 7-digit short QQ mailbox
    assert_eq!(default_nickname_from_email("1234567@qq.com"), "12***67");
    // Short numeric (< 7) stays readable
    assert_eq!(default_nickname_from_email("123456@qq.com"), "123456");
    // Normal email strips domain and keeps safe chars
    assert_eq!(default_nickname_from_email("hal.chen+test@example.com"), "hal.chentest");
    // Very long prefix capped at 32 chars
    let long_email = format!("{}@example.com", "a".repeat(50));
    assert_eq!(default_nickname_from_email(&long_email).len(), MAX_NICKNAME_LEN);
    // Symbols-only local part falls back to "user"
    assert_eq!(default_nickname_from_email("+++@example.com"), "user");
  }

  #[test]
  fn mask_email_for_log_never_exposes_full_local_part() {
    assert_eq!(mask_email_for_log("13812345678@qq.com"), "13***@qq.com");
    assert_eq!(mask_email_for_log("a@example.com"), "a***@example.com");
  }

  #[test]
  fn normalize_otp_code_validates_six_digits() {
    assert_eq!(normalize_otp_code(" 123 456 ", Language::Zh).unwrap(), "123456");
    assert!(normalize_otp_code("12345", Language::Zh).is_err());
    assert!(normalize_otp_code("1234567", Language::En).is_err());
    assert!(normalize_otp_code("12a456", Language::En).is_err());
  }

  #[test]
  fn generate_otp_code_produces_six_digits() {
    let mut seen = std::collections::HashSet::new();
    for _ in 0..20 {
      let c = generate_otp_code();
      assert_eq!(c.len(), 6);
      assert!(c.bytes().all(|b| b.is_ascii_digit()));
      seen.insert(c);
    }
    assert!(seen.len() > 1, "OsRng codes should not be constant");
  }

  #[test]
  fn hash_otp_code_is_domain_and_purpose_separated() {
    let key_a = [0x11u8; 32];
    let key_b = [0x22u8; 32];
    let h_login = hash_otp_code_with_key(&key_a, OtpPurpose::Login, "a@example.com", "123456");
    let h_bind = hash_otp_code_with_key(&key_a, OtpPurpose::Bind, "a@example.com", "123456");
    let h_other_email =
      hash_otp_code_with_key(&key_a, OtpPurpose::Login, "b@example.com", "123456");
    let h_other_key = hash_otp_code_with_key(&key_b, OtpPurpose::Login, "a@example.com", "123456");

    assert_eq!(h_login.len(), 64);
    assert_ne!(h_login, h_bind);
    assert_ne!(h_login, h_other_email);
    assert_ne!(h_login, h_other_key);
  }

  #[test]
  fn validate_nickname_checks_bounds_and_control_chars() {
    assert_eq!(validate_nickname("  Rustacean  ", Language::En).unwrap(), "Rustacean");
    assert_eq!(validate_nickname("小铁锈", Language::Zh).unwrap(), "小铁锈");
    assert!(validate_nickname("   ", Language::Zh).is_err());
    assert!(validate_nickname(&"a".repeat(33), Language::En).is_err());
    assert!(validate_nickname("bad\nname", Language::En).is_err());
  }

  #[test]
  fn render_otp_email_renders_bilingual_and_escapes_site_name() {
    let (subj_zh, text_zh, html_zh) =
      render_otp_email("Rust <in> Everything\r\n", Language::Zh, OtpPurpose::Login, "849201");
    assert!(!subj_zh.contains('\r') && !subj_zh.contains('\n'));
    assert!(subj_zh.contains("849201"));
    assert!(text_zh.contains("849201"));
    assert!(html_zh.contains("Rust &lt;in&gt; Everything"));
    assert!(!html_zh.contains("Rust <in> Everything"));

    let (subj_en, text_en, html_en) =
      render_otp_email("DioxusPress", Language::En, OtpPurpose::Bind, "004219");
    assert!(subj_en.contains("Verify your email"));
    assert!(text_en.contains("004219"));
    assert!(html_en.contains("Link email to DioxusPress"));
  }
}
