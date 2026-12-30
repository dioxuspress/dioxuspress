#[cfg(all(feature = "server", feature = "accounts"))]
pub mod auth_routes;
#[cfg(feature = "server")]
pub mod body_limit;
#[cfg(feature = "server")]
pub mod conditional_cache;
#[cfg(feature = "server")]
pub mod csrf;
#[cfg(feature = "server")]
pub mod health;
#[cfg(feature = "server")]
pub mod hot_reload;
#[cfg(feature = "server")]
pub mod pay_routes;
#[cfg(feature = "server")]
pub mod rate_limit;
#[cfg(feature = "server")]
pub mod security;
#[cfg(feature = "server")]
pub mod seo;
#[cfg(feature = "server")]
pub mod static_assets;

#[cfg(feature = "accounts")]
use app_core::session::SessionUser;
#[cfg(feature = "server")]
use app_core::settings::SiteConfig;
#[cfg(feature = "server")]
use app_core::utils::{content_dir, get_asset_root, site_json_path};
use dioxus::fullstack::{post, ServerFnError};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

// ========== 辅助：从 FullstackContext 读取 Cookie 中的用户 ==========

/// server-only: 从当前请求上下文的 Cookie 中解析 SessionUser
#[cfg(all(feature = "server", feature = "accounts"))]
fn current_session_user() -> Option<SessionUser> {
  app_core::session::current_session_user()
}

/// server-only: 读当前请求 Cookie 头中指定 key 的值（Phase 3.1 主题覆盖用）。
/// 使用 `get_all("cookie")` 兼容 HTTP/2 多条 `cookie` 头（RFC 9113 §8.2.3）。
#[cfg(feature = "server")]
fn read_request_cookie(name: &str) -> Option<String> {
  use dioxus::fullstack::FullstackContext;
  let ctx = FullstackContext::current()?;
  let parts = ctx.parts_mut();
  let found = parts
    .headers
    .get_all("cookie")
    .iter()
    .filter_map(|v| v.to_str().ok())
    .flat_map(|raw| raw.split(';'))
    .find_map(|pair| {
      let (k, v) = pair.trim().split_once('=')?;
      (k == name && !v.is_empty()).then(|| v.to_string())
    });
  drop(parts);
  found
}

/// Cookie 名（Phase 3.1）：存储用户选择的主题 id。
#[cfg(feature = "server")]
pub const THEME_COOKIE_NAME: &str = "site_theme";

// ========== 主题 ==========

/// 主题切换菜单及预览卡片的一项。前端 `ThemePicker` 与 `ThemeShowcase` 复用。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeInfo {
  /// 内置主题 id，也是 cookie 存储的值。
  pub id: String,
  pub label: String,
  /// 风格简述（中文）。
  pub description: String,
  /// 风格简述（英文）。
  pub description_en: String,
  /// 亮色底色色值。
  pub light_bg: String,
  /// 亮色主色色值。
  pub light_primary: String,
  /// 暗色底色色值。
  pub dark_bg: String,
  /// 暗色主色色值。
  pub dark_primary: String,
  /// 是否是本次请求生效的主题。
  pub is_active: bool,
}

#[post("/api/theme/aggregated-css")]
pub async fn get_aggregated_theme_css() -> Result<String, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::engines::theme::resolve_theme_for_site;

    // S10：热路径（每次页面渲染拉主题 CSS）——mtime 缓存读取。
    let config =
      SiteConfig::load_cached(site_json_path().to_str().unwrap_or_default()).unwrap_or_default();
    let cookie = read_request_cookie(THEME_COOKIE_NAME);
    Ok(
      resolve_theme_for_site(&config.theme, &config.available_themes, cookie.as_deref())
        .css
        .to_string(),
    )
  }
  #[cfg(not(feature = "server"))]
  {
    Ok("".to_string())
  }
}

/// 主题切换菜单的选项：按 `site.json::available_themes` 过滤（留空返回全部内置主题），标出当前生效项。
#[post("/api/theme/list")]
pub async fn list_available_themes() -> Result<Vec<ThemeInfo>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::engines::theme::{resolve_available_themes, resolve_theme_for_site};

    let config =
      SiteConfig::load_cached(site_json_path().to_str().unwrap_or_default()).unwrap_or_default();
    let cookie = read_request_cookie(THEME_COOKIE_NAME);
    let active =
      resolve_theme_for_site(&config.theme, &config.available_themes, cookie.as_deref()).id;
    let allowed = resolve_available_themes(&config.theme, &config.available_themes);
    Ok(
      allowed
        .into_iter()
        .map(|t| ThemeInfo {
          id: t.id.to_string(),
          label: t.label.to_string(),
          description: t.description.to_string(),
          description_en: t.description_en.to_string(),
          light_bg: t.light_bg.to_string(),
          light_primary: t.light_primary.to_string(),
          dark_bg: t.dark_bg.to_string(),
          dark_primary: t.dark_primary.to_string(),
          is_active: t.id == active,
        })
        .collect(),
    )
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(vec![])
  }
}

/// 设置访客主题 cookie（覆盖 site.json 的默认主题）。
///
/// 传入空字符串表示“重置”（删除 cookie）；其他值必须是当前站点开放的内置主题 id（SEC-11）。
/// 写 `Set-Cookie: site_theme=...; Path=/; Max-Age=31536000; SameSite=Lax`。
/// 生产环境（`BASE_URL` 以 https 开头）额外附加 `Secure`。
#[post("/api/theme/set")]
pub async fn set_user_theme(id: String) -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::engines::theme::resolve_available_themes;
    use dioxus::fullstack::FullstackContext;

    let config =
      SiteConfig::load_cached(site_json_path().to_str().unwrap_or_default()).unwrap_or_default();
    let allowed = resolve_available_themes(&config.theme, &config.available_themes);

    let trimmed = id.trim();
    let cookie_value = match trimmed {
      "" => "",
      _ => allowed.into_iter().find(|t| t.id == trimmed).map(|t| t.id).ok_or_else(|| {
        ServerFnError::new(format!("主题不存在或未开放: {}", trimmed.escape_debug()))
      })?,
    };

    let secure_flag = std::env::var("BASE_URL")
      .ok()
      .filter(|u| u.starts_with("https://"))
      .map(|_| "; Secure")
      .unwrap_or("");

    // 主题名是非敏感展示偏好，不使用 HttpOnly；前端也会用 document.cookie 兜底写入，
    // 确保随后的主题 CSS 重新请求能立即携带新 cookie，刷新后也能保持选择。
    let header_value = if cookie_value.is_empty() {
      format!("{}=; Path=/; Max-Age=0; SameSite=Lax{}", THEME_COOKIE_NAME, secure_flag)
    } else {
      format!(
        "{}={}; Path=/; Max-Age=31536000; SameSite=Lax{}",
        THEME_COOKIE_NAME, cookie_value, secure_flag
      )
    };

    let parsed: axum::http::HeaderValue =
      header_value.parse().map_err(|e| ServerFnError::new(format!("不合法 Cookie 头: {}", e)))?;
    if let Some(ctx) = FullstackContext::current() {
      ctx.add_response_header(axum::http::header::SET_COOKIE, parsed);
    }
    Ok(())
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = id;
    Ok(())
  }
}

// ========== Auth 辅助 (server-only) ==========

#[cfg(feature = "accounts")]
#[cfg(feature = "server")]
fn build_auth_service() -> (app_core::auth::AuthService, SiteConfig) {
  use app_core::auth::{AuthConfig, AuthService};

  // BASE_URL 未配置时 panic，避免生产环境误用 localhost
  // S9 豁免：与启动门禁同策略，缺失即 panic 是有意的 fail-fast。
  #[allow(clippy::expect_used)]
  let base_url =
    std::env::var("BASE_URL").expect("BASE_URL 未配置，请在环境变量或 .env 中设置 BASE_URL");
  let config = AuthConfig { base_url };
  let site_path = site_json_path();
  // S10：mtime 缓存读取；返回需要 owned，clone 一次（配置体积小）。
  let site_config = site_path
    .to_str()
    .and_then(|p| SiteConfig::load_cached(p).ok())
    .map(|cfg| (*cfg).clone())
    .unwrap_or_default();
  let auth_service = AuthService::new(config);
  (auth_service, site_config)
}

/// URL 里的 provider 段 → site.json 启用的内置 provider。
#[cfg(feature = "accounts")]
#[cfg(feature = "server")]
fn resolve_provider(
  site_config: &SiteConfig,
  provider: &str,
) -> Result<app_core::auth::Provider, app_core::error::AppError> {
  app_core::auth::enabled_providers(site_config)
    .find(|p| p.id() == provider)
    .ok_or_else(|| format!("未启用的登录方式: {}", provider).into())
}

// ========== Auth 端点 ==========

/// Available sign-in options returned to `AuthModal` (email OTP + OAuth providers).
#[cfg(feature = "accounts")]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuthOptions {
  pub email_enabled: bool,
  pub oauth_providers: Vec<app_core::AuthProviderDisplay>,
}

/// Cooldown and TTL metadata returned after dispatching an email OTP code.
#[cfg(feature = "accounts")]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SendOtpResult {
  pub cooldown_secs: u64,
  pub expires_in_secs: u64,
}

/// A single sign-in identity linked to the current authenticated user.
#[cfg(feature = "accounts")]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkedIdentity {
  pub provider: String,
  pub display_label: String,
  pub detail: Option<String>,
  pub created_at: String,
}

/// Account settings payload for `/me/account`.
#[cfg(feature = "accounts")]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MyAccountInfo {
  pub id: i32,
  pub nickname: String,
  pub avatar_url: Option<String>,
  pub role: String,
  pub created_at: String,
  pub email_enabled: bool,
  pub bound_email: Option<String>,
  pub identities: Vec<LinkedIdentity>,
}

#[cfg(all(feature = "server", feature = "accounts"))]
fn parse_auth_lang(raw: Option<&str>, site_config: &SiteConfig) -> app_core::i18n::Language {
  match raw {
    Some("en") => app_core::i18n::Language::En,
    Some("zh") => app_core::i18n::Language::Zh,
    _ => site_config.default_language_enum(),
  }
}

#[cfg(all(feature = "server", feature = "accounts"))]
fn current_client_ip() -> String {
  use dioxus::fullstack::FullstackContext;
  let Some(ctx) = FullstackContext::current() else {
    return "global".to_string();
  };
  let parts = ctx.parts_mut();
  let ip =
    crate::server::rate_limit::client_key_from_headers_and_ext(&parts.headers, &parts.extensions);
  drop(parts);
  ip
}

#[cfg(all(feature = "server", feature = "accounts"))]
fn session_cookie_secure_flag() -> &'static str {
  if std::env::var("BASE_URL").ok().is_some_and(|u| u.starts_with("https://")) {
    "; Secure"
  } else {
    ""
  }
}

#[cfg(all(feature = "server", feature = "accounts"))]
fn attach_session_cookie(jwt_token: &str) -> Result<(), ServerFnError> {
  use dioxus::fullstack::FullstackContext;
  let header_val = format!(
    "session={}; HttpOnly; Path=/; Max-Age=604800; SameSite=Lax{}",
    jwt_token,
    session_cookie_secure_flag()
  );
  let parsed: axum::http::HeaderValue =
    header_val.parse().map_err(|e| ServerFnError::new(format!("Invalid session cookie: {e}")))?;
  if let Some(ctx) = FullstackContext::current() {
    ctx.add_response_header(axum::http::header::SET_COOKIE, parsed);
  }
  Ok(())
}

#[cfg(all(feature = "server", feature = "accounts"))]
fn attach_clear_session_cookie() -> Result<(), ServerFnError> {
  use dioxus::fullstack::FullstackContext;
  let header_val =
    format!("session=; HttpOnly; Path=/; Max-Age=0; SameSite=Lax{}", session_cookie_secure_flag());
  let parsed: axum::http::HeaderValue =
    header_val.parse().map_err(|e| ServerFnError::new(format!("Invalid session cookie: {e}")))?;
  if let Some(ctx) = FullstackContext::current() {
    ctx.add_response_header(axum::http::header::SET_COOKIE, parsed);
  }
  Ok(())
}

#[cfg(all(feature = "server", feature = "accounts"))]
fn load_active_site_config() -> SiteConfig {
  site_json_path()
    .to_str()
    .and_then(|p| SiteConfig::load_cached(p).ok())
    .map(|cfg| (*cfg).clone())
    .unwrap_or_default()
}

#[cfg(feature = "accounts")]
#[post("/api/auth/providers")]
pub async fn get_auth_providers() -> Result<Vec<app_core::AuthProviderDisplay>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    let (auth_service, site_config) = build_auth_service();
    Ok(auth_service.list_available_providers(&site_config))
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(vec![])
  }
}

/// Return both passwordless email OTP availability (dual-gated) and OAuth providers.
#[cfg(feature = "accounts")]
#[post("/api/auth/options")]
pub async fn get_auth_options() -> Result<AuthOptions, ServerFnError> {
  #[cfg(feature = "server")]
  {
    let (auth_service, site_config) = build_auth_service();
    Ok(AuthOptions {
      email_enabled: app_core::auth::email_auth_enabled(&site_config),
      oauth_providers: auth_service.list_available_providers(&site_config),
    })
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(AuthOptions { email_enabled: false, oauth_providers: vec![] })
  }
}

/// Send a 6-digit passwordless login/registration OTP code to the given email address.
#[cfg(feature = "accounts")]
#[post("/api/auth/email/send")]
pub async fn send_email_otp(
  email: String,
  lang: Option<String>,
) -> Result<SendOtpResult, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::auth::email::{EmailOtpService, OtpPurpose};
    use app_core::db::get_or_init_pool;
    use app_core::mailer::MailerConfig;

    let site_config = load_active_site_config();
    let target_lang = parse_auth_lang(lang.as_deref(), &site_config);
    if !app_core::auth::email_auth_enabled(&site_config) {
      return Err(ServerFnError::new(
        target_lang.pick("邮箱验证码登录未启用", "Email verification sign-in is not enabled"),
      ));
    }
    let mailer_cfg = MailerConfig::from_env().map_err(|_| {
      ServerFnError::new(target_lang.pick("发信服务暂不可用", "Email delivery is not configured"))
    })?;
    let db = get_or_init_pool().await.map_err(app_core::error::AppError::from)?;
    let client_ip = current_client_ip();
    let outcome = EmailOtpService::request_code(
      &db,
      &mailer_cfg,
      site_config.site_name_or_default(),
      target_lang,
      &email,
      OtpPurpose::Login,
      None,
      &client_ip,
    )
    .await?;
    Ok(SendOtpResult {
      cooldown_secs: outcome.cooldown_secs,
      expires_in_secs: outcome.expires_in_secs,
    })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (email, lang);
    Ok(SendOtpResult { cooldown_secs: 60, expires_in_secs: 600 })
  }
}

/// Verify a 6-digit login OTP code, issue the `HttpOnly` JWT session cookie, and return `SessionUser`.
#[cfg(feature = "accounts")]
#[post("/api/auth/email/verify")]
pub async fn verify_email_otp(
  email: String,
  code: String,
  lang: Option<String>,
) -> Result<SessionUser, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::auth::email::EmailOtpService;
    use app_core::auth::ACCOUNT_BANNED_ERROR_CODE;
    use app_core::db::get_or_init_pool;
    use app_core::session::create_jwt;

    let site_config = load_active_site_config();
    let target_lang = parse_auth_lang(lang.as_deref(), &site_config);
    if !app_core::auth::email_auth_enabled(&site_config) {
      return Err(ServerFnError::new(
        target_lang.pick("邮箱验证码登录未启用", "Email verification sign-in is not enabled"),
      ));
    }
    let db = get_or_init_pool().await.map_err(app_core::error::AppError::from)?;
    let user = match EmailOtpService::verify_and_login(&db, &email, &code, target_lang).await {
      Ok(u) => u,
      Err(e) if e.client_message() == ACCOUNT_BANNED_ERROR_CODE => {
        return Err(ServerFnError::new(
          target_lang.pick("该账号已被封禁，无法登录", "This account has been suspended"),
        ));
      }
      Err(e) => return Err(ServerFnError::from(e)),
    };
    let jwt = create_jwt(&user)?;
    attach_session_cookie(&jwt)?;
    Ok(SessionUser {
      id: user.id,
      nickname: user.nickname,
      avatar_url: user.avatar_url,
      role: user.role,
      token_version: user.token_version,
    })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (email, code, lang);
    Err(ServerFnError::new("client stub"))
  }
}

/// Fetch the current verified user's profile and linked sign-in identities for `/me/account`.
#[cfg(feature = "accounts")]
#[post("/api/account/me")]
pub async fn get_my_account() -> Result<MyAccountInfo, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::auth::email::get_account_profile;
    use app_core::db::get_or_init_pool;
    use app_core::session::require_session_verified;

    let session = require_session_verified().await?;
    let db = get_or_init_pool().await.map_err(app_core::error::AppError::from)?;
    let profile = get_account_profile(&db, session.id).await?;
    let site_config = load_active_site_config();
    Ok(MyAccountInfo {
      id: profile.id,
      nickname: profile.nickname,
      avatar_url: profile.avatar_url,
      role: profile.role,
      created_at: profile.created_at,
      email_enabled: app_core::auth::email_auth_enabled(&site_config),
      bound_email: profile.bound_email,
      identities: profile
        .identities
        .into_iter()
        .map(|i| LinkedIdentity {
          provider: i.provider,
          display_label: i.display_label,
          detail: i.detail,
          created_at: i.created_at,
        })
        .collect(),
    })
  }
  #[cfg(not(feature = "server"))]
  {
    Err(ServerFnError::new("client stub"))
  }
}

/// Update the authenticated user's display nickname and refresh their JWT session cookie.
#[cfg(feature = "accounts")]
#[post("/api/account/nickname")]
pub async fn update_my_nickname(
  nickname: String,
  lang: Option<String>,
) -> Result<SessionUser, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::auth::email::update_user_nickname;
    use app_core::db::get_or_init_pool;
    use app_core::session::{create_jwt, require_session_verified};

    let session = require_session_verified().await?;
    let site_config = load_active_site_config();
    let target_lang = parse_auth_lang(lang.as_deref(), &site_config);
    let db = get_or_init_pool().await.map_err(app_core::error::AppError::from)?;
    let updated = update_user_nickname(&db, session.id, &nickname, target_lang).await?;
    let jwt = create_jwt(&updated)?;
    attach_session_cookie(&jwt)?;
    Ok(SessionUser {
      id: updated.id,
      nickname: updated.nickname,
      avatar_url: updated.avatar_url,
      role: updated.role,
      token_version: updated.token_version,
    })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (nickname, lang);
    Err(ServerFnError::new("client stub"))
  }
}

/// Send a 6-digit OTP code to link an email address to the currently signed-in account.
#[cfg(feature = "accounts")]
#[post("/api/account/email/send")]
pub async fn send_bind_email_otp(
  email: String,
  lang: Option<String>,
) -> Result<SendOtpResult, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::auth::email::{EmailOtpService, OtpPurpose};
    use app_core::db::get_or_init_pool;
    use app_core::mailer::MailerConfig;
    use app_core::session::require_session_verified;

    let session = require_session_verified().await?;
    let site_config = load_active_site_config();
    let target_lang = parse_auth_lang(lang.as_deref(), &site_config);
    if !app_core::auth::email_auth_enabled(&site_config) {
      return Err(ServerFnError::new(
        target_lang.pick("邮箱绑定暂未启用", "Email linking is not enabled"),
      ));
    }
    let mailer_cfg = MailerConfig::from_env().map_err(|_| {
      ServerFnError::new(target_lang.pick("发信服务暂不可用", "Email delivery is not configured"))
    })?;
    let db = get_or_init_pool().await.map_err(app_core::error::AppError::from)?;
    let client_ip = current_client_ip();
    let outcome = EmailOtpService::request_code(
      &db,
      &mailer_cfg,
      site_config.site_name_or_default(),
      target_lang,
      &email,
      OtpPurpose::Bind,
      Some(session.id),
      &client_ip,
    )
    .await?;
    Ok(SendOtpResult {
      cooldown_secs: outcome.cooldown_secs,
      expires_in_secs: outcome.expires_in_secs,
    })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (email, lang);
    Ok(SendOtpResult { cooldown_secs: 60, expires_in_secs: 600 })
  }
}

/// Verify a `"bind"` OTP code and attach the email identity to the currently signed-in account.
#[cfg(feature = "accounts")]
#[post("/api/account/email/verify")]
pub async fn verify_bind_email_otp(
  email: String,
  code: String,
  lang: Option<String>,
) -> Result<String, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::auth::email::EmailOtpService;
    use app_core::db::get_or_init_pool;
    use app_core::session::require_session_verified;

    let session = require_session_verified().await?;
    let site_config = load_active_site_config();
    let target_lang = parse_auth_lang(lang.as_deref(), &site_config);
    if !app_core::auth::email_auth_enabled(&site_config) {
      return Err(ServerFnError::new(
        target_lang.pick("邮箱绑定暂未启用", "Email linking is not enabled"),
      ));
    }
    let db = get_or_init_pool().await.map_err(app_core::error::AppError::from)?;
    let bound =
      EmailOtpService::verify_and_bind(&db, session.id, &email, &code, target_lang).await?;
    Ok(bound)
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (email, code, lang);
    Err(ServerFnError::new("client stub"))
  }
}

/// Revoke all sessions across all devices for the current user (`bump_token_version`) and clear cookie.
#[cfg(feature = "accounts")]
#[post("/api/account/revoke-sessions")]
pub async fn revoke_all_my_sessions() -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::db::get_or_init_pool;
    use app_core::session::{bump_token_version, require_session_verified};

    let session = require_session_verified().await?;
    let db = get_or_init_pool().await.map_err(app_core::error::AppError::from)?;
    bump_token_version(&db, session.id).await.map_err(app_core::error::AppError::from)?;
    attach_clear_session_cookie()?;
    tracing::info!(user_id = session.id, "account: revoked all active sessions");
    Ok(())
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(())
  }
}

/// Phase 7.2：准备一次 OAuth 登录，返回 (跳转 URL, 加密后的 cookie value)。
/// 仅供 axum 路由 `/api/auth/login/{provider}` 使用：路由把 cookie value
/// 套上 [`app_core::auth::build_pkce_set_cookie`] 后下发，再 302 到 url。
#[cfg(feature = "accounts")]
#[cfg(feature = "server")]
pub async fn prepare_login_for_provider(
  provider: String,
) -> Result<(String, String), app_core::error::AppError> {
  let (auth_service, site_config) = build_auth_service();
  let provider = resolve_provider(&site_config, &provider)?;
  let (url, payload) = auth_service.prepare_login(provider)?;
  let cookie_value = payload.encode()?;
  Ok((url, cookie_value))
}

/// 内部 auth callback — 仅 server 端调用，返回 (welcome_message, jwt_token)。
/// Phase 7.2：state / verifier 来自浏览器加密 cookie（不再有进程内 HashMap）。
///
/// Phase 7.5 debug 习惯：`#[tracing::instrument]` 自动记录入口 + 退出 +
/// elapsed；`code` skip 以免 OAuth code 进日志，但 code_len 入字段供
/// 联调判定；`provider` / 解密后 cookie 内的 `pkce_cookie.provider`
/// 都已脱敏。
#[cfg(feature = "accounts")]
#[cfg(feature = "server")]
#[tracing::instrument(
  name = "server::auth_callback",
  level = "info",
  skip(code, pkce_cookie),
  fields(
    provider = %provider,
    code_len = code.len(),
    state_match = received_state == pkce_cookie.state,
  ),
  err
)]
pub async fn auth_callback_internal(
  code: String,
  provider: String,
  received_state: String,
  pkce_cookie: app_core::auth::PkceCookiePayload,
) -> Result<(String, String), app_core::error::AppError> {
  use app_core::db::get_or_init_pool;
  use app_core::session::create_jwt;

  let (auth_service, site_config) = build_auth_service();
  let provider = resolve_provider(&site_config, &provider)?;

  tracing::debug!(
    provider = %provider.id(),
    code_len = code.len(),
    state_len = received_state.len(),
    "auth callback received"
  );

  let db = get_or_init_pool().await?;

  let user =
    auth_service.handle_callback(&db, provider, code, &received_state, pkce_cookie).await?;

  let jwt_token = create_jwt(&user)?;
  tracing::info!(user = %user.nickname, "auth callback login success");
  Ok((format!("欢迎回来, {}!", user.nickname), jwt_token))
}

/// 获取当前登录用户 — 前端调用
#[cfg(feature = "accounts")]
#[post("/api/auth/me")]
pub async fn get_current_user() -> Result<Option<SessionUser>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    Ok(current_session_user())
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(None)
  }
}

// ========== 模块开关（Phase 3.4） ==========

/// Phase 3.4：返回当前启用的模块 id 列表。
///
/// `site.json::modules.<id>.enabled = false` 的模块不会出现在结果中。
/// 默认（未在 site.json 显式声明）模块按 [`default_module_specs`] 全开。
///
/// 用例：
/// - 前端 Navbar 决定是否渲染 blog / podcast / cases / forum 等链接
/// - 各页面（`ModuleGate`）根据列表判定是否显示“该模块已停用”占位
#[post("/api/modules/enabled")]
pub async fn enabled_module_ids() -> Result<Vec<String>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    let engine = app_core::engines::module::default_module_engine();
    Ok(engine.enabled_ids())
  }
  #[cfg(not(feature = "server"))]
  {
    // 客户端 fallback：编译进来的模块全开，避免 hydration 闪烁。
    Ok(app_core::engines::module::default_module_specs().into_iter().map(|s| s.id).collect())
  }
}

/// Phase 3.4：单模块开关查询。便于页面级 ModuleGate 调用。
#[post("/api/modules/is-enabled")]
pub async fn is_module_enabled(id: String) -> Result<bool, ServerFnError> {
  #[cfg(feature = "server")]
  {
    let engine = app_core::engines::module::default_module_engine();
    Ok(engine.is_enabled(&id))
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = id;
    Ok(true)
  }
}

// ========== Static Markdown Pages (About / Terms / Privacy / Pricing) ==========

/// Allowed static Markdown page slugs under `pages/<slug>[.en].{mdx,md}`.
pub const STATIC_PAGE_SLUGS: &[&str] = &["about", "terms", "privacy", "pricing"];

/// Strict slug whitelist check that rejects arbitrary paths and traversal sequences.
pub fn is_valid_static_page_slug(slug: &str) -> bool {
  STATIC_PAGE_SLUGS.contains(&slug)
}

/// Map a request path to a whitelisted static page slug.
pub fn static_page_slug_for_path(path: &str) -> Option<&'static str> {
  match path {
    "/about" => Some("about"),
    "/terms" => Some("terms"),
    "/privacy" => Some("privacy"),
    "/pricing" => Some("pricing"),
    _ => None,
  }
}

/// Static Markdown page payload returned by server functions (includes bilingual flag for `hreflang`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StaticPageResponse {
  pub content: String,
  #[serde(default)]
  pub has_bilingual: bool,
}

/// Backward-compatible alias for `/about` callers.
pub type AboutPageResponse = StaticPageResponse;

#[cfg(feature = "server")]
fn find_first_owned_file(dir: &std::path::Path, names: &[String]) -> Option<std::path::PathBuf> {
  names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

#[cfg(feature = "server")]
fn static_page_candidates(slug: &str) -> ([String; 2], [String; 2]) {
  (
    [format!("{slug}.mdx"), format!("{slug}.md")],
    [format!("{slug}.en.mdx"), format!("{slug}.en.md")],
  )
}

/// Select the effective `pages/` directory for `slug`: if `$CONTENT_DIR/pages` defines any
/// `<slug>[.en].{md,mdx}` file, stay strictly within `$CONTENT_DIR/pages` so single-language
/// overrides never fall back to embedded default files for another language.
#[cfg(feature = "server")]
pub(crate) fn select_static_pages_dir(
  slug: &str,
  content_pages: &std::path::Path,
  asset_pages: &std::path::Path,
) -> std::path::PathBuf {
  if !is_valid_static_page_slug(slug) {
    return asset_pages.to_path_buf();
  }
  let (zh, en) = static_page_candidates(slug);
  if find_first_owned_file(content_pages, &zh).is_some()
    || find_first_owned_file(content_pages, &en).is_some()
  {
    content_pages.to_path_buf()
  } else {
    asset_pages.to_path_buf()
  }
}

#[cfg(feature = "server")]
pub(crate) fn active_static_pages_dir(slug: &str) -> std::path::PathBuf {
  select_static_pages_dir(slug, &content_dir("pages"), &get_asset_root().join("pages"))
}

/// Resolve the target file and bilingual flag for a whitelisted static page slug in `pages_dir`.
#[cfg(feature = "server")]
pub(crate) fn resolve_static_page_file_in_dir(
  pages_dir: &std::path::Path,
  slug: &str,
  lang: app_core::i18n::Language,
) -> Option<(std::path::PathBuf, bool)> {
  if !is_valid_static_page_slug(slug) {
    return None;
  }
  let (zh_names, en_names) = static_page_candidates(slug);
  let zh = find_first_owned_file(pages_dir, &zh_names);
  let en = find_first_owned_file(pages_dir, &en_names);
  let has_bilingual = zh.is_some() && en.is_some();
  let chosen = match lang {
    app_core::i18n::Language::En => en.or(zh),
    app_core::i18n::Language::Zh => zh.or(en),
  }?;
  Some((chosen, has_bilingual))
}

/// Return whether a whitelisted static page exists on disk in the active `pages/` directory.
#[cfg(feature = "server")]
pub fn static_page_exists(slug: &str) -> bool {
  if !is_valid_static_page_slug(slug) {
    return false;
  }
  let dir = active_static_pages_dir(slug);
  let (zh, en) = static_page_candidates(slug);
  find_first_owned_file(&dir, &zh).is_some() || find_first_owned_file(&dir, &en).is_some()
}

/// Return whether a whitelisted static page has both default and English companion files.
#[cfg(feature = "server")]
pub fn static_page_is_bilingual(slug: &str) -> bool {
  if !is_valid_static_page_slug(slug) {
    return false;
  }
  let dir = active_static_pages_dir(slug);
  let (zh, en) = static_page_candidates(slug);
  find_first_owned_file(&dir, &zh).is_some() && find_first_owned_file(&dir, &en).is_some()
}

/// Return whether `/about` has both Chinese and English companion files (used by `sitemap.xml`).
#[cfg(feature = "server")]
pub fn about_page_is_bilingual() -> bool {
  static_page_is_bilingual("about")
}

#[cfg(feature = "server")]
fn read_static_page_sync(
  slug: &str,
  lang: Option<&str>,
) -> Result<Option<StaticPageResponse>, ServerFnError> {
  if !is_valid_static_page_slug(slug) {
    return Ok(None);
  }
  let target_lang = match lang {
    Some("en") => app_core::i18n::Language::En,
    Some("zh") => app_core::i18n::Language::Zh,
    _ => SiteConfig::active().default_language_enum(),
  };
  let pages_dir = active_static_pages_dir(slug);
  let Some((target, has_bilingual)) =
    resolve_static_page_file_in_dir(&pages_dir, slug, target_lang)
  else {
    return Ok(None);
  };
  match std::fs::read_to_string(target) {
    Ok(content) => Ok(Some(StaticPageResponse { content, has_bilingual })),
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
    Err(e) => {
      tracing::warn!(slug, error = %e, "static_page: read failed");
      Err(ServerFnError::new(format!("Failed to read static page '{slug}'")))
    }
  }
}

/// Fetch a whitelisted static Markdown page (`about`, `terms`, `privacy`, `pricing`).
#[post("/api/pages/static")]
pub async fn get_static_page(
  slug: String,
  lang: Option<String>,
) -> Result<Option<StaticPageResponse>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    read_static_page_sync(&slug, lang.as_deref())
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (slug, lang);
    Ok(None)
  }
}

/// About page content (backward-compatible endpoint delegating to `get_static_page("about")`).
#[post("/api/pages/about")]
pub async fn get_about_page(
  lang: Option<String>,
) -> Result<Option<AboutPageResponse>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    read_static_page_sync("about", lang.as_deref())
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = lang;
    Ok(None)
  }
}

// ========== 布局 ==========

/// Phase 3.3：返回 `site.json::active_layout`（空字符串回退到 `"classic"`）。
#[post("/api/layout/active")]
pub async fn get_active_layout() -> Result<String, ServerFnError> {
  #[cfg(feature = "server")]
  {
    // S10：mtime 缓存读取（每次布局渲染都会调）。
    let cfg =
      SiteConfig::load_cached(site_json_path().to_str().unwrap_or_default()).unwrap_or_default();
    Ok(cfg.active_layout_or_default().to_string())
  }
  #[cfg(not(feature = "server"))]
  {
    Ok("classic".to_string())
  }
}

#[cfg(all(test, feature = "server"))]
mod tests {
  use super::{
    is_valid_static_page_slug, read_static_page_sync, resolve_static_page_file_in_dir,
    select_static_pages_dir, static_page_slug_for_path,
  };
  use app_core::i18n::Language;

  #[test]
  fn static_page_whitelist_accepts_known_slugs_and_blocks_traversal() {
    for slug in ["about", "terms", "privacy", "pricing"] {
      assert!(is_valid_static_page_slug(slug), "expected allowed slug {slug}");
    }
    for bad in ["", "../site.json", "about/../../Cargo.toml", "secret", "TERMS", "terms.md"] {
      assert!(!is_valid_static_page_slug(bad), "expected rejected slug {bad}");
    }
    assert_eq!(static_page_slug_for_path("/about"), Some("about"));
    assert_eq!(static_page_slug_for_path("/terms"), Some("terms"));
    assert_eq!(static_page_slug_for_path("/privacy"), Some("privacy"));
    assert_eq!(static_page_slug_for_path("/pricing"), Some("pricing"));
    assert_eq!(static_page_slug_for_path("/terms/extra"), None);
    assert_eq!(static_page_slug_for_path("/docs"), None);

    // Non-whitelisted slug must return Ok(None) without reading disk.
    assert_eq!(read_static_page_sync("../Cargo.toml", Some("en")).unwrap(), None);
  }

  #[test]
  fn static_pages_resolve_bilingual_companions_and_isolate_single_lang_overrides() {
    let tmp = std::env::temp_dir().join(format!("dp-static-pages-i18n-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let asset_pages = tmp.join("assets_pages");
    let custom_pages = tmp.join("custom_pages");
    std::fs::create_dir_all(&asset_pages).unwrap();
    std::fs::create_dir_all(&custom_pages).unwrap();

    std::fs::write(asset_pages.join("about.md"), "# 关于").unwrap();
    std::fs::write(asset_pages.join("about.en.md"), "# About").unwrap();

    // 1. No custom about override → uses embedded bilingual directory.
    assert_eq!(select_static_pages_dir("about", &custom_pages, &asset_pages), asset_pages);
    let (en_file, bi1) =
      resolve_static_page_file_in_dir(&asset_pages, "about", Language::En).unwrap();
    assert_eq!(en_file, asset_pages.join("about.en.md"));
    assert!(bi1);
    let (zh_file, bi2) =
      resolve_static_page_file_in_dir(&asset_pages, "about", Language::Zh).unwrap();
    assert_eq!(zh_file, asset_pages.join("about.md"));
    assert!(bi2);

    // 2. Single-language custom about.md must not leak embedded about.en.md.
    std::fs::write(custom_pages.join("about.md"), "# 我的站点").unwrap();
    let chosen_dir = select_static_pages_dir("about", &custom_pages, &asset_pages);
    assert_eq!(chosen_dir, custom_pages);
    let (fallback, bi3) =
      resolve_static_page_file_in_dir(&chosen_dir, "about", Language::En).unwrap();
    assert_eq!(fallback, custom_pages.join("about.md"));
    assert!(!bi3);

    // 3. Compliance pages (terms/privacy/pricing): missing returns None; bilingual resolves per lang.
    assert!(resolve_static_page_file_in_dir(&custom_pages, "terms", Language::En).is_none());
    assert!(resolve_static_page_file_in_dir(&custom_pages, "../secret", Language::En).is_none());
    std::fs::write(custom_pages.join("terms.md"), "# 服务条款").unwrap();
    std::fs::write(custom_pages.join("terms.en.md"), "# Terms").unwrap();
    std::fs::write(custom_pages.join("pricing.en.md"), "# Pricing").unwrap();

    let (terms_en, terms_bi) =
      resolve_static_page_file_in_dir(&custom_pages, "terms", Language::En).unwrap();
    assert_eq!(terms_en, custom_pages.join("terms.en.md"));
    assert!(terms_bi);
    let (pricing_zh, pricing_bi) =
      resolve_static_page_file_in_dir(&custom_pages, "pricing", Language::Zh).unwrap();
    assert_eq!(pricing_zh, custom_pages.join("pricing.en.md"));
    assert!(!pricing_bi);

    let _ = std::fs::remove_dir_all(&tmp);
  }
}
