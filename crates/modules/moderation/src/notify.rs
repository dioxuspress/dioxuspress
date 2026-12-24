//! 有内容进审核队列时给管理员发邮件。
//!
//! 配置全在环境变量里，缺任何一项就只记 warn、不发：
//! - `MODERATION_NOTIFY_EMAIL`：收件人
//! - `SMTP_HOST` / `SMTP_USERNAME` / `SMTP_PASSWORD`
//! - `SMTP_PORT`：默认 465（隐式 TLS）；其他端口走 STARTTLS
//! - `SMTP_FROM`：发件人，默认同 `SMTP_USERNAME`
//!
//! 发信在后台任务里做，失败只记日志：通知丢了不影响提交，内容仍在队列里。

use app_core::mailer::{self, MailerConfig};

/// 邮件里正文快照最多带多少字符。
const CONTENT_PREVIEW_CHARS: usize = 2000;

/// 一条待审内容的摘要，邮件只用这些字段。
pub struct PendingItem {
  pub kind: String,
  pub ref_path: String,
  pub reason: String,
  pub score: f32,
  pub content: String,
  pub image_count: usize,
}

fn render(item: &PendingItem, base_url: &str) -> (String, String) {
  let subject = format!("[待审核] {} {}", item.kind, item.ref_path);
  let preview: String = item.content.chars().take(CONTENT_PREVIEW_CHARS).collect();
  let truncated = if preview.len() < item.content.len() { "\n…（已截断）" } else { "" };
  let body = format!(
    "有一条内容等待人工审核，通过之前不会公开显示。\n\n\
     类型：{}\n位置：{}\n原因：{}\n分数：{:.2}\n图片：{} 张\n\n\
     审核队列：{}/admin/moderation\n\n---- 内容 ----\n{}{}\n",
    item.kind,
    item.ref_path,
    item.reason,
    item.score,
    item.image_count,
    base_url.trim_end_matches('/'),
    preview,
    truncated,
  );
  (subject, body)
}

async fn send(item: PendingItem) -> Result<(), String> {
  let to = std::env::var("MODERATION_NOTIFY_EMAIL")
    .ok()
    .map(|v| v.trim().to_string())
    .filter(|v| !v.is_empty())
    .ok_or_else(|| "MODERATION_NOTIFY_EMAIL 未设置".to_string())?;
  let cfg = MailerConfig::from_env()?;
  let base_url = std::env::var("BASE_URL").unwrap_or_default();
  let (subject, body) = render(&item, &base_url);
  mailer::send_text(&cfg, &to, &subject, body).await
}

/// 后台发通知邮件；不等结果。
pub fn notify_admin(item: PendingItem) {
  let kind = item.kind.clone();
  let ref_path = item.ref_path.clone();
  tokio::spawn(async move {
    match send(item).await {
      Ok(()) => tracing::info!(kind = %kind, ref_path = %ref_path, "moderation: admin notified"),
      Err(e) => tracing::warn!(
        error = %e,
        kind = %kind,
        ref_path = %ref_path,
        "moderation: admin notification not sent"
      ),
    }
  });
}

#[cfg(test)]
mod tests {
  use super::*;

  fn item(content: &str) -> PendingItem {
    PendingItem {
      kind: "comment".into(),
      ref_path: "blog:welcome".into(),
      reason: "LLM 审核失败，待人工复核".into(),
      score: 0.0,
      content: content.into(),
      image_count: 1,
    }
  }

  #[test]
  fn render_links_queue_and_includes_content() {
    let (subject, body) = render(&item("你好"), "https://my.site/");
    assert_eq!(subject, "[待审核] comment blog:welcome");
    assert!(body.contains("https://my.site/admin/moderation"));
    assert!(body.contains("LLM 审核失败"));
    assert!(body.ends_with("你好\n"));
  }

  #[test]
  fn render_truncates_long_content_by_chars() {
    let long = "审".repeat(CONTENT_PREVIEW_CHARS + 10);
    let (_, body) = render(&item(&long), "");
    assert!(body.contains("（已截断）"));
    let shown = body.split("---- 内容 ----\n").nth(1).unwrap_or_default();
    assert_eq!(shown.matches('审').count(), CONTENT_PREVIEW_CHARS);
  }
}
