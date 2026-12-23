//! S7（风险 R8）：OAuth 登录 / 回调 / 登出路由。从 `main.rs` 拆出，行为不变。
//!
//! 流程概览（Phase 7.2 多副本方案）：
//! 1. `/api/auth/login/{provider}`：生成 state + PKCE verifier，加密成
//!    `oauth_pkce` cookie 下发，302 到 OAuth 授权 URL。
//! 2. `/api/auth/callback/{provider}`：读 `oauth_pkce` cookie → 校验 →
//!    签发 JWT session cookie + 清 PKCE cookie + 跳转首页。
//! 3. `POST /api/auth/logout`：清 session cookie。

use axum::extract::{Path, Query};
use axum::http::{header::SET_COOKIE, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect};
use axum::routing::{get, post};
use axum::Router;

/// 将 OAuth 回调错误映射为安全的首页重定向错误码（避免透出内部细节，同时向封禁用户返回明确标识）。
pub(crate) fn callback_error_query_code(err: &app_core::error::AppError) -> &'static str {
  if err.client_message() == app_core::auth::ACCOUNT_BANNED_ERROR_CODE {
    "account_banned"
  } else {
    "auth_failed"
  }
}

/// 挂载 OAuth 路由。`cookie_is_secure` 由 BASE_URL 是否 https 决定。
pub fn mount(router: Router, cookie_is_secure: bool) -> Router {
  router
    // 1. 处理登录跳转：生成 state + verifier，加密成 oauth_pkce cookie 下发，
    //    然后 302 到 OAuth 授权 URL。state / verifier 自此随浏览器走 → 支持多副本。
    .route(
      "/api/auth/login/{provider}",
      get(move |Path(provider): Path<String>| async move {
        use app_core::auth::build_pkce_set_cookie;
        match crate::server::prepare_login_for_provider(provider).await {
          Ok((url, cookie_value)) => {
            let set_cookie = build_pkce_set_cookie(&cookie_value, cookie_is_secure);
            let mut response = Redirect::temporary(&url).into_response();
            if let Ok(v) = set_cookie.parse() {
              response.headers_mut().insert(SET_COOKIE, v);
            }
            response
          }
          Err(e) => {
            tracing::error!(error = %e, "auth: prepare_login failed");
            Redirect::temporary("/?error=login_failed").into_response()
          }
        }
      }),
    )
    // 2. 处理 OAuth 回调：读 oauth_pkce cookie → 校验 + 签发 JWT Cookie + 清掉 PKCE cookie + 跳转。
    .route(
      "/api/auth/callback/{provider}",
      get(
        move |Path(provider): Path<String>,
              Query(params): Query<std::collections::HashMap<String, String>>,
              headers: HeaderMap| async move {
          use app_core::auth::{build_pkce_clear_cookie, extract_pkce_cookie, PkceCookiePayload};
          let code = params.get("code").cloned().unwrap_or_default();
          let received_state = params.get("state").cloned().unwrap_or_default();

          // 从 Cookie 头里抽出 oauth_pkce 并解密
          let cookie_value = headers
            .get_all(axum::http::header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(extract_pkce_cookie);

          let clear_pkce_cookie = build_pkce_clear_cookie(cookie_is_secure);
          let attach_clear = |mut resp: axum::response::Response| {
            if let Ok(v) = clear_pkce_cookie.parse() {
              resp.headers_mut().append(SET_COOKIE, v);
            }
            resp
          };

          let pkce = match cookie_value.as_deref().map(PkceCookiePayload::decode) {
            Some(Ok(p)) => p,
            Some(Err(e)) => {
              tracing::warn!(error = %e, "auth: oauth_pkce cookie decode failed");
              return attach_clear(
                Redirect::temporary("/?error=auth_session_invalid").into_response(),
              );
            }
            None => {
              tracing::warn!("auth: oauth_pkce cookie missing on callback");
              return attach_clear(
                Redirect::temporary("/?error=auth_session_missing").into_response(),
              );
            }
          };

          match crate::server::auth_callback_internal(code, provider, received_state, pkce).await {
            Ok((_message, jwt_token)) => {
              let secure_flag = if cookie_is_secure { "; Secure" } else { "" };
              let session_cookie = format!(
                "session={}; HttpOnly; Path=/; Max-Age=604800; SameSite=Lax{}",
                jwt_token, secure_flag
              );
              let mut response = Redirect::temporary("/").into_response();
              if let Ok(v) = session_cookie.parse() {
                response.headers_mut().append(SET_COOKIE, v);
              }
              attach_clear(response)
            }
            Err(e) => {
              tracing::error!(error = %e, "auth callback failed");
              let code = callback_error_query_code(&e);
              attach_clear(Redirect::temporary(&format!("/?error={code}")).into_response())
            }
          }
        },
      ),
    )
    // 3. 登出：清除 Cookie 并递增 `users.token_version`（[M1] 使已泄露的旧 JWT 立即在写路径失效）。
    //    只收 POST（SEC-09）；跨站表单提交按 Sec-Fetch-Site 拒绝。
    .route(
      "/api/auth/logout",
      post(move |headers: HeaderMap| async move {
        if headers.get("sec-fetch-site").is_some_and(|v| v == "cross-site") {
          return StatusCode::FORBIDDEN.into_response();
        }
        // [M1] 若请求携带有效 session JWT，原子递增 DB 内 token_version 以立即吊销该会话
        let session_user = headers
          .get_all(axum::http::header::COOKIE)
          .iter()
          .filter_map(|v| v.to_str().ok())
          .find_map(|raw| app_core::session::parse_session_from_cookie_header(Some(raw)));
        if let Some(user) = session_user {
          if let Ok(db) = app_core::db::get_or_init_pool().await {
            if let Err(e) = app_core::session::bump_token_version(&db, user.id).await {
              tracing::warn!(user_id = user.id, error = %e, "logout: failed to bump token_version");
            }
          }
        }
        let secure_flag = if cookie_is_secure { "; Secure" } else { "" };
        let cookie_str =
          format!("session=; HttpOnly; Path=/; Max-Age=0; SameSite=Lax{}", secure_flag);
        let mut response = Redirect::to("/").into_response();
        if let Ok(cookie_val) = cookie_str.parse() {
          response.headers_mut().insert(axum::http::header::SET_COOKIE, cookie_val);
        }
        response
      }),
    )
}

#[cfg(test)]
mod tests {
  use axum::body::Body;
  use axum::http::{header, Method, Request, StatusCode};
  use tower::ServiceExt;

  async fn logout(method: Method, fetch_site: Option<&str>) -> axum::response::Response {
    let mut req = Request::builder().method(method).uri("/api/auth/logout");
    if let Some(site) = fetch_site {
      req = req.header("sec-fetch-site", site);
    }
    super::mount(axum::Router::new(), false)
      .oneshot(req.body(Body::empty()).unwrap())
      .await
      .unwrap()
  }

  fn clears_session(res: &axum::response::Response) -> bool {
    res
      .headers()
      .get_all(header::SET_COOKIE)
      .iter()
      .any(|v| v.to_str().is_ok_and(|v| v.starts_with("session=;") && v.contains("Max-Age=0")))
  }

  /// SEC-09：GET 登出可被 `<img src=/api/auth/logout>` 触发。
  #[tokio::test]
  async fn logout_rejects_get() {
    let res = logout(Method::GET, None).await;
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(!clears_session(&res));
  }

  #[tokio::test]
  async fn logout_post_clears_session_and_redirects_home() {
    for site in [None, Some("same-origin")] {
      let res = logout(Method::POST, site).await;
      assert_eq!(res.status(), StatusCode::SEE_OTHER);
      assert_eq!(res.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()), Some("/"));
      assert!(clears_session(&res));
    }
  }

  #[tokio::test]
  async fn logout_rejects_cross_site_post() {
    let res = logout(Method::POST, Some("cross-site")).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert!(!clears_session(&res));
  }

  #[test]
  fn callback_error_maps_banned_account_distinctly() {
    let banned = app_core::error::AppError::auth(app_core::auth::ACCOUNT_BANNED_ERROR_CODE);
    assert_eq!(super::callback_error_query_code(&banned), "account_banned");
    let generic = app_core::error::AppError::auth("token exchange failed");
    assert_eq!(super::callback_error_query_code(&generic), "auth_failed");
  }
}
