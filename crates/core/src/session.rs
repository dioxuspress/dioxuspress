use serde::{Deserialize, Serialize};

/// 已知角色取值（与 `init.sql` 默认值保持一致）
pub const ROLE_ADMIN: &str = "admin";
pub const ROLE_MEMBER: &str = "member";
pub const ROLE_GUEST: &str = "guest";

/// 系统支持的全部角色（顺序与 UI 下拉一致）
pub const ALL_ROLES: &[&str] = &[ROLE_ADMIN, ROLE_MEMBER, ROLE_GUEST];

/// 校验任意字符串是否是合法的角色取值
pub fn is_known_role(role: &str) -> bool {
  ALL_ROLES.contains(&role)
}

/// 是否允许执行社区/课程写操作（`guest` 为只读角色）。
pub fn can_write_ugc(role: &str) -> bool {
  matches!(role, ROLE_ADMIN | ROLE_MEMBER)
}

/// 校验 DB 用户记录与当前 JWT 会话是否仍然有效（纯函数，供 `require_session_verified` 单测）。
pub fn check_verified_session_state(
  db_token_version: i32,
  db_banned: bool,
  session_token_version: i32,
) -> Result<(), &'static str> {
  if db_banned {
    return Err("账号已被封禁");
  }
  if db_token_version != session_token_version {
    return Err("会话已失效，请重新登录");
  }
  Ok(())
}

/// 校验 DB 管理员记录与当前 JWT 会话是否仍然有效（纯函数，供 `require_admin` 单测）。
pub fn check_admin_session_state(
  db_role: &str,
  db_token_version: i32,
  db_banned: bool,
  session_token_version: i32,
) -> Result<(), String> {
  if db_banned {
    return Err("账号已被封禁".to_string());
  }
  if db_role != ROLE_ADMIN {
    return Err(format!("管理员权限已撤销（当前角色: {}）", db_role));
  }
  if db_token_version != session_token_version {
    return Err("会话已失效，请重新登录".to_string());
  }
  Ok(())
}

/// 前端全局会话初始化状态（与 `Signal<Option<SessionUser>>` 正交）。
///
/// `accounts` 层在首屏水合后通过 `POST /api/auth/me` 异步拉取登录态；
/// 在拉取返回前保持 `Loading`，避免 `/admin` 等鉴权外壳把「尚未查完」误判为 403。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionLoadState {
  Loading,
  Ready,
}

/// 会话用户信息，前后端共享
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionUser {
  pub id: i32,
  pub nickname: String,
  pub avatar_url: Option<String>,
  pub role: String,
  /// S4（风险 R1）：JWT 签发时的 token 版本。服务端写路径回查 DB
  /// 当前版本，不一致即拒绝（用户被降级/封禁后旧 JWT 立即失效）。
  /// 旧 JWT 无该字段时 default 0，与存量用户的 DB 默认值 0 匹配。
  #[serde(default)]
  pub token_version: i32,
}

impl SessionUser {
  pub fn is_admin(&self) -> bool {
    self.role == ROLE_ADMIN
  }
}

// ---- 以下为 server-only JWT 工具 ----

#[cfg(feature = "server")]
#[derive(Debug, Serialize, Deserialize)]
struct Claims {
  sub: i32,
  nickname: String,
  avatar_url: Option<String>,
  role: String,
  /// S4：token 版本（见 [`SessionUser::token_version`]）。旧 token 无此字段 → 0。
  #[serde(default)]
  tv: i32,
  exp: usize,
}

/// 取出 JWT_SECRET。
/// **安全策略**：未配置 / 空 / 命中 placeholder 子串均直接 panic，避免生产环境
/// 误用默认值。启动时（如 `init_pool` 之后）应主动调用一次以早失败。
#[cfg(feature = "server")]
pub fn get_jwt_secret() -> String {
  match std::env::var("JWT_SECRET") {
    Ok(secret) if !secret.is_empty() => {
      assert_not_placeholder("JWT_SECRET", &secret);
      secret
    }
    Ok(_) => panic!("JWT_SECRET 不能为空，请在环境变量或 .env 中配置（建议 32+ 字符随机字符串）"),
    Err(_) => panic!("JWT_SECRET 未配置，请在环境变量或 .env 中设置 JWT_SECRET"),
  }
}

/// 已知 placeholder 模板片段（来自 `.env.example` 等）。命中即视为未配置真实值。
///
/// 模式选择原则：足够具体以避免误伤真实凭据（例如不直接拒绝 `password` 子串，
/// 因为用户的真实密码完全可能包含 `password` 词根），同时覆盖最常见的占位串。
#[cfg(feature = "server")]
const KNOWN_PLACEHOLDER_FRAGMENTS: &[&str] =
  &["change-me", "changeme", "your-", "<your", "replace-me", "placeholder"];

/// 在配置值里搜索任意已知 placeholder 片段（大小写不敏感）。
///
/// 仅做子串匹配；不强制 schema。允许例如 `BASE_URL=http://127.0.0.1:8080` 这类
/// 本地开发值通过——它们不在 placeholder 列表里。
#[cfg(feature = "server")]
pub fn looks_like_placeholder(value: &str) -> bool {
  let lower = value.to_ascii_lowercase();
  KNOWN_PLACEHOLDER_FRAGMENTS.iter().any(|frag| lower.contains(frag))
}

/// 命中 placeholder 时立即 panic；附带变量名提示运维该改哪个 env。
#[cfg(feature = "server")]
pub fn assert_not_placeholder(env_var_name: &str, value: &str) {
  if looks_like_placeholder(value) {
    panic!(
      "{} 仍是 .env.example 的占位值（命中 placeholder 子串），请替换为真实凭据后再启动",
      env_var_name
    );
  }
}

/// 根据用户模型签发 JWT
#[cfg(feature = "server")]
pub fn create_jwt(user: &crate::entities::user::Model) -> crate::error::AppResult<String> {
  use crate::error::AppError;
  use jsonwebtoken::{encode, EncodingKey, Header};

  let expiration = chrono::Utc::now()
    .checked_add_signed(chrono::Duration::days(7))
    .ok_or_else(|| AppError::auth("计算过期时间失败"))?
    .timestamp() as usize;

  let claims = Claims {
    sub: user.id,
    nickname: user.nickname.clone(),
    avatar_url: user.avatar_url.clone(),
    role: user.role.clone(),
    tv: user.token_version,
    exp: expiration,
  };

  let token =
    encode(&Header::default(), &claims, &EncodingKey::from_secret(get_jwt_secret().as_bytes()))
      .map_err(|e| AppError::auth(format!("JWT 签发失败: {}", e)))?;

  Ok(token)
}

/// 验证 JWT 并返回 SessionUser
#[cfg(feature = "server")]
pub fn verify_jwt(token: &str) -> crate::error::AppResult<SessionUser> {
  use crate::error::AppError;
  use jsonwebtoken::{decode, DecodingKey, Validation};

  // 不带登录的部署（basic 层）不配 JWT_SECRET：任何 cookie 都按未登录处理（fail closed），
  // 而不是在请求里 panic。带登录的部署由启动门禁保证已配置。
  if std::env::var("JWT_SECRET").map_or(true, |s| s.is_empty()) {
    return Err(AppError::auth("JWT_SECRET 未配置，登录未启用"));
  }
  let token_data = decode::<Claims>(
    token,
    &DecodingKey::from_secret(get_jwt_secret().as_bytes()),
    &Validation::default(),
  )
  .map_err(|e| AppError::auth(format!("JWT 校验失败: {}", e)))?;

  Ok(SessionUser {
    id: token_data.claims.sub,
    nickname: token_data.claims.nickname,
    avatar_url: token_data.claims.avatar_url,
    role: token_data.claims.role,
    token_version: token_data.claims.tv,
  })
}

/// 从 Cookie 头字符串中提取 session token
#[cfg(feature = "server")]
pub fn extract_session_cookie(cookie_header: &str) -> Option<String> {
  for pair in cookie_header.split(';') {
    let pair = pair.trim();
    if let Some(value) = pair.strip_prefix("session=") {
      if !value.is_empty() {
        return Some(value.to_string());
      }
    }
  }
  None
}

/// 从 Cookie 头解析当前登录用户
#[cfg(feature = "server")]
pub fn parse_session_from_cookie_header(cookie_header: Option<&str>) -> Option<SessionUser> {
  let cookie_str = cookie_header?;
  let token = extract_session_cookie(cookie_str)?;
  verify_jwt(&token).ok()
}

/// 从当前 Dioxus FullstackContext 的 Cookie 中解析 SessionUser。
/// 上层 server fn 可统一调用此函数，避免每个模块复制 cookie 解析逻辑。
///
/// 使用 `get_all("cookie")` 遍历全部 Cookie 头：HTTP/2（RFC 9113 §8.2.3）允许浏览器
/// 把多个 cookie 拆成多条同名 header，若只调 `.get("cookie")` 会漏掉非首条的 `session=`。
#[cfg(feature = "server")]
pub fn current_session_user() -> Option<SessionUser> {
  use dioxus::fullstack::FullstackContext;

  let ctx = FullstackContext::current()?;
  let parts = ctx.parts_mut();
  let token = parts
    .headers
    .get_all("cookie")
    .iter()
    .filter_map(|v| v.to_str().ok())
    .find_map(extract_session_cookie);
  drop(parts);
  token.and_then(|t| verify_jwt(&t).ok())
}

/// 要求当前请求带有合法 SessionUser；否则返回中文错误。
///
/// 仅验 JWT 签名（无 DB 回查），适用于读路径。**写路径请用**
/// [`require_session_verified`]（S4：额外回查 token_version，支持即时吊销）。
#[cfg(feature = "server")]
pub fn require_session() -> Result<SessionUser, dioxus::fullstack::ServerFnError> {
  current_session_user()
    .ok_or_else(|| dioxus::fullstack::ServerFnError::new("请先登录".to_string()))
}

/// S4（风险 R1）：验证会话 + DB 回查 token_version。
///
/// 适用于**写路径**（发帖 / 评论 / 上传等）：多一次 DB round-trip，
/// 换来「用户被降级 / 封禁 / 删除后旧 JWT 立即失效」。读路径本就要
/// 查 DB，这一次额外查询在写入场景下占比微小。
///
/// 失败语义：DB 不可达 / 用户已删 / 版本不匹配 → 拒绝（fail-closed）。
#[cfg(feature = "server")]
pub async fn require_session_verified() -> Result<SessionUser, dioxus::fullstack::ServerFnError> {
  use crate::db::get_or_init_pool;
  use crate::entities::user;
  use dioxus::fullstack::ServerFnError;
  use sea_orm::EntityTrait;

  let session = require_session()?;
  let db = get_or_init_pool().await.map_err(|e| {
    tracing::error!(error = %e, "session: db pool failed");
    ServerFnError::new("会话校验暂不可用，请稍后重试".to_string())
  })?;
  let db_user = user::Entity::find_by_id(session.id)
    .one(&db)
    .await
    .map_err(|e| {
      tracing::error!(error = %e, user_id = session.id, "session: db lookup failed");
      ServerFnError::new("会话校验失败".to_string())
    })?
    .ok_or_else(|| ServerFnError::new("用户已不存在或已被删除".to_string()))?;
  check_verified_session_state(db_user.token_version, db_user.is_banned(), session.token_version)
    .map_err(|msg| ServerFnError::new(msg.to_string()))?;
  Ok(SessionUser {
    id: db_user.id,
    nickname: db_user.nickname,
    avatar_url: db_user.avatar_url,
    role: db_user.role,
    token_version: db_user.token_version,
  })
}

/// 要求当前会话已通过 DB 复核（未封禁、未吊销）且具备写入权限（`admin` 或 `member`）。
///
/// `guest` 角色为全站只读，不能发表评论、话题、回复、标注、进度或上传图片。
#[cfg(feature = "server")]
pub async fn require_active_writer() -> Result<SessionUser, dioxus::fullstack::ServerFnError> {
  let user = require_session_verified().await?;
  if !can_write_ugc(&user.role) {
    return Err(dioxus::fullstack::ServerFnError::new(
      "当前账号为只读角色（guest），无权执行写操作".to_string(),
    ));
  }
  Ok(user)
}

/// [M1] 原子递增指定用户的 `token_version`，立即吊销其所有历史 JWT 会话（登出 / 改权 / 封禁共用）。
#[cfg(feature = "server")]
pub async fn bump_token_version(
  db: &sea_orm::DatabaseConnection,
  user_id: i32,
) -> Result<(), sea_orm::DbErr> {
  use crate::entities::user;
  use sea_orm::sea_query::Expr;
  use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

  user::Entity::update_many()
    .col_expr(user::Column::TokenVersion, Expr::col(user::Column::TokenVersion).add(1))
    .filter(user::Column::Id.eq(user_id))
    .exec(db)
    .await?;
  Ok(())
}

/// 要求当前请求带有 admin 角色；非 admin 返回 403 风格错误。
///
/// Phase 8.6：除了校验 JWT 内的 role 字段，再追加一次 DB 实时回查。
/// 原因：JWT 默认 7 天有效；用户在 admin UI 被降级 / 删除后，缓存在浏览器
/// cookie 里的旧 JWT 仍会被当作 admin 接受最长 7 天。回查 `users.role`
/// 让降级 / 软删除 5 秒内（pool acquire 时间）生效。
///
/// 性能权衡：每次 admin 请求多 1 个 DB round-trip；admin 流量天然低
/// （站点作者维护界面），不会对常规读路径造成影响。
///
/// 失败语义：DB 不可达 / 用户已删 → 拒绝（fail-closed）。
#[cfg(feature = "server")]
pub async fn require_admin() -> Result<SessionUser, dioxus::fullstack::ServerFnError> {
  use crate::db::get_or_init_pool;
  use crate::entities::user;
  use dioxus::fullstack::ServerFnError;
  use sea_orm::EntityTrait;

  let user_from_jwt = require_session()?;
  if !user_from_jwt.is_admin() {
    return Err(ServerFnError::new("需要管理员权限".to_string()));
  }

  // DB recheck：fail-closed
  let db = get_or_init_pool()
    .await
    .map_err(|e| ServerFnError::new(format!("admin 权限校验失败（DB 不可达）: {}", e)))?;
  let db_user = user::Entity::find_by_id(user_from_jwt.id)
    .one(&db)
    .await
    .map_err(|e| ServerFnError::new(format!("admin 权限校验失败: {}", e)))?
    .ok_or_else(|| ServerFnError::new("用户已不存在或已被删除".to_string()))?;
  check_admin_session_state(
    &db_user.role,
    db_user.token_version,
    db_user.is_banned(),
    user_from_jwt.token_version,
  )
  .map_err(ServerFnError::new)?;
  Ok(SessionUser {
    id: db_user.id,
    nickname: db_user.nickname,
    avatar_url: db_user.avatar_url,
    role: db_user.role,
    token_version: db_user.token_version,
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  fn user_with_role(role: &str) -> SessionUser {
    SessionUser {
      id: 1,
      nickname: "tester".to_string(),
      avatar_url: None,
      role: role.to_string(),
      token_version: 0,
    }
  }

  /// S4：旧版 SessionUser JSON（无 token_version 字段）反序列化向后兼容。
  #[test]
  fn session_user_back_compat_without_token_version() {
    let json = r#"{"id":7,"nickname":"old","avatar_url":null,"role":"member"}"#;
    let parsed: SessionUser = serde_json::from_str(json).expect("旧 JSON 应可解析");
    assert_eq!(parsed.token_version, 0, "缺失字段默认 0");
  }

  #[test]
  fn role_constants_are_known() {
    for r in ALL_ROLES {
      assert!(is_known_role(r));
    }
  }

  #[test]
  fn unknown_role_rejected() {
    assert!(!is_known_role(""));
    assert!(!is_known_role("super"));
    assert!(!is_known_role("Admin")); // 大小写敏感
  }

  #[test]
  fn is_admin_flag() {
    assert!(user_with_role(ROLE_ADMIN).is_admin());
    assert!(!user_with_role(ROLE_MEMBER).is_admin());
    assert!(!user_with_role(ROLE_GUEST).is_admin());
    assert!(!user_with_role("unknown").is_admin());
  }

  #[test]
  fn can_write_ugc_blocks_guest_and_unknown_roles() {
    assert!(can_write_ugc(ROLE_ADMIN));
    assert!(can_write_ugc(ROLE_MEMBER));
    assert!(!can_write_ugc(ROLE_GUEST));
    assert!(!can_write_ugc(""));
    assert!(!can_write_ugc("unknown"));
  }

  #[test]
  fn verified_session_state_blocks_banned_and_stale_tokens() {
    assert!(check_verified_session_state(2, false, 2).is_ok());
    assert_eq!(check_verified_session_state(2, true, 2), Err("账号已被封禁"));
    assert_eq!(check_verified_session_state(3, false, 2), Err("会话已失效，请重新登录"));
    // Banned check takes precedence even if token_version also bumped
    assert_eq!(check_verified_session_state(3, true, 2), Err("账号已被封禁"));
  }

  #[test]
  fn admin_session_state_blocks_banned_demoted_and_stale() {
    assert!(check_admin_session_state(ROLE_ADMIN, 1, false, 1).is_ok());
    assert!(check_admin_session_state(ROLE_ADMIN, 1, true, 1).is_err());
    assert!(check_admin_session_state(ROLE_MEMBER, 1, false, 1).is_err());
    assert!(check_admin_session_state(ROLE_ADMIN, 2, false, 1).is_err());
  }

  #[cfg(feature = "server")]
  #[test]
  fn placeholder_detector_catches_known_templates() {
    assert!(super::looks_like_placeholder("change-me-to-a-32-char-random-string"));
    assert!(super::looks_like_placeholder("Change-Me-Now")); // 大小写不敏感
    assert!(super::looks_like_placeholder("changeme123"));
    assert!(super::looks_like_placeholder("your-domain.example.com"));
    assert!(super::looks_like_placeholder("REPLACE-ME"));
    assert!(super::looks_like_placeholder("<your-token-here>"));
    assert!(super::looks_like_placeholder("just-a-placeholder"));
  }

  #[cfg(feature = "server")]
  #[test]
  fn placeholder_detector_passes_realistic_values() {
    // 真实 32+ 字节随机串
    assert!(!super::looks_like_placeholder("aE82kx9p1QrW7nZv4BcdLmTfHsJyU0qZ"));
    // 本地开发 BASE_URL
    assert!(!super::looks_like_placeholder("http://127.0.0.1:8080"));
    assert!(!super::looks_like_placeholder("https://blog.example.org"));
    // 真实密码可能包含 password 词根 → 不应误伤
    assert!(!super::looks_like_placeholder("Sup3r!StrongPa55word2026"));
  }
}
