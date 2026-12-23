use app_core::session::{is_known_role, ROLE_ADMIN};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
#[allow(unused_imports)]
use std::path::PathBuf;

// =============================================================
// Public DTOs
// =============================================================

/// 后台首页统计数据
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct AdminOverview {
  pub user_count: i64,
  pub admin_count: i64,
  pub comment_count: i64,
  pub topic_count: i64,
  pub reply_count: i64,
  pub annotation_count: i64,
  /// Phase 4.5：待复核的审核队列数量
  pub moderation_pending_count: i64,
  /// 已封禁账号数
  #[serde(default)]
  pub banned_user_count: i64,
  /// 近 7 天新注册用户数
  #[serde(default)]
  pub new_users_7d: i64,
}

/// 审核队列单行
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModerationQueueRow {
  pub id: i64,
  pub kind: String,
  pub ref_id: Option<i64>,
  pub ref_path: String,
  pub user_id: Option<i32>,
  pub user_nickname: Option<String>,
  pub content: String,
  pub images: Vec<String>,
  pub score: f32,
  pub label: String,
  pub reason: String,
  pub status: String,
  pub created_at: String,
  pub reviewer_nickname: Option<String>,
  pub reviewed_at: Option<String>,
  /// 该作者在审核队列中的累计命中数（任意状态）。
  pub user_history_total: i64,
  /// 该作者已被「拒绝」的确认违规数。
  pub user_history_rejected: i64,
}

/// 用户行（管理视角包含 role / 封禁状态 / 创建时间 / 绑定 provider）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdminUserRow {
  pub id: i32,
  pub nickname: String,
  pub avatar_url: Option<String>,
  pub role: String,
  pub providers: Vec<String>,
  pub created_at: String,
  #[serde(default)]
  pub banned_at: Option<String>,
  #[serde(default)]
  pub ban_reason: Option<String>,
}

/// 评论行
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdminCommentRow {
  pub id: i32,
  pub blog_id: String,
  pub user_id: i32,
  pub author: String,
  pub content: String,
  pub created_at: String,
}

/// 话题下的一条回复（话题管理里展开后逐条删除）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdminReplyRow {
  pub id: i32,
  pub author: String,
  pub content: String,
  pub created_at: String,
}

/// 话题行
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdminTopicRow {
  pub id: i32,
  pub title: String,
  pub tag: String,
  pub user_id: i32,
  pub author: String,
  pub reply_count: i32,
  pub created_at: String,
  pub last_reply_at: Option<String>,
}

/// 通用分页信息
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct AdminPage<T> {
  pub items: Vec<T>,
  pub total: i64,
  pub page: u32,
  pub page_size: u32,
}

// =============================================================
// 纯逻辑工具（可单元测试）
// =============================================================

pub const ADMIN_PAGE_SIZE: u32 = 50;
pub const MAX_PAGE: u32 = 10_000;

/// 规范化分页参数：未提供时回落到第 0 页；过大值截断
pub fn clamp_page(page: Option<u32>) -> u32 {
  match page {
    Some(p) if p <= MAX_PAGE => p,
    Some(_) => MAX_PAGE,
    None => 0,
  }
}

/// 校验 role 入参是否合法
pub fn validate_role(role: &str) -> Result<(), String> {
  if !is_known_role(role) {
    return Err(format!("不支持的角色: {}", role));
  }
  Ok(())
}

/// 防止管理员把自己踢出管理员队列时，全站没有 admin。
/// 在 `set_user_role` 入口预检使用：
/// - 如果当前操作目标 ≠ 自己 → 总是允许
/// - 如果目标 == 自己 且新 role != admin 且这是最后一个 admin → 拒绝
pub fn check_self_role_change(
  target_user_id: i32,
  operator_user_id: i32,
  new_role: &str,
  other_admin_count: i64,
) -> Result<(), String> {
  if target_user_id == operator_user_id && new_role != ROLE_ADMIN && other_admin_count == 0 {
    return Err("不能取消自己的管理员角色：系统中没有其他管理员".to_string());
  }
  Ok(())
}

/// 防止管理员封禁自己或封禁全站最后一名活跃管理员。
pub fn check_ban_target(
  target_user_id: i32,
  operator_user_id: i32,
  target_is_admin: bool,
  other_active_admin_count: i64,
) -> Result<(), String> {
  if target_user_id == operator_user_id {
    return Err("不能封禁当前登录的自己".to_string());
  }
  if target_is_admin && other_active_admin_count == 0 {
    return Err("不能封禁最后一名活跃管理员".to_string());
  }
  Ok(())
}

/// 清洗封禁原因：去首尾空白、空串归一化为 `None`，并按字符截断至 255 字符（对齐 `VARCHAR(255)`）。
pub fn sanitize_ban_reason(raw: Option<&str>) -> Option<String> {
  let trimmed = raw?.trim();
  if trimmed.is_empty() {
    return None;
  }
  Some(trimmed.chars().take(255).collect())
}

/// 规范化后的用户列表筛选条件（纯逻辑，供 DB 查询与单测共用）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UserListFilter {
  pub query_lower: Option<String>,
  pub user_id: Option<i32>,
  pub role: Option<String>,
  pub banned: Option<bool>,
}

/// 解析用户管理页的搜索词、角色筛选与状态筛选。
///
/// - `query` 支持 `#123` / `123`（同时匹配该 ID 与包含该子串的昵称）以及普通昵称子串；
/// - `role` 仅接受已知角色（`admin` / `member` / `guest`），其余值（含 `"all"`）视为不筛；
/// - `status` 仅接受 `"active"`（未封禁）与 `"banned"`（已封禁），其余视为全部。
pub fn parse_user_list_filter(
  query: Option<&str>,
  role: Option<&str>,
  status: Option<&str>,
) -> UserListFilter {
  let trimmed_q = query.map(str::trim).filter(|s| !s.is_empty());
  let (query_lower, user_id) = match trimmed_q {
    Some(raw) => {
      let id_candidate = raw.strip_prefix('#').unwrap_or(raw);
      let parsed_id = id_candidate.parse::<i32>().ok().filter(|id| *id > 0);
      let needle =
        if raw.starts_with('#') && parsed_id.is_some() { None } else { Some(raw.to_lowercase()) };
      (needle, parsed_id)
    }
    None => (None, None),
  };

  let role_filter =
    role.map(str::trim).filter(|r| is_known_role(r)).map(std::string::ToString::to_string);

  let banned = match status.map(str::trim) {
    Some("banned") => Some(true),
    Some("active") => Some(false),
    _ => None,
  };

  UserListFilter { query_lower, user_id, role: role_filter, banned }
}

/// 转义 SQL `LIKE` 通配符（`\` / `%` / `_`），配合前缀/后缀 `%` 做安全子串匹配。
pub fn escape_like_pattern(raw: &str) -> String {
  let mut out = String::with_capacity(raw.len());
  for ch in raw.chars() {
    if matches!(ch, '\\' | '%' | '_') {
      out.push('\\');
    }
    out.push(ch);
  }
  out
}

// =============================================================
// Server-only helpers
// =============================================================

#[cfg(feature = "server")]
async fn open_db() -> Result<sea_orm::DatabaseConnection, ServerFnError> {
  app_core::db::get_or_init_pool().await.map_err(|e| ServerFnError::new(e.to_string()))
}

#[cfg(feature = "server")]
fn fmt_dt(dt: chrono::DateTime<chrono::FixedOffset>) -> String {
  dt.format("%Y-%m-%d %H:%M").to_string()
}

// =============================================================
// Server functions
// =============================================================

#[post("/api/admin/overview")]
pub async fn admin_overview() -> Result<AdminOverview, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::{
      annotation, comment, moderation_queue, topic, topic_reply, user as user_entity,
    };
    use app_core::session::require_admin;
    use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};

    let _ = require_admin().await?;
    let db = open_db().await?;

    let cutoff_7d = (chrono::Utc::now() - chrono::Duration::days(7)).fixed_offset();

    // Phase 8.4：9 个 COUNT 各自独立 → `tokio::try_join!` 并行发起，总耗时
    // ≈ max(单查耗时) 而非 sum；admin dashboard 在 10K 行规模下从 ~700ms 降到 ~150ms。
    let (
      user_count,
      admin_count,
      comment_count,
      topic_count,
      reply_count,
      annotation_count,
      moderation_pending_count,
      banned_user_count,
      new_users_7d,
    ) = tokio::try_join!(
      user_entity::Entity::find().count(&db),
      user_entity::Entity::find().filter(user_entity::Column::Role.eq(ROLE_ADMIN)).count(&db),
      comment::Entity::find().count(&db),
      topic::Entity::find().count(&db),
      topic_reply::Entity::find().count(&db),
      annotation::Entity::find().count(&db),
      moderation_queue::Entity::find()
        .filter(moderation_queue::Column::Status.eq("pending"))
        .count(&db),
      user_entity::Entity::find().filter(user_entity::Column::BannedAt.is_not_null()).count(&db),
      user_entity::Entity::find().filter(user_entity::Column::CreatedAt.gte(cutoff_7d)).count(&db),
    )
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(AdminOverview {
      user_count: user_count as i64,
      admin_count: admin_count as i64,
      comment_count: comment_count as i64,
      topic_count: topic_count as i64,
      reply_count: reply_count as i64,
      annotation_count: annotation_count as i64,
      moderation_pending_count: moderation_pending_count as i64,
      banned_user_count: banned_user_count as i64,
      new_users_7d: new_users_7d as i64,
    })
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(AdminOverview::default())
  }
}

#[post("/api/admin/users/list")]
pub async fn admin_list_users(
  page: Option<u32>,
  query: Option<String>,
  role: Option<String>,
  status: Option<String>,
) -> Result<AdminPage<AdminUserRow>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::{user as user_entity, user_identity};
    use app_core::session::require_admin;
    use sea_orm::sea_query::{Expr, Func};
    use sea_orm::{ColumnTrait, Condition, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder};

    let _ = require_admin().await?;
    let db = open_db().await?;
    let page = clamp_page(page);
    let filter = parse_user_list_filter(query.as_deref(), role.as_deref(), status.as_deref());

    let mut select = user_entity::Entity::find();
    if let Some(ref r) = filter.role {
      select = select.filter(user_entity::Column::Role.eq(r.clone()));
    }
    match filter.banned {
      Some(true) => select = select.filter(user_entity::Column::BannedAt.is_not_null()),
      Some(false) => select = select.filter(user_entity::Column::BannedAt.is_null()),
      None => {}
    }
    if filter.query_lower.is_some() || filter.user_id.is_some() {
      let mut cond = Condition::any();
      if let Some(ref q_lower) = filter.query_lower {
        let pattern = format!("%{}%", escape_like_pattern(q_lower));
        cond =
          cond.add(Expr::expr(Func::lower(Expr::col(user_entity::Column::Nickname))).like(pattern));
      }
      if let Some(uid) = filter.user_id {
        cond = cond.add(user_entity::Column::Id.eq(uid));
      }
      select = select.filter(cond);
    }

    let pager =
      select.order_by_desc(user_entity::Column::CreatedAt).paginate(&db, ADMIN_PAGE_SIZE as u64);
    let total = pager.num_items().await.map_err(|e| ServerFnError::new(e.to_string()))? as i64;
    let rows =
      pager.fetch_page(page as u64).await.map_err(|e| ServerFnError::new(e.to_string()))?;

    // 一次性查 user_identity，按 user_id 聚合 provider
    let user_ids: Vec<i32> = rows.iter().map(|u| u.id).collect();
    let identities = if user_ids.is_empty() {
      vec![]
    } else {
      user_identity::Entity::find()
        .filter(user_identity::Column::UserId.is_in(user_ids.clone()))
        .all(&db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
    };
    let mut providers_map: std::collections::HashMap<i32, Vec<String>> =
      std::collections::HashMap::new();
    for ident in identities {
      providers_map.entry(ident.user_id).or_default().push(ident.provider);
    }

    let items = rows
      .into_iter()
      .map(|u| {
        let providers = providers_map.remove(&u.id).unwrap_or_default();
        AdminUserRow {
          id: u.id,
          nickname: u.nickname,
          avatar_url: u.avatar_url,
          role: u.role,
          providers,
          created_at: fmt_dt(u.created_at),
          banned_at: u.banned_at.map(fmt_dt),
          ban_reason: u.ban_reason,
        }
      })
      .collect();

    Ok(AdminPage { items, total, page, page_size: ADMIN_PAGE_SIZE })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (page, query, role, status);
    Ok(AdminPage::default())
  }
}

#[post("/api/admin/users/set-role")]
pub async fn admin_set_user_role(
  user_id: i32,
  role: String,
) -> Result<AdminUserRow, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::user as user_entity;
    use app_core::session::require_admin;
    use chrono::Utc;
    use sea_orm::{ActiveValue::Set, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};

    validate_role(&role).map_err(ServerFnError::new)?;
    let operator = require_admin().await?;
    let db = open_db().await?;

    // 找到目标用户
    let target = user_entity::Entity::find_by_id(user_id)
      .one(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?
      .ok_or_else(|| ServerFnError::new("用户不存在".to_string()))?;

    // 自我降权保护：如果目标 == 自己 且要把自己踢出 admin → 必须有其他活跃（未封禁）admin
    let other_admin_count = user_entity::Entity::find()
      .filter(user_entity::Column::Role.eq(ROLE_ADMIN))
      .filter(user_entity::Column::Id.ne(operator.id))
      .filter(user_entity::Column::BannedAt.is_null())
      .count(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))? as i64;
    check_self_role_change(target.id, operator.id, &role, other_admin_count)
      .map_err(ServerFnError::new)?;

    let mut am: user_entity::ActiveModel = target.clone().into();
    am.role = Set(role.clone());
    // S4（风险 R1）：角色变更时 bump token_version，吊销该用户全部已签发
    // JWT（旧 cookie 携带的旧角色 / 旧版本会在写路径校验中被拒）。
    // 无变更（同角色重复提交）不 bump，避免无谓登出。
    if target.role != role {
      am.token_version = Set(target.token_version + 1);
    }
    am.updated_at = Set(Utc::now().fixed_offset());
    let updated = user_entity::Entity::update(am)
      .exec(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(AdminUserRow {
      id: updated.id,
      nickname: updated.nickname,
      avatar_url: updated.avatar_url,
      role: updated.role,
      providers: vec![],
      created_at: fmt_dt(updated.created_at),
      banned_at: updated.banned_at.map(fmt_dt),
      ban_reason: updated.ban_reason,
    })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (user_id, role);
    Err(ServerFnError::new("server only".to_string()))
  }
}

/// 封禁或解封用户。封禁时同步递增 `token_version` 立即吊销该用户所有旧 JWT；
/// 解封时保留原有 `role`（`admin` / `member` / `guest`）不丢失。
#[post("/api/admin/users/set-ban")]
pub async fn admin_set_user_ban(
  user_id: i32,
  banned: bool,
  reason: Option<String>,
) -> Result<AdminUserRow, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::user as user_entity;
    use app_core::session::require_admin;
    use chrono::Utc;
    use sea_orm::{ActiveValue::Set, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};

    let operator = require_admin().await?;
    let db = open_db().await?;

    let target = user_entity::Entity::find_by_id(user_id)
      .one(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?
      .ok_or_else(|| ServerFnError::new("用户不存在".to_string()))?;

    let now = Utc::now().fixed_offset();
    let mut am: user_entity::ActiveModel = target.clone().into();
    if banned {
      let other_active_admin_count = user_entity::Entity::find()
        .filter(user_entity::Column::Role.eq(ROLE_ADMIN))
        .filter(user_entity::Column::Id.ne(target.id))
        .filter(user_entity::Column::BannedAt.is_null())
        .count(&db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
        as i64;
      check_ban_target(target.id, operator.id, target.role == ROLE_ADMIN, other_active_admin_count)
        .map_err(ServerFnError::new)?;
      am.banned_at = Set(Some(now));
      am.ban_reason = Set(sanitize_ban_reason(reason.as_deref()));
      am.token_version = Set(target.token_version + 1);
    } else {
      am.banned_at = Set(None);
      am.ban_reason = Set(None);
    }
    am.updated_at = Set(now);
    let updated = user_entity::Entity::update(am)
      .exec(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;

    tracing::info!(
      operator_id = operator.id,
      target_user_id = updated.id,
      banned,
      "admin: user ban status updated"
    );

    Ok(AdminUserRow {
      id: updated.id,
      nickname: updated.nickname,
      avatar_url: updated.avatar_url,
      role: updated.role,
      providers: vec![],
      created_at: fmt_dt(updated.created_at),
      banned_at: updated.banned_at.map(fmt_dt),
      ban_reason: updated.ban_reason,
    })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (user_id, banned, reason);
    Err(ServerFnError::new("server only".to_string()))
  }
}

/// 强制指定用户下线：递增 `users.token_version`，所有写路径与 admin 路径旧 JWT 即刻失效。
#[post("/api/admin/users/force-logout")]
pub async fn admin_force_logout(user_id: i32) -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::user as user_entity;
    use app_core::session::{bump_token_version, require_admin};
    use sea_orm::EntityTrait;

    let operator = require_admin().await?;
    let db = open_db().await?;
    let exists = user_entity::Entity::find_by_id(user_id)
      .one(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?
      .is_some();
    if !exists {
      return Err(ServerFnError::new("用户不存在".to_string()));
    }
    bump_token_version(&db, user_id).await.map_err(|e| ServerFnError::new(e.to_string()))?;
    tracing::info!(
      operator_id = operator.id,
      target_user_id = user_id,
      "admin: user forced logout via token_version bump"
    );
    Ok(())
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = user_id;
    Err(ServerFnError::new("server only".to_string()))
  }
}

#[post("/api/admin/comments/list")]
pub async fn admin_list_comments(
  page: Option<u32>,
) -> Result<AdminPage<AdminCommentRow>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::{comment, user as user_entity};
    use app_core::session::require_admin;
    use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder};

    let _ = require_admin().await?;
    let db = open_db().await?;
    let page = clamp_page(page);

    let pager = comment::Entity::find()
      .order_by_desc(comment::Column::CreatedAt)
      .paginate(&db, ADMIN_PAGE_SIZE as u64);
    let total = pager.num_items().await.map_err(|e| ServerFnError::new(e.to_string()))? as i64;
    let rows =
      pager.fetch_page(page as u64).await.map_err(|e| ServerFnError::new(e.to_string()))?;

    let mut user_ids: Vec<i32> = rows.iter().map(|c| c.user_id).collect();
    user_ids.sort();
    user_ids.dedup();
    let users = if user_ids.is_empty() {
      vec![]
    } else {
      user_entity::Entity::find()
        .filter(user_entity::Column::Id.is_in(user_ids))
        .all(&db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
    };
    let user_map: std::collections::HashMap<i32, user_entity::Model> =
      users.into_iter().map(|u| (u.id, u)).collect();

    let items = rows
      .into_iter()
      .map(|c| AdminCommentRow {
        id: c.id,
        blog_id: c.blog_id,
        user_id: c.user_id,
        author: user_map
          .get(&c.user_id)
          .map(|u| u.nickname.clone())
          .unwrap_or_else(|| "已注销".to_string()),
        content: c.content,
        created_at: fmt_dt(c.created_at),
      })
      .collect();

    Ok(AdminPage { items, total, page, page_size: ADMIN_PAGE_SIZE })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = page;
    Ok(AdminPage::default())
  }
}

#[post("/api/admin/comments/delete")]
pub async fn admin_delete_comment(id: i32) -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::comment;
    use app_core::session::require_admin;
    use sea_orm::EntityTrait;

    let _ = require_admin().await?;
    let db = open_db().await?;
    comment::Entity::delete_by_id(id)
      .exec(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = id;
    Err(ServerFnError::new("server only".to_string()))
  }
}

#[post("/api/admin/topics/list")]
pub async fn admin_list_topics(
  page: Option<u32>,
) -> Result<AdminPage<AdminTopicRow>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::{topic, user as user_entity};
    use app_core::session::require_admin;
    use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder};

    let _ = require_admin().await?;
    let db = open_db().await?;
    let page = clamp_page(page);

    let pager = topic::Entity::find()
      .order_by_desc(topic::Column::CreatedAt)
      .paginate(&db, ADMIN_PAGE_SIZE as u64);
    let total = pager.num_items().await.map_err(|e| ServerFnError::new(e.to_string()))? as i64;
    let rows =
      pager.fetch_page(page as u64).await.map_err(|e| ServerFnError::new(e.to_string()))?;

    let mut user_ids: Vec<i32> = rows.iter().map(|t| t.user_id).collect();
    user_ids.sort();
    user_ids.dedup();
    let users = if user_ids.is_empty() {
      vec![]
    } else {
      user_entity::Entity::find()
        .filter(user_entity::Column::Id.is_in(user_ids))
        .all(&db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
    };
    let user_map: std::collections::HashMap<i32, user_entity::Model> =
      users.into_iter().map(|u| (u.id, u)).collect();

    let items = rows
      .into_iter()
      .map(|t| AdminTopicRow {
        id: t.id,
        title: t.title,
        tag: t.tag,
        user_id: t.user_id,
        author: user_map
          .get(&t.user_id)
          .map(|u| u.nickname.clone())
          .unwrap_or_else(|| "已注销".to_string()),
        reply_count: t.reply_count,
        created_at: fmt_dt(t.created_at),
        last_reply_at: t.last_reply_at.map(fmt_dt),
      })
      .collect();

    Ok(AdminPage { items, total, page, page_size: ADMIN_PAGE_SIZE })
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = page;
    Ok(AdminPage::default())
  }
}

#[post("/api/admin/topics/delete")]
pub async fn admin_delete_topic(id: i32) -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::topic;
    use app_core::session::require_admin;
    use sea_orm::EntityTrait;

    let _ = require_admin().await?;
    let db = open_db().await?;
    // topic_replies 通过 ON DELETE CASCADE 自动清理
    topic::Entity::delete_by_id(id)
      .exec(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = id;
    Err(ServerFnError::new("server only".to_string()))
  }
}

/// 某话题的全部回复（按时间正序），给话题管理逐条删除用。
#[post("/api/admin/replies/list")]
pub async fn admin_list_replies(topic_id: i32) -> Result<Vec<AdminReplyRow>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::{topic_reply, user as user_entity};
    use app_core::session::require_admin;
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};

    let _ = require_admin().await?;
    let db = open_db().await?;
    let rows = topic_reply::Entity::find()
      .filter(topic_reply::Column::TopicId.eq(topic_id))
      .order_by_asc(topic_reply::Column::CreatedAt)
      .all(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;
    let mut user_ids: Vec<i32> = rows.iter().map(|r| r.user_id).collect();
    user_ids.sort();
    user_ids.dedup();
    let users: std::collections::HashMap<i32, String> = user_entity::Entity::find()
      .filter(user_entity::Column::Id.is_in(user_ids))
      .all(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?
      .into_iter()
      .map(|u| (u.id, u.nickname))
      .collect();
    Ok(
      rows
        .into_iter()
        .map(|r| AdminReplyRow {
          id: r.id,
          author: users.get(&r.user_id).cloned().unwrap_or_else(|| "已注销".to_string()),
          content: r.content,
          created_at: fmt_dt(r.created_at),
        })
        .collect(),
    )
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = topic_id;
    Ok(vec![])
  }
}

#[post("/api/admin/replies/delete")]
pub async fn admin_delete_reply(id: i32) -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::{topic, topic_reply};
    use app_core::session::require_admin;
    use sea_orm::{
      ActiveValue::Set, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, TransactionTrait,
    };

    let _ = require_admin().await?;
    let db = open_db().await?;

    // 先查到 reply 以拿到 topic_id
    let reply = topic_reply::Entity::find_by_id(id)
      .one(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?
      .ok_or_else(|| ServerFnError::new("回复不存在".to_string()))?;
    let topic_id = reply.topic_id;

    let txn = db.begin().await.map_err(|e| ServerFnError::new(e.to_string()))?;

    topic_reply::Entity::delete_by_id(id)
      .exec(&txn)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;

    // 重新计算 reply_count
    let new_count = topic_reply::Entity::find()
      .filter(topic_reply::Column::TopicId.eq(topic_id))
      .count(&txn)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))? as i32;
    let target = topic::Entity::find_by_id(topic_id)
      .one(&txn)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;
    if let Some(t) = target {
      let mut am: topic::ActiveModel = t.into();
      am.reply_count = Set(new_count);
      topic::Entity::update(am).exec(&txn).await.map_err(|e| ServerFnError::new(e.to_string()))?;
    }

    txn.commit().await.map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = id;
    Err(ServerFnError::new("server only".to_string()))
  }
}

// =============================================================
// Phase 4.5：审核队列 (Moderation Queue)
// =============================================================

/// 列出审核队列。filter_status 可选 `"pending"` / `"approved"` / `"rejected"`，
/// 留空表示全部。limit 默认 100（防止数据爆炸）。
#[post("/api/admin/moderation/list")]
pub async fn admin_list_moderation_queue(
  filter_status: Option<String>,
  limit: Option<u64>,
) -> Result<Vec<ModerationQueueRow>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::{moderation_queue, user as user_entity};
    use app_core::session::require_admin;
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect};

    let _ = require_admin().await?;
    let db = open_db().await?;

    let mut q = moderation_queue::Entity::find();
    if let Some(status) = filter_status.as_ref().filter(|s| !s.is_empty()) {
      q = q.filter(moderation_queue::Column::Status.eq(status.clone()));
    }
    let rows = q
      .order_by_desc(moderation_queue::Column::CreatedAt)
      .limit(limit.unwrap_or(100).min(500))
      .all(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;

    // 批量查 user / reviewer 昵称
    let mut user_ids: Vec<i32> = rows.iter().filter_map(|r| r.user_id).collect();
    user_ids.extend(rows.iter().filter_map(|r| r.reviewer_user_id));
    user_ids.sort_unstable();
    user_ids.dedup();
    let users = if user_ids.is_empty() {
      Vec::new()
    } else {
      user_entity::Entity::find()
        .filter(user_entity::Column::Id.is_in(user_ids))
        .all(&db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
    };
    let lookup = |uid: Option<i32>| {
      uid.and_then(|id| users.iter().find(|u| u.id == id).map(|u| u.nickname.clone()))
    };

    // Phase 8.4：作者历史违规改成 2 个 GROUP BY 而不是把整条 queue 拉回 Rust 端聚合。
    // 之前对每页作者 *拉所有他们的 queue 行*，N（作者）× M（每人历史长度）的网络 + 反序列化都是浪费。
    // 现在固定 ≤ 2 个 round-trip：1 个查 total，1 个查 rejected。
    let author_ids: Vec<i32> = {
      let mut v: Vec<i32> = rows.iter().filter_map(|r| r.user_id).collect();
      v.sort_unstable();
      v.dedup();
      v
    };
    let (history_total, history_rejected): (
      std::collections::HashMap<i32, i64>,
      std::collections::HashMap<i32, i64>,
    ) = if author_ids.is_empty() {
      Default::default()
    } else {
      use sea_orm::{sea_query::Expr, QuerySelect};

      // 两个 GROUP BY query；count 改在 DB 端做，Rust 端只构造 HashMap。
      let total_rows: Vec<(i32, i64)> = moderation_queue::Entity::find()
        .select_only()
        .column(moderation_queue::Column::UserId)
        .column_as(Expr::col(moderation_queue::Column::Id).count(), "count")
        .filter(moderation_queue::Column::UserId.is_in(author_ids.clone()))
        .group_by(moderation_queue::Column::UserId)
        .into_tuple()
        .all(&db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
      let rejected_rows: Vec<(i32, i64)> = moderation_queue::Entity::find()
        .select_only()
        .column(moderation_queue::Column::UserId)
        .column_as(Expr::col(moderation_queue::Column::Id).count(), "count")
        .filter(moderation_queue::Column::UserId.is_in(author_ids))
        .filter(moderation_queue::Column::Status.eq("rejected"))
        .group_by(moderation_queue::Column::UserId)
        .into_tuple()
        .all(&db)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

      (total_rows.into_iter().collect(), rejected_rows.into_iter().collect())
    };
    let hist = |uid: Option<i32>| -> (i64, i64) {
      match uid {
        Some(id) => (
          history_total.get(&id).copied().unwrap_or(0),
          history_rejected.get(&id).copied().unwrap_or(0),
        ),
        None => (0, 0),
      }
    };

    Ok(
      rows
        .into_iter()
        .map(|r| {
          let (user_history_total, user_history_rejected) = hist(r.user_id);
          ModerationQueueRow {
            id: r.id,
            kind: r.kind,
            ref_id: r.ref_id,
            ref_path: r.ref_path,
            user_id: r.user_id,
            user_nickname: lookup(r.user_id),
            content: r.content,
            images: r
              .images
              .as_deref()
              .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
              .unwrap_or_default(),
            score: r.score,
            label: r.label,
            reason: r.reason,
            status: r.status,
            created_at: fmt_dt(r.created_at),
            reviewer_nickname: lookup(r.reviewer_user_id),
            reviewed_at: r.reviewed_at.map(fmt_dt),
            user_history_total,
            user_history_rejected,
          }
        })
        .collect(),
    )
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = (filter_status, limit);
    Ok(vec![])
  }
}

/// 标记一条记录为已批准（保留内容）。
#[post("/api/admin/moderation/approve")]
pub async fn admin_approve_moderation(id: i64) -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::moderation_queue;
    use app_core::session::require_admin;
    use sea_orm::EntityTrait;

    let admin = require_admin().await?;
    let db = open_db().await?;
    let now = chrono::Utc::now().fixed_offset();

    let row = moderation_queue::Entity::find_by_id(id)
      .one(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?
      .ok_or_else(|| ServerFnError::new("审核记录不存在".to_string()))?;

    approve_one(&db, admin.id, row, now).await
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = id;
    Ok(())
  }
}

/// [H5] 从审核队列 `upload` 条目的 `ref_path`（`/uploads/<filename>`）提取安全单文件名。
#[cfg(feature = "server")]
fn extract_safe_upload_filename(ref_path: &str) -> Option<&str> {
  let name = ref_path.strip_prefix("/uploads/")?;
  if name.is_empty()
    || name.len() > 160
    || name.contains('/')
    || name.contains('\\')
    || name.contains("..")
    || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
  {
    return None;
  }
  Some(name)
}

/// [H5] 将隔离目录 `uploads-quarantine/<filename>` 的图片发布至公开目录 `uploads/<filename>`。
#[cfg(feature = "server")]
pub(crate) fn promote_quarantined_upload(
  asset_root: &std::path::Path,
  ref_path: &str,
) -> Result<(), String> {
  let Some(name) = extract_safe_upload_filename(ref_path) else {
    return Ok(());
  };
  let quarantine_dir = asset_root.join("uploads-quarantine");
  let public_dir = asset_root.join("uploads");
  let Some(src) = app_core::utils::safe_join_under(&quarantine_dir, name) else {
    return Ok(());
  };
  if !src.is_file() {
    return Ok(());
  }
  std::fs::create_dir_all(&public_dir).map_err(|e| e.to_string())?;
  let dst = public_dir.join(name);
  match std::fs::rename(&src, &dst) {
    Ok(()) => Ok(()),
    Err(_) => {
      std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
      let _ = std::fs::remove_file(&src);
      Ok(())
    }
  }
}

/// [H5] 管理员拒绝上传图片时，从隔离目录与公开目录彻底物理删除。
#[cfg(feature = "server")]
pub(crate) fn delete_upload_artifacts(asset_root: &std::path::Path, ref_path: &str) {
  let Some(name) = extract_safe_upload_filename(ref_path) else {
    return;
  };
  for sub in ["uploads-quarantine", "uploads"] {
    let dir = asset_root.join(sub);
    if let Some(path) = app_core::utils::safe_join_under(&dir, name) {
      if path.is_file() {
        if let Err(e) = std::fs::remove_file(&path) {
          tracing::warn!(error = %e, path = %path.display(), "admin: failed to remove rejected upload");
        }
      }
    }
  }
}

/// 通过一条队列记录：公开业务内容（`pending_review` 置回 false）并标记 approved。
/// 两步在一个事务里，不会出现「队列显示已通过、内容却还藏着」。
#[cfg(feature = "server")]
async fn approve_one(
  db: &sea_orm::DatabaseConnection,
  admin_id: i32,
  row: app_core::entities::moderation_queue::Model,
  now: chrono::DateTime<chrono::FixedOffset>,
) -> Result<(), ServerFnError> {
  use app_core::entities::moderation_queue;
  use sea_orm::{ActiveValue::Set, EntityTrait, TransactionTrait};

  if row.kind == "upload" {
    let root = app_core::utils::get_asset_root();
    promote_quarantined_upload(&root, &row.ref_path).map_err(|e| {
      tracing::error!(error = %e, ref_path = %row.ref_path, "approve_one: promote upload failed");
      ServerFnError::new("发布隔离图片失败".to_string())
    })?;
  }

  let txn = db.begin().await.map_err(|e| {
    tracing::error!(error = %e, "approve_one: begin txn failed");
    ServerFnError::new("审核通过失败".to_string())
  })?;
  if let Some(ref_id) = row.ref_id {
    module_moderation::publish_held(&txn, &row.kind, ref_id).await.map_err(|e| {
      tracing::error!(error = %e, kind = %row.kind, ref_id, "approve_one: publish_held failed");
      ServerFnError::new("公开待审内容失败".to_string())
    })?;
  }
  let mut am: moderation_queue::ActiveModel = row.into();
  am.status = Set("approved".to_string());
  am.reviewer_user_id = Set(Some(admin_id));
  am.reviewed_at = Set(Some(now));
  moderation_queue::Entity::update(am).exec(&txn).await.map_err(|e| {
    tracing::error!(error = %e, "approve_one: update queue failed");
    ServerFnError::new("更新审核记录失败".to_string())
  })?;
  txn.commit().await.map_err(|e| {
    tracing::error!(error = %e, "approve_one: commit failed");
    ServerFnError::new("提交审核结果失败".to_string())
  })?;
  Ok(())
}

/// 拒绝一条队列记录：删除关联业务内容（按 kind + ref_id / upload 文件）并标记 rejected。
/// 供单条 [`admin_reject_moderation`] 与批量 [`admin_bulk_reject_moderation`] 复用。
#[cfg(feature = "server")]
async fn reject_one(
  db: &sea_orm::DatabaseConnection,
  admin_id: i32,
  row: app_core::entities::moderation_queue::Model,
) -> Result<(), ServerFnError> {
  use app_core::entities::{annotation, comment, moderation_queue, topic, topic_reply};
  use sea_orm::{ActiveValue::Set, EntityTrait};

  let now = chrono::Utc::now().fixed_offset();
  if row.kind == "upload" {
    let root = app_core::utils::get_asset_root();
    delete_upload_artifacts(&root, &row.ref_path);
  } else if let Some(ref_id) = row.ref_id {
    let kind = row.kind.as_str();
    let res = match kind {
      "comment" => comment::Entity::delete_by_id(ref_id as i32).exec(db).await.map(|_| ()),
      "topic" => topic::Entity::delete_by_id(ref_id as i32).exec(db).await.map(|_| ()),
      "reply" => topic_reply::Entity::delete_by_id(ref_id as i32).exec(db).await.map(|_| ()),
      "annotation" => annotation::Entity::delete_by_id(ref_id).exec(db).await.map(|_| ()),
      _ => {
        tracing::warn!(kind = %kind, "unknown moderation kind; queue marked rejected without business delete");
        Ok(())
      }
    };
    if let Err(e) = res {
      tracing::warn!(error = %e, kind = %kind, ref_id, "reject_one: business content delete failed");
    }
  }

  let mut am: moderation_queue::ActiveModel = row.into();
  am.status = Set("rejected".to_string());
  am.reviewer_user_id = Set(Some(admin_id));
  am.reviewed_at = Set(Some(now));
  moderation_queue::Entity::update(am).exec(db).await.map_err(|e| {
    tracing::error!(error = %e, "reject_one: update queue failed");
    ServerFnError::new("更新审核记录失败".to_string())
  })?;
  Ok(())
}

/// 拒绝一条记录：把队列标记为 rejected，并删除关联的业务内容（如果 ref_id 在）。
#[post("/api/admin/moderation/reject")]
pub async fn admin_reject_moderation(id: i64) -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::moderation_queue;
    use app_core::session::require_admin;
    use sea_orm::EntityTrait;

    let admin = require_admin().await?;
    let db = open_db().await?;
    let row = moderation_queue::Entity::find_by_id(id)
      .one(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?
      .ok_or_else(|| ServerFnError::new("审核记录不存在".to_string()))?;
    reject_one(&db, admin.id, row).await
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = id;
    Ok(())
  }
}

/// 批量通过：把一组 pending 记录标记为 approved（保留内容）。返回更新条数。
#[post("/api/admin/moderation/bulk-approve")]
pub async fn admin_bulk_approve_moderation(ids: Vec<i64>) -> Result<u64, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::moderation_queue;
    use app_core::session::require_admin;
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

    let admin = require_admin().await?;
    if ids.is_empty() {
      return Ok(0);
    }
    let db = open_db().await?;
    let now = chrono::Utc::now().fixed_offset();
    let rows = moderation_queue::Entity::find()
      .filter(moderation_queue::Column::Id.is_in(ids))
      .all(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;

    // 每条都要公开对应的业务行，逐条处理；单条失败只告警，继续其余
    let mut done = 0;
    for row in rows {
      let id = row.id;
      match approve_one(&db, admin.id, row, now).await {
        Ok(()) => done += 1,
        Err(e) => tracing::warn!(error = %e, queue_id = id, "bulk approve: item failed"),
      }
    }
    Ok(done)
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = ids;
    Ok(0)
  }
}

/// 批量拒绝：逐条删除关联业务内容并标记 rejected。返回成功处理的条数。
#[post("/api/admin/moderation/bulk-reject")]
pub async fn admin_bulk_reject_moderation(ids: Vec<i64>) -> Result<u64, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::entities::moderation_queue;
    use app_core::session::require_admin;
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

    let admin = require_admin().await?;
    if ids.is_empty() {
      return Ok(0);
    }
    let db = open_db().await?;
    let rows = moderation_queue::Entity::find()
      .filter(moderation_queue::Column::Id.is_in(ids))
      .all(&db)
      .await
      .map_err(|e| ServerFnError::new(e.to_string()))?;

    // Phase 8.8：8 路并发处理。DB pool 上限 32，留一半给前台读路径，
    // 仍把批量耗时压缩到 ~1/8。单条失败只告警，继续处理其余。
    use futures::stream::{self, StreamExt};
    let done = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let done_for_stream = done.clone();
    let admin_id = admin.id;
    let db_ref = &db;
    stream::iter(rows)
      .for_each_concurrent(8, |row| {
        let done_inc = done_for_stream.clone();
        async move {
          match reject_one(db_ref, admin_id, row).await {
            Ok(()) => {
              done_inc.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            Err(e) => tracing::warn!(error = %e, "bulk reject: one entry failed"),
          }
        }
      })
      .await;
    Ok(done.load(std::sync::atomic::Ordering::Relaxed))
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = ids;
    Ok(0)
  }
}

// =============================================================
// Phase 308：Moderation 配置在线编辑（admin UI 写回 site.json）
// =============================================================

/// 校验 [`app_core::settings::ModerationSettings`]。可能的失败：
/// - thresholds 的 flag_above / block_above 超出 [0.0, 1.0]
/// - flag_above > block_above（语义上不可能：flag 必须比 block 低）
/// - url_blocklist 含空白 / 含 scheme（应只填 host 模式）
///
/// 纯函数，便于单测。在 `admin_set_moderation_settings` 内调用。
pub fn validate_moderation_settings(
  s: &app_core::settings::ModerationSettings,
) -> Result<(), String> {
  if let Some(th) = &s.thresholds {
    if let Some(f) = th.flag_above {
      if !(0.0..=1.0).contains(&f) {
        return Err(format!("flag_above 必须在 0.0–1.0 之间，得到 {}", f));
      }
    }
    if let Some(b) = th.block_above {
      if !(0.0..=1.0).contains(&b) {
        return Err(format!("block_above 必须在 0.0–1.0 之间，得到 {}", b));
      }
    }
    if let (Some(f), Some(b)) = (th.flag_above, th.block_above) {
      if f > b {
        return Err(format!("flag_above ({}) 不能大于 block_above ({})", f, b));
      }
    }
  }
  for entry in &s.url_blocklist {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
      return Err("url_blocklist 含空字符串".to_string());
    }
    if trimmed.contains("://") {
      return Err(format!("url_blocklist 条目不应含 scheme（只填 host）：{}", trimmed));
    }
    if trimmed.chars().any(char::is_whitespace) {
      return Err(format!("url_blocklist 条目含空白字符：{}", trimmed));
    }
  }
  Ok(())
}

/// 供宿主 `SIGHUP` 热刷新调用，同步重建审核流水线（无需 `app` 直接依赖 `module-moderation`）。
#[cfg(feature = "server")]
pub fn reload_moderation_pipeline() {
  module_moderation::reload_pipeline();
}

/// 读取当前生效的 moderation 配置（优先读只读挂载覆盖文件，回退 `site.json`）。
#[post("/api/admin/moderation/settings/get")]
pub async fn admin_get_moderation_settings(
) -> Result<app_core::settings::ModerationSettings, ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::session::require_admin;
    let _ = require_admin().await?;
    Ok(module_moderation::hook::load_effective_moderation_settings())
  }
  #[cfg(not(feature = "server"))]
  {
    Err(ServerFnError::new("server only".to_string()))
  }
}

/// 写回 moderation 配置 + 触发审核流水线热重载。
///
/// 若 `site.json` 位于只读挂载卷（如 Docker `/app/content:ro`），自动回退写入可写的
/// `moderation.override.json`（或 `MODERATION_OVERRIDE_PATH`），并同步清空 `SiteConfig` / `ModuleEngine` 缓存。
#[post("/api/admin/moderation/settings/set")]
pub async fn admin_set_moderation_settings(
  settings: app_core::settings::ModerationSettings,
) -> Result<(), ServerFnError> {
  #[cfg(feature = "server")]
  {
    use app_core::session::require_admin;
    let _ = require_admin().await?;
    validate_moderation_settings(&settings).map_err(ServerFnError::new)?;

    let path = app_core::utils::site_json_path();
    let override_path = module_moderation::hook::moderation_override_path();
    match write_moderation_settings_to_site_json(&path, &settings) {
      Ok(()) => {
        // 若成功写回 site.json，清理旧覆盖文件防止被旧覆盖遮蔽
        if override_path.is_file() {
          let _ = std::fs::remove_file(&override_path);
        }
      }
      Err(primary_err) => {
        // 只读挂载场景（EROFS / PermissionDenied）回退至可写覆盖文件
        let pretty = serde_json::to_string_pretty(&settings)
          .map_err(|e| ServerFnError::new(format!("序列化审核配置失败：{e}")))?;
        if let Some(parent) = override_path.parent() {
          let _ = std::fs::create_dir_all(parent);
        }
        let tmp = override_path.with_extension("json.tmp");
        std::fs::write(&tmp, pretty).and_then(|_| std::fs::rename(&tmp, &override_path)).map_err(
          |fallback_err| {
            tracing::error!(
              primary = %primary_err,
              fallback = %fallback_err,
              "admin: failed to persist moderation settings"
            );
            ServerFnError::new(format!("保存审核配置失败：{primary_err}"))
          },
        )?;
        tracing::info!(
          path = %override_path.display(),
          "admin: site.json is read-only; persisted moderation settings to override file"
        );
      }
    }

    // 立即生效：刷新 SiteConfig 缓存、ModuleEngine 缓存与审核 pipeline
    app_core::settings::SiteConfig::invalidate_cache();
    app_core::engines::module::invalidate_default_module_engine();
    module_moderation::reload_pipeline();
    tracing::info!(
      enabled = settings.enabled,
      llm_review = settings.llm_review,
      on_llm_failure = ?settings.on_llm_failure,
      blocklist = settings.url_blocklist.len(),
      "admin: moderation settings updated + pipeline reloaded"
    );
    Ok(())
  }
  #[cfg(not(feature = "server"))]
  {
    let _ = settings;
    Err(ServerFnError::new("server only".to_string()))
  }
}

/// 原子写：read full site.json → 替换 `moderation` 子树 → 写回。
///
/// 选择基于 `serde_json::Value` 而非 `SiteConfig` round-trip：保留人工 site.json
/// 里可能存在的、SiteConfig struct 未声明的额外字段（向后兼容老配置 / 自定义
/// 实验字段）。
#[cfg(feature = "server")]
fn write_moderation_settings_to_site_json(
  path: &std::path::Path,
  settings: &app_core::settings::ModerationSettings,
) -> Result<(), String> {
  let raw =
    std::fs::read_to_string(path).map_err(|e| format!("读取 {} 失败：{}", path.display(), e))?;
  let mut value: serde_json::Value =
    serde_json::from_str(&raw).map_err(|e| format!("site.json 不是合法 JSON：{}", e))?;
  let moderation =
    serde_json::to_value(settings).map_err(|e| format!("序列化 ModerationSettings 失败：{}", e))?;
  value["moderation"] = moderation;
  let pretty =
    serde_json::to_string_pretty(&value).map_err(|e| format!("序列化 site.json 失败：{}", e))?;

  // tmp + rename：写盘失败时不会污染正式 site.json
  let tmp_path = path.with_extension("json.tmp");
  std::fs::write(&tmp_path, pretty).map_err(|e| format!("写入临时文件失败：{}", e))?;
  std::fs::rename(&tmp_path, path).map_err(|e| {
    let _ = std::fs::remove_file(&tmp_path);
    format!("rename 替换 site.json 失败：{}", e)
  })?;
  Ok(())
}

// =============================================================
// Tests（纯逻辑）
// =============================================================

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn clamp_page_handles_none() {
    assert_eq!(clamp_page(None), 0);
  }

  #[test]
  fn clamp_page_passes_through_valid() {
    assert_eq!(clamp_page(Some(0)), 0);
    assert_eq!(clamp_page(Some(7)), 7);
    assert_eq!(clamp_page(Some(MAX_PAGE)), MAX_PAGE);
  }

  #[test]
  fn clamp_page_caps_at_max() {
    assert_eq!(clamp_page(Some(MAX_PAGE + 1)), MAX_PAGE);
    assert_eq!(clamp_page(Some(u32::MAX)), MAX_PAGE);
  }

  #[test]
  fn validate_role_accepts_known() {
    assert!(validate_role("admin").is_ok());
    assert!(validate_role("member").is_ok());
    assert!(validate_role("guest").is_ok());
  }

  #[test]
  fn validate_role_rejects_unknown() {
    assert!(validate_role("").is_err());
    assert!(validate_role("Admin").is_err());
    assert!(validate_role("super").is_err());
    assert!(validate_role(" admin ").is_err());
  }

  #[test]
  fn check_self_role_change_allows_other_target() {
    assert!(check_self_role_change(2, 1, "member", 0).is_ok());
    assert!(check_self_role_change(2, 1, "guest", 0).is_ok());
  }

  #[test]
  fn check_self_role_change_allows_self_kept_admin() {
    assert!(check_self_role_change(1, 1, "admin", 0).is_ok());
  }

  #[test]
  fn check_self_role_change_blocks_last_admin_self_demotion() {
    assert!(check_self_role_change(1, 1, "member", 0).is_err());
    assert!(check_self_role_change(1, 1, "guest", 0).is_err());
  }

  #[test]
  fn check_self_role_change_allows_with_other_admins() {
    assert!(check_self_role_change(1, 1, "member", 1).is_ok());
    assert!(check_self_role_change(1, 1, "guest", 5).is_ok());
  }

  #[test]
  fn check_ban_target_blocks_self_and_last_admin() {
    assert!(check_ban_target(1, 1, true, 2).is_err());
    assert!(check_ban_target(1, 1, false, 2).is_err());
    assert!(check_ban_target(2, 1, true, 0).is_err());
    assert!(check_ban_target(2, 1, true, 1).is_ok());
    assert!(check_ban_target(2, 1, false, 0).is_ok());
  }

  #[test]
  fn sanitize_ban_reason_trims_and_truncates() {
    assert_eq!(sanitize_ban_reason(None), None);
    assert_eq!(sanitize_ban_reason(Some("   ")), None);
    assert_eq!(sanitize_ban_reason(Some("  spam bot  ")), Some("spam bot".to_string()));
    let long = "测".repeat(300);
    let sanitized = sanitize_ban_reason(Some(&long)).expect("non-empty");
    assert_eq!(sanitized.chars().count(), 255);
  }

  #[test]
  fn parse_user_list_filter_handles_id_hash_nickname_role_and_status() {
    let f_hash = parse_user_list_filter(Some(" #42 "), Some("admin"), Some("banned"));
    assert_eq!(f_hash.user_id, Some(42));
    assert_eq!(f_hash.query_lower, None);
    assert_eq!(f_hash.role.as_deref(), Some("admin"));
    assert_eq!(f_hash.banned, Some(true));

    let f_num = parse_user_list_filter(Some("42"), Some("all"), Some("active"));
    assert_eq!(f_num.user_id, Some(42));
    assert_eq!(f_num.query_lower.as_deref(), Some("42"));
    assert_eq!(f_num.role, None);
    assert_eq!(f_num.banned, Some(false));

    let f_name = parse_user_list_filter(Some("Alice_Dev"), Some("unknown"), Some("all"));
    assert_eq!(f_name.user_id, None);
    assert_eq!(f_name.query_lower.as_deref(), Some("alice_dev"));
    assert_eq!(f_name.role, None);
    assert_eq!(f_name.banned, None);

    // Zero or negative ids should not trigger id filter
    let f_neg = parse_user_list_filter(Some("#0"), None, None);
    assert_eq!(f_neg.user_id, None);
    assert_eq!(f_neg.query_lower.as_deref(), Some("#0"));
  }

  #[test]
  fn escape_like_pattern_escapes_wildcards_and_backslash() {
    assert_eq!(escape_like_pattern(r"a%b_c\d"), r"a\%b\_c\\d");
  }

  // ── Phase 308：moderation 配置校验 + 写回 ──

  use app_core::settings::{LlmFailureAction, ModerationSettings, ModerationThresholdsConfig};

  fn thresholds(flag: Option<f32>, block: Option<f32>) -> ModerationSettings {
    ModerationSettings {
      thresholds: Some(ModerationThresholdsConfig { flag_above: flag, block_above: block }),
      ..Default::default()
    }
  }

  #[test]
  fn validate_moderation_accepts_default_settings() {
    assert!(validate_moderation_settings(&ModerationSettings::default()).is_ok());
  }

  #[test]
  fn validate_moderation_accepts_valid_thresholds() {
    assert!(validate_moderation_settings(&thresholds(Some(0.5), Some(0.9))).is_ok());
    // 边界值都允许
    assert!(validate_moderation_settings(&thresholds(Some(0.0), Some(1.0))).is_ok());
    // 只设一个也允许
    assert!(validate_moderation_settings(&thresholds(Some(0.3), None)).is_ok());
    assert!(validate_moderation_settings(&thresholds(None, Some(0.8))).is_ok());
  }

  #[test]
  fn validate_moderation_rejects_out_of_range_flag() {
    assert!(validate_moderation_settings(&thresholds(Some(1.2), None)).is_err());
    assert!(validate_moderation_settings(&thresholds(Some(-0.1), None)).is_err());
  }

  #[test]
  fn validate_moderation_rejects_out_of_range_block() {
    assert!(validate_moderation_settings(&thresholds(None, Some(1.5))).is_err());
    assert!(validate_moderation_settings(&thresholds(None, Some(-0.5))).is_err());
  }

  #[test]
  fn validate_moderation_rejects_flag_greater_than_block() {
    let err =
      validate_moderation_settings(&thresholds(Some(0.9), Some(0.5))).expect_err("flag>block 应拒");
    assert!(err.contains("flag_above"));
    assert!(err.contains("block_above"));
  }

  #[test]
  fn validate_moderation_rejects_empty_blocklist_entry() {
    let s = ModerationSettings {
      url_blocklist: vec!["scam.com".to_string(), "  ".to_string()],
      ..Default::default()
    };
    assert!(validate_moderation_settings(&s).is_err());
  }

  #[test]
  fn validate_moderation_rejects_blocklist_with_scheme() {
    let s = ModerationSettings {
      url_blocklist: vec!["https://scam.com".to_string()],
      ..Default::default()
    };
    assert!(validate_moderation_settings(&s).is_err());
  }

  #[test]
  fn validate_moderation_rejects_blocklist_with_whitespace() {
    let s =
      ModerationSettings { url_blocklist: vec!["scam .com".to_string()], ..Default::default() };
    assert!(validate_moderation_settings(&s).is_err());
  }

  #[test]
  fn validate_moderation_accepts_valid_blocklist() {
    let s = ModerationSettings {
      url_blocklist: vec!["scam.com".to_string(), "*.phishing.example".to_string()],
      ..Default::default()
    };
    assert!(validate_moderation_settings(&s).is_ok());
  }

  #[cfg(feature = "server")]
  #[test]
  fn write_preserves_other_site_json_fields() {
    use std::fs;
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("site.json");
    // 故意包含 SiteConfig struct 没有的字段（"custom_x"），确保 round-trip 保留
    let original = r#"{
      "site_name": "保留",
      "themes": ["t.wasm"],
      "auth": {"enabled": true, "providers": []},
      "moderation": {"enabled": false},
      "custom_x": {"unknown": "field"}
    }"#;
    fs::write(&path, original).unwrap();

    let new_settings = ModerationSettings {
      enabled: true,
      llm_review: true,
      on_llm_failure: LlmFailureAction::Reject,
      thresholds: Some(ModerationThresholdsConfig {
        flag_above: Some(0.4),
        block_above: Some(0.85),
      }),
      url_blocklist: vec!["scam.com".to_string()],
    };

    write_moderation_settings_to_site_json(&path, &new_settings).expect("write");

    let after: serde_json::Value =
      serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    // 旧字段保留
    assert_eq!(after["site_name"], "保留");
    assert_eq!(after["themes"], serde_json::json!(["t.wasm"]));
    assert_eq!(after["auth"]["enabled"], true);
    assert_eq!(after["custom_x"]["unknown"], "field");
    // moderation 已替换
    assert_eq!(after["moderation"]["enabled"], true);
    assert_eq!(after["moderation"]["llm_review"], true);
    assert_eq!(after["moderation"]["on_llm_failure"], "reject");
    assert_eq!(after["moderation"]["url_blocklist"], serde_json::json!(["scam.com"]));
    // f32 → JSON 经 f64 序列化会引入精度尾噪（0.4 ≠ 0.4000000059604645），按近似比较
    let flag = after["moderation"]["thresholds"]["flag_above"].as_f64().unwrap();
    let block = after["moderation"]["thresholds"]["block_above"].as_f64().unwrap();
    assert!((flag - 0.4).abs() < 1e-6);
    assert!((block - 0.85).abs() < 1e-6);
  }

  #[cfg(feature = "server")]
  #[test]
  fn write_atomic_temp_does_not_linger_on_success() {
    use std::fs;
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("site.json");
    fs::write(&path, r#"{"site_name":"x","moderation":{}}"#).unwrap();
    write_moderation_settings_to_site_json(&path, &ModerationSettings::default()).unwrap();
    // .tmp 文件不应残留
    assert!(!path.with_extension("json.tmp").exists());
  }

  /// [H5] 被 Flag 隔离的上传图片：通过后移至公开 uploads/，拒绝时彻底物理删除且防路径穿越。
  #[cfg(feature = "server")]
  #[test]
  fn quarantined_upload_promotes_on_approve_and_deletes_on_reject() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    std::fs::create_dir_all(root.join("uploads-quarantine")).unwrap();
    std::fs::write(root.join("uploads-quarantine/123_ok_abc.png"), b"png-bytes").unwrap();
    std::fs::write(root.join("uploads-quarantine/124_bad_xyz.png"), b"bad-bytes").unwrap();

    // Approve → 从隔离区迁入公开目录
    promote_quarantined_upload(root, "/uploads/123_ok_abc.png").expect("promote");
    assert!(!root.join("uploads-quarantine/123_ok_abc.png").exists());
    assert_eq!(std::fs::read(root.join("uploads/123_ok_abc.png")).unwrap(), b"png-bytes");

    // Reject → 隔离区与公开区均彻底删除
    delete_upload_artifacts(root, "/uploads/124_bad_xyz.png");
    assert!(!root.join("uploads-quarantine/124_bad_xyz.png").exists());
    assert!(!root.join("uploads/124_bad_xyz.png").exists());

    // 路径穿越被静默拒绝，不伤及外部文件
    std::fs::write(root.join("outside.txt"), b"keep").unwrap();
    delete_upload_artifacts(root, "/uploads/../outside.txt");
    assert!(root.join("outside.txt").exists());
  }
}
