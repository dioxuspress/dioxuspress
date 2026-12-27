//! Sitemap / Atom feed / robots.txt 构建器（Phase 2.4）。
//!
//! 把纯字符串组装放在 widgets crate 里方便单测。HTTP 路由由
//! `crates/app/src/main.rs` 的 Axum 自定义路由绑定到这些函数上。
//!
//! ## 设计要点
//! 1. **URL 转义**：内容页的 slug 可能含 `&`、空格等，按 XML 1.0
//!    最小集合转义（`&`/`<`/`>`/`'`/`"`)。
//! 2. **失败容错**：缺失日期 / 描述 → 跳过对应字段（`<lastmod>` /
//!    `<description>`），不输出空标签。
//! 3. **不依赖 dioxus**：此模块仅用 std 字符串拼接，零运行时开销。
//! 4. **base_url 归一化**：尾随 `/` 自动剔除；与 [`crate::seo::build_canonical`]
//!    保持一致。

use serde::{Deserialize, Serialize};

/// sitemap / atom feed 共用的内容条目。
///
/// 由 server fn 把 `BlogPostSummary` / `DocSummary` / 其它列表数据
/// 映射到本结构后批量入参。`url` 必须是 `path` 形式（`/blog/foo`），
/// 由 builder 拼接 `base_url`。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContentEntry {
  pub url_path: String,
  pub title: String,
  pub description: String,
  /// ISO 8601 日期（如 `2026-01-15`）；空字符串表示未提供。
  pub date: String,
  pub tags: Vec<String>,
}

/// XML 1.0 最小转义。仅替换 5 个保留字符。
fn xml_escape(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  for ch in s.chars() {
    match ch {
      '&' => out.push_str("&amp;"),
      '<' => out.push_str("&lt;"),
      '>' => out.push_str("&gt;"),
      '"' => out.push_str("&quot;"),
      '\'' => out.push_str("&apos;"),
      _ => out.push(ch),
    }
  }
  out
}

fn join_url(base_url: &str, path: &str) -> String {
  let base = base_url.trim_end_matches('/');
  if path.starts_with('/') {
    format!("{}{}", base, path)
  } else {
    format!("{}/{}", base, path)
  }
}

/// 构造 `sitemap.xml` 字符串。
///
/// - `entries`：所有要收录的内容页（任意模块）。
/// - `base_url`：站点根 URL（含 scheme）。
/// - `static_paths`：站点级固定路径（如 `/`、`/blog`、`/podcast`）。
///   每条以斜杠开头。
pub fn build_sitemap_xml(
  entries: &[ContentEntry],
  static_paths: &[&str],
  base_url: &str,
) -> String {
  let mut out = String::with_capacity(256 + 128 * entries.len());
  out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
  out.push_str("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");

  // 站点级固定路径，无 lastmod。
  for p in static_paths {
    out.push_str("  <url>\n");
    out.push_str(&format!("    <loc>{}</loc>\n", xml_escape(&join_url(base_url, p))));
    out.push_str("  </url>\n");
  }

  for e in entries {
    out.push_str("  <url>\n");
    out.push_str(&format!("    <loc>{}</loc>\n", xml_escape(&join_url(base_url, &e.url_path))));
    if !e.date.is_empty() {
      out.push_str(&format!("    <lastmod>{}</lastmod>\n", xml_escape(&e.date)));
    }
    out.push_str("  </url>\n");
  }

  out.push_str("</urlset>\n");
  out
}

/// 构造 Atom feed XML 字符串。
///
/// - `entries`：博客文章列表（按时间倒序，最近 50 篇由调用方裁剪）。
/// - `site_title` / `site_description`：站点级标题与描述。
/// - `base_url`：站点根 URL。
pub fn build_atom_feed(
  entries: &[ContentEntry],
  site_title: &str,
  site_description: &str,
  base_url: &str,
) -> String {
  build_atom_feed_with_author(entries, site_title, site_description, "", base_url)
}

/// 构造带站点作者（`<author><name>`）的 Atom feed XML 字符串（默认 `/feed.xml`）。
pub fn build_atom_feed_with_author(
  entries: &[ContentEntry],
  site_title: &str,
  site_description: &str,
  site_author: &str,
  base_url: &str,
) -> String {
  build_atom_feed_for_path(
    entries,
    site_title,
    site_description,
    site_author,
    base_url,
    "/feed.xml",
    "",
  )
}

/// 构造指定自链接与频道主页路径的 Atom feed XML 字符串（用于独立频道订阅源，如 `/papers/feed.xml`）。
pub fn build_atom_feed_for_path(
  entries: &[ContentEntry],
  site_title: &str,
  site_description: &str,
  site_author: &str,
  base_url: &str,
  self_path: &str,
  html_path: &str,
) -> String {
  let mut out = String::with_capacity(512 + 256 * entries.len());
  out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
  out.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");

  out.push_str(&format!("  <title>{}</title>\n", xml_escape(site_title)));
  if !site_description.is_empty() {
    out.push_str(&format!("  <subtitle>{}</subtitle>\n", xml_escape(site_description)));
  }
  if !site_author.trim().is_empty() {
    out.push_str(&format!("  <author><name>{}</name></author>\n", xml_escape(site_author.trim())));
  }
  let channel_url = if html_path.is_empty() {
    base_url.trim_end_matches('/').to_string()
  } else {
    join_url(base_url, html_path)
  };
  out.push_str(&format!("  <link href=\"{}\"/>\n", xml_escape(&channel_url)));
  out.push_str(&format!(
    "  <link rel=\"self\" href=\"{}\"/>\n",
    xml_escape(&join_url(base_url, self_path))
  ));
  // feed 级 id：使用频道 URL；主站为 base_url，独立频道为 base_url + html_path。
  out.push_str(&format!("  <id>{}</id>\n", xml_escape(&channel_url)));

  // 取第一条 entry 的 date 作为 feed 最新更新；若全空回退到 1970-01-01。
  let updated = entries
    .iter()
    .find_map(|e| if e.date.is_empty() { None } else { Some(atom_date(&e.date)) })
    .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string());
  out.push_str(&format!("  <updated>{}</updated>\n", xml_escape(&updated)));

  for e in entries {
    let url = join_url(base_url, &e.url_path);
    out.push_str("  <entry>\n");
    out.push_str(&format!("    <title>{}</title>\n", xml_escape(&e.title)));
    out.push_str(&format!("    <link href=\"{}\"/>\n", xml_escape(&url)));
    out.push_str(&format!("    <id>{}</id>\n", xml_escape(&url)));
    if !e.date.is_empty() {
      out.push_str(&format!("    <updated>{}</updated>\n", xml_escape(&atom_date(&e.date))));
    }
    if !e.description.is_empty() {
      out.push_str(&format!("    <summary>{}</summary>\n", xml_escape(&e.description)));
    }
    for tag in &e.tags {
      out.push_str(&format!("    <category term=\"{}\"/>\n", xml_escape(tag)));
    }
    out.push_str("  </entry>\n");
  }

  out.push_str("</feed>\n");
  out
}

/// Channel metadata for [`build_podcast_rss_xml`] (RSS 2.0 + iTunes + Atom self link).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PodcastFeedChannel {
  pub title: String,
  pub description: String,
  /// HTML landing page path (e.g. `"/podcast"`).
  pub link_path: String,
  /// Feed self URL path (e.g. `"/podcast/feed.xml"`).
  pub self_path: String,
  /// BCP 47 language tag (e.g. `"zh-CN"` or `"en-US"`).
  pub language: String,
  /// Publisher / author name (`<itunes:author>`).
  pub author: String,
  /// Optional cover artwork path or absolute URL (`<itunes:image>` / `<image>`).
  pub image_url: Option<String>,
  /// Optional iTunes primary category (e.g. `"Technology"`).
  pub category: Option<String>,
  /// Optional owner email for `<itunes:owner><itunes:email>` directory verification
  /// (e.g. Xiaoyuzhou / Spotify ownership checks). Omitted by default for privacy.
  #[serde(default)]
  pub owner_email: Option<String>,
}

/// Episode metadata for [`build_podcast_rss_xml`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PodcastFeedEpisode {
  /// Episode permalink path (e.g. `"/podcast/paper-2612-34628"`).
  pub link_path: String,
  pub title: String,
  pub description: String,
  /// Publication date (`YYYY-MM-DD`, RFC 3339, or RFC 2822); empty or invalid omits `<pubDate>`.
  pub pub_date: String,
  /// Playable audio URL (site-relative `/...` or absolute `https://...`). Empty skips the item.
  pub audio_url: String,
  /// Audio byte length for `<enclosure length="..."/>` (`0` when unknown/remote).
  pub audio_bytes: u64,
  /// Audio MIME type for `<enclosure type="..."/>` (defaults to `"audio/mpeg"` if empty).
  pub audio_mime: String,
  /// Duration string for `<itunes:duration>` (e.g. `"05:01"` or `"1:02:05"`).
  pub duration: String,
  /// Optional episode category (`<category>`).
  pub category: Option<String>,
  /// Episode topic tags (`<itunes:keywords>`).
  pub tags: Vec<String>,
  /// Optional episode author / guest (`<itunes:author>`).
  pub author: Option<String>,
}

fn resolve_feed_url(url: &str, base_url: &str) -> String {
  if url.starts_with("http://") || url.starts_with("https://") || base_url.is_empty() {
    url.to_string()
  } else {
    join_url(base_url, url)
  }
}

/// Validate an optional podcast owner email for `<itunes:owner><itunes:email>`.
/// Rejects control chars, embedded whitespace, or malformed addresses lacking a domain dot.
fn clean_owner_email(raw: Option<&str>) -> Option<&str> {
  let raw = raw?;
  if raw.chars().any(char::is_control) {
    return None;
  }
  let trimmed = raw.trim();
  if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
    return None;
  }
  let (local, domain) = trimmed.split_once('@')?;
  if local.is_empty()
    || domain.is_empty()
    || domain.contains('@')
    || domain.starts_with('.')
    || domain.ends_with('.')
    || !domain.contains('.')
  {
    return None;
  }
  Some(trimmed)
}

/// Convert `YYYY-MM-DD`, RFC 3339, or RFC 2822 timestamps into RSS 2.0 RFC 2822 format.
fn rss_pub_date(raw: &str) -> Option<String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return None;
  }
  if let Ok(date) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
    let dt = date.and_hms_opt(0, 0, 0)?;
    return Some(
      chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(dt, chrono::Utc).to_rfc2822(),
    );
  }
  if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
    return Some(dt.with_timezone(&chrono::Utc).to_rfc2822());
  }
  if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(trimmed) {
    return Some(dt.to_rfc2822());
  }
  None
}

/// Convert `"MM:SS"`, `"HH:MM:SS"`, or integer-second durations into Apple Podcasts' recommended
/// integer-second string (e.g. `"05:01"` -> `"301"`, `"1:02:05"` -> `"3725"`).
/// Falls back to the trimmed raw string for non-standard non-empty inputs; returns `None` for empty/zero.
fn rss_duration_value(raw: &str) -> Option<String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return None;
  }
  if trimmed.bytes().all(|b| b.is_ascii_digit()) {
    let secs = trimmed.parse::<u64>().ok()?;
    return (secs > 0).then(|| secs.to_string());
  }
  let parts: Vec<&str> = trimmed.split(':').collect();
  let total_secs = match parts.as_slice() {
    [m, s] => match (m.trim().parse::<u64>(), s.trim().parse::<u64>()) {
      (Ok(mins), Ok(secs)) if secs < 60 => mins.checked_mul(60)?.checked_add(secs),
      _ => return Some(trimmed.to_string()),
    },
    [h, m, s] => {
      match (h.trim().parse::<u64>(), m.trim().parse::<u64>(), s.trim().parse::<u64>()) {
        (Ok(hours), Ok(mins), Ok(secs)) if mins < 60 && secs < 60 => {
          hours.checked_mul(3600)?.checked_add(mins.checked_mul(60)?)?.checked_add(secs)
        }
        _ => return Some(trimmed.to_string()),
      }
    }
    _ => return Some(trimmed.to_string()),
  }?;
  (total_secs > 0).then(|| total_secs.to_string())
}

/// Build a Podcast RSS 2.0 feed with iTunes & Atom extensions (`/podcast/feed.xml`).
///
/// Episodes without a non-empty `audio_url` are skipped because podcast clients require
/// a playable `<enclosure>` per `<item>`.
pub fn build_podcast_rss_xml(
  channel: &PodcastFeedChannel,
  episodes: &[PodcastFeedEpisode],
  base_url: &str,
) -> String {
  let playable: Vec<&PodcastFeedEpisode> =
    episodes.iter().filter(|ep| !ep.audio_url.trim().is_empty()).collect();
  let mut out = String::with_capacity(1024 + 512 * playable.len());
  let channel_link = resolve_feed_url(&channel.link_path, base_url);
  let self_link = resolve_feed_url(&channel.self_path, base_url);

  out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
  out.push_str(
    "<rss version=\"2.0\" xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\" xmlns:content=\"http://purl.org/rss/1.0/modules/content/\" xmlns:atom=\"http://www.w3.org/2005/Atom\">\n",
  );
  out.push_str("  <channel>\n");
  out.push_str(&format!("    <title>{}</title>\n", xml_escape(channel.title.trim())));
  out.push_str(&format!("    <link>{}</link>\n", xml_escape(&channel_link)));
  out.push_str(&format!(
    "    <description>{}</description>\n",
    xml_escape(channel.description.trim())
  ));
  if !channel.language.trim().is_empty() {
    out.push_str(&format!("    <language>{}</language>\n", xml_escape(channel.language.trim())));
  }
  out.push_str(&format!(
    "    <atom:link href=\"{}\" rel=\"self\" type=\"application/rss+xml\"/>\n",
    xml_escape(&self_link)
  ));
  if let Some(last_build) = playable.iter().find_map(|ep| rss_pub_date(&ep.pub_date)) {
    out.push_str(&format!("    <lastBuildDate>{}</lastBuildDate>\n", xml_escape(&last_build)));
  }
  if !channel.author.trim().is_empty() {
    out.push_str(&format!(
      "    <itunes:author>{}</itunes:author>\n",
      xml_escape(channel.author.trim())
    ));
  }
  if let Some(email) = clean_owner_email(channel.owner_email.as_deref()) {
    let owner_name =
      if !channel.author.trim().is_empty() { channel.author.trim() } else { channel.title.trim() };
    out.push_str("    <itunes:owner>\n");
    out.push_str(&format!("      <itunes:name>{}</itunes:name>\n", xml_escape(owner_name)));
    out.push_str(&format!("      <itunes:email>{}</itunes:email>\n", xml_escape(email)));
    out.push_str("    </itunes:owner>\n");
  }
  if !channel.description.trim().is_empty() {
    out.push_str(&format!(
      "    <itunes:summary>{}</itunes:summary>\n",
      xml_escape(channel.description.trim())
    ));
  }
  out.push_str("    <itunes:explicit>false</itunes:explicit>\n");
  out.push_str("    <itunes:type>episodic</itunes:type>\n");
  if let Some(img) = channel.image_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
    let img_abs = resolve_feed_url(img, base_url);
    let img_esc = xml_escape(&img_abs);
    out.push_str(&format!("    <itunes:image href=\"{img_esc}\"/>\n"));
    out.push_str("    <image>\n");
    out.push_str(&format!("      <url>{img_esc}</url>\n"));
    out.push_str(&format!("      <title>{}</title>\n", xml_escape(channel.title.trim())));
    out.push_str(&format!("      <link>{}</link>\n", xml_escape(&channel_link)));
    out.push_str("    </image>\n");
  }
  if let Some(cat) = channel.category.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
    out.push_str(&format!("    <itunes:category text=\"{}\"/>\n", xml_escape(cat)));
  }

  for ep in playable {
    let item_link = resolve_feed_url(&ep.link_path, base_url);
    let audio_abs = resolve_feed_url(ep.audio_url.trim(), base_url);
    let mime = if ep.audio_mime.trim().is_empty() { "audio/mpeg" } else { ep.audio_mime.trim() };

    out.push_str("    <item>\n");
    out.push_str(&format!("      <title>{}</title>\n", xml_escape(ep.title.trim())));
    out.push_str(&format!("      <link>{}</link>\n", xml_escape(&item_link)));
    out.push_str(&format!("      <guid isPermaLink=\"true\">{}</guid>\n", xml_escape(&item_link)));
    if let Some(pub_date) = rss_pub_date(&ep.pub_date) {
      out.push_str(&format!("      <pubDate>{}</pubDate>\n", xml_escape(&pub_date)));
    }
    if !ep.description.trim().is_empty() {
      let desc = xml_escape(ep.description.trim());
      out.push_str(&format!("      <description>{desc}</description>\n"));
      out.push_str(&format!("      <itunes:summary>{desc}</itunes:summary>\n"));
    }
    out.push_str(&format!(
      "      <enclosure url=\"{}\" length=\"{}\" type=\"{}\"/>\n",
      xml_escape(&audio_abs),
      ep.audio_bytes,
      xml_escape(mime)
    ));
    if let Some(dur) = rss_duration_value(&ep.duration) {
      out.push_str(&format!("      <itunes:duration>{}</itunes:duration>\n", xml_escape(&dur)));
    }
    out.push_str("      <itunes:explicit>false</itunes:explicit>\n");
    if let Some(author) = ep.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
      out.push_str(&format!("      <itunes:author>{}</itunes:author>\n", xml_escape(author)));
    }
    if let Some(cat) = ep.category.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
      out.push_str(&format!("      <category>{}</category>\n", xml_escape(cat)));
    }
    let clean_tags: Vec<&str> =
      ep.tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
    if !clean_tags.is_empty() {
      out.push_str(&format!(
        "      <itunes:keywords>{}</itunes:keywords>\n",
        xml_escape(&clean_tags.join(", "))
      ));
    }
    out.push_str("    </item>\n");
  }

  out.push_str("  </channel>\n");
  out.push_str("</rss>\n");
  out
}

/// 构造 `robots.txt` 文本：允许所有爬虫，挡掉要登录的页面（爬到也只有登录提示，
/// 占抓取配额），sitemap 链接到当前 base_url。
pub fn build_robots_txt(base_url: &str) -> String {
  let sitemap = join_url(base_url, "/sitemap.xml");
  let disallow: String = ROBOTS_DISALLOW.iter().map(|p| format!("Disallow: {p}\n")).collect();
  format!("User-agent: *\nAllow: /\n{disallow}\nSitemap: {sitemap}\n")
}

/// 只有登录用户有意义且无公开入口的路径（管理后台、个人页）。
/// - `/topics/new` 不放 Disallow：防止旧链接触发 Search Console「已被 robots.txt 屏蔽」告警，
///   改由匿名 SSR 不渲染 `<a href="/topics/new">` + 服务端 `X-Robots-Tag: noindex, nofollow` 控制。
/// - `/api/` 不挡：搜索引擎渲染页面时客户端会调 server fn，挡了可能拿不到内容。
const ROBOTS_DISALLOW: &[&str] = &["/admin", "/me/"];

/// Atom 的 `<updated>` 必须是 RFC 3339 日期时间（G7）。内容 frontmatter 多为
/// `YYYY-MM-DD`，补成当天 0 点 UTC；已带时间的原样输出。
fn atom_date(date: &str) -> String {
  if chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok() {
    format!("{date}T00:00:00Z")
  } else {
    date.to_string()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn entry(url_path: &str, title: &str, date: &str) -> ContentEntry {
    ContentEntry {
      url_path: url_path.to_string(),
      title: title.to_string(),
      description: format!("desc of {}", title),
      date: date.to_string(),
      tags: vec!["rust".to_string()],
    }
  }

  #[test]
  fn xml_escape_handles_all_reserved_chars() {
    assert_eq!(xml_escape("a & b < c > d \" e ' f"), "a &amp; b &lt; c &gt; d &quot; e &apos; f");
  }

  #[test]
  fn join_url_handles_trailing_slash_in_base() {
    assert_eq!(join_url("https://x.com/", "/foo"), "https://x.com/foo");
    assert_eq!(join_url("https://x.com", "foo"), "https://x.com/foo");
  }

  #[test]
  fn sitemap_xml_basic_shape() {
    let entries = vec![
      entry("/blog/welcome", "Welcome", "2026-01-15"),
      entry("/blog/foo", "Foo", ""), // 缺失 date 跳过 lastmod
    ];
    let xml = build_sitemap_xml(&entries, &["/", "/blog"], "https://example.com");
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"));
    // 静态路径：`/` 拼接后是 `https://example.com/`（保留尾斜杠）
    assert!(xml.contains("<loc>https://example.com/</loc>"));
    assert!(xml.contains("<loc>https://example.com/blog</loc>"));
    // 内容路径
    assert!(xml.contains("<loc>https://example.com/blog/welcome</loc>"));
    assert!(xml.contains("<lastmod>2026-01-15</lastmod>"));
    // 缺失 date 不输出 lastmod
    assert!(xml.contains("<loc>https://example.com/blog/foo</loc>"));
    // 但只能有一处 lastmod（welcome 的）
    assert_eq!(xml.matches("<lastmod>").count(), 1);
    assert!(xml.ends_with("</urlset>\n"));
  }

  #[test]
  fn sitemap_xml_escapes_special_chars_in_url_and_title() {
    let entries = vec![entry("/blog/a&b", "Hello & World", "2026-01-15")];
    let xml = build_sitemap_xml(&entries, &[], "https://example.com");
    assert!(xml.contains("/blog/a&amp;b"));
    // title 不进 sitemap，所以不验证
  }

  #[test]
  fn atom_feed_basic_shape() {
    let entries =
      vec![entry("/blog/a", "Post A", "2026-02-15"), entry("/blog/b", "Post B", "2026-01-10")];
    let xml =
      build_atom_feed(&entries, "Rust in Everything", "Rust ecosystem", "https://example.com/");
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
    assert!(xml.contains("<title>Rust in Everything</title>"));
    assert!(xml.contains("<subtitle>Rust ecosystem</subtitle>"));
    // self link to feed.xml
    assert!(xml.contains("href=\"https://example.com/feed.xml\""));
    // entries
    assert!(xml.contains("<title>Post A</title>"));
    assert!(xml.contains("<title>Post B</title>"));
    // updated 取最新（首条）；Atom 要求 RFC 3339，纯日期补成当天 0 点 UTC（G7）
    assert!(xml.contains("<updated>2026-02-15T00:00:00Z</updated>"));
    assert!(!xml.contains("<updated>2026-01-10</updated>"));
    assert!(xml.contains("<updated>2026-01-10T00:00:00Z</updated>"));
    // category from tags
    assert!(xml.contains("<category term=\"rust\"/>"));
    assert!(xml.ends_with("</feed>\n"));
  }

  #[test]
  fn atom_feed_for_custom_channel_path() {
    let entries = vec![entry("/papers/2611.15789", "Paper A", "2026-11-19")];
    let xml = build_atom_feed_for_path(
      &entries,
      "Rust in Everything · 论文速递",
      "Daily papers",
      "RIE",
      "https://rustineverything.app/",
      "/papers/feed.xml",
      "/papers",
    );
    assert!(xml.contains("<link href=\"https://rustineverything.app/papers\"/>"), "{xml}");
    assert!(
      xml.contains("<link rel=\"self\" href=\"https://rustineverything.app/papers/feed.xml\"/>"),
      "{xml}"
    );
    assert!(xml.contains("<id>https://rustineverything.app/papers</id>"), "{xml}");
    assert!(
      xml.contains("<link href=\"https://rustineverything.app/papers/2611.15789\"/>"),
      "{xml}"
    );
  }

  #[test]
  fn atom_feed_skips_empty_optional_fields() {
    let mut e = entry("/blog/x", "X", "");
    e.description = String::new();
    e.tags.clear();
    let xml = build_atom_feed(&[e], "Site", "", "https://example.com");
    // 缺日期 / 描述 / category，全都不输出
    assert!(!xml.contains("<updated></updated>"));
    assert!(!xml.contains("<summary></summary>"));
    assert!(!xml.contains("<category"));
    // 但 entry 仍存在
    assert!(xml.contains("<title>X</title>"));
    // 缺 site_description 不输出 subtitle
    assert!(!xml.contains("<subtitle>"));
    // 全空时 feed 级 updated 走 1970 兜底
    assert!(xml.contains("<updated>1970-01-01T00:00:00Z</updated>"));
  }

  #[test]
  fn atom_feed_includes_author_when_provided() {
    let entries = vec![entry("/blog/a", "Post A", "2026-02-15")];
    let xml = build_atom_feed_with_author(
      &entries,
      "Rust in Everything",
      "Rust ecosystem",
      "yuxuetr",
      "https://example.com/",
    );
    assert!(xml.contains("<author><name>yuxuetr</name></author>"));
  }

  #[test]
  fn robots_txt_includes_sitemap_url() {
    let expected = "User-agent: *\nAllow: /\nDisallow: /admin\nDisallow: /me/\n\
                    \nSitemap: https://example.com/sitemap.xml\n";
    assert_eq!(build_robots_txt("https://example.com"), expected);
    // 末尾斜杠也能正确处理
    assert_eq!(build_robots_txt("https://example.com/"), expected);
  }

  #[test]
  fn podcast_rss_builds_valid_itunes_feed_and_skips_missing_audio() {
    let channel = PodcastFeedChannel {
      title: "Site · Deep Podcast".to_string(),
      description: "Tech & Rust <audio> talks".to_string(),
      link_path: "/podcast".to_string(),
      self_path: "/podcast/feed.xml".to_string(),
      language: "zh-CN".to_string(),
      author: "DioxusPress".to_string(),
      image_url: Some("/images/og-default.jpg".to_string()),
      category: Some("Technology".to_string()),
      owner_email: None,
    };
    let episodes = vec![
      PodcastFeedEpisode {
        link_path: "/podcast/ep-1".to_string(),
        title: "EP1 & Deep Dive".to_string(),
        description: "Summary <1>".to_string(),
        pub_date: "2026-12-25".to_string(),
        audio_url: "/podcasts/ep-1/ep1.mp3".to_string(),
        audio_bytes: 5_432_100,
        audio_mime: "audio/mpeg".to_string(),
        duration: "05:01".to_string(),
        category: Some("Paper Deep Dive".to_string()),
        tags: vec!["AI".to_string(), "Rust & Systems".to_string()],
        author: Some("Alice".to_string()),
      },
      PodcastFeedEpisode {
        link_path: "/podcast/ep-no-audio".to_string(),
        title: "No Audio Yet".to_string(),
        description: "Pending".to_string(),
        pub_date: "2026-12-24".to_string(),
        audio_url: "   ".to_string(),
        audio_bytes: 0,
        audio_mime: String::new(),
        duration: String::new(),
        category: None,
        tags: vec![],
        author: None,
      },
      PodcastFeedEpisode {
        link_path: "/podcast/ep-remote".to_string(),
        title: "Remote Audio".to_string(),
        description: String::new(),
        pub_date: "2026-12-23T08:30:00Z".to_string(),
        audio_url: "https://cdn.example.com/audio.m4a".to_string(),
        audio_bytes: 0,
        audio_mime: "audio/mp4".to_string(),
        duration: "1:02:05".to_string(),
        category: None,
        tags: vec![],
        author: None,
      },
    ];

    let xml = build_podcast_rss_xml(&channel, &episodes, "https://example.com/");
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\""), "{xml}");
    assert!(xml.contains("xmlns:content=\"http://purl.org/rss/1.0/modules/content/\""), "{xml}");
    assert!(xml.contains("xmlns:atom=\"http://www.w3.org/2005/Atom\""), "{xml}");
    assert!(xml.contains("<title>Site · Deep Podcast</title>"), "{xml}");
    assert!(
      xml.contains("<description>Tech &amp; Rust &lt;audio&gt; talks</description>"),
      "{xml}"
    );
    assert!(
      xml.contains("<atom:link href=\"https://example.com/podcast/feed.xml\" rel=\"self\" type=\"application/rss+xml\"/>"),
      "{xml}"
    );
    assert!(
      xml.contains("<itunes:image href=\"https://example.com/images/og-default.jpg\"/>"),
      "{xml}"
    );
    assert!(xml.contains("<itunes:category text=\"Technology\"/>"), "{xml}");
    assert!(xml.contains("<itunes:explicit>false</itunes:explicit>"), "{xml}");
    assert!(xml.contains("<itunes:type>episodic</itunes:type>"), "{xml}");
    assert!(!xml.contains("<itunes:owner>"), "owner tag must be omitted by default: {xml}");
    assert!(
      xml.contains("<lastBuildDate>Fri, 25 Dec 2026 00:00:00 +0000</lastBuildDate>"),
      "{xml}"
    );

    // EP1 present with escaped title/desc, RFC 2822 pubDate, enclosure, integer-second duration, tags
    assert!(xml.contains("<title>EP1 &amp; Deep Dive</title>"), "{xml}");
    assert!(
      xml.contains("<guid isPermaLink=\"true\">https://example.com/podcast/ep-1</guid>"),
      "{xml}"
    );
    assert!(xml.contains("<pubDate>Fri, 25 Dec 2026 00:00:00 +0000</pubDate>"), "{xml}");
    assert!(xml.contains("<description>Summary &lt;1&gt;</description>"), "{xml}");
    assert!(
      xml.contains("<enclosure url=\"https://example.com/podcasts/ep-1/ep1.mp3\" length=\"5432100\" type=\"audio/mpeg\"/>"),
      "{xml}"
    );
    assert!(xml.contains("<itunes:duration>301</itunes:duration>"), "{xml}");
    assert!(xml.contains("<itunes:author>Alice</itunes:author>"), "{xml}");
    assert!(xml.contains("<category>Paper Deep Dive</category>"), "{xml}");
    assert!(xml.contains("<itunes:keywords>AI, Rust &amp; Systems</itunes:keywords>"), "{xml}");

    // Episode without audio is skipped
    assert!(!xml.contains("No Audio Yet"), "{xml}");

    // Remote episode keeps external audio URL, integer-second duration, and RFC 3339 -> RFC 2822 conversion
    assert!(
      xml.contains(
        "<enclosure url=\"https://cdn.example.com/audio.m4a\" length=\"0\" type=\"audio/mp4\"/>"
      ),
      "{xml}"
    );
    assert!(xml.contains("<itunes:duration>3725</itunes:duration>"), "{xml}");
    assert!(xml.contains("<pubDate>Wed, 23 Dec 2026 08:30:00 +0000</pubDate>"), "{xml}");
    assert_eq!(xml.matches("<item>").count(), 2);
    assert!(xml.ends_with("</rss>\n"));
  }

  #[test]
  fn podcast_rss_emits_itunes_owner_only_for_valid_email() {
    let mut channel = PodcastFeedChannel {
      title: "Show".to_string(),
      description: "Desc".to_string(),
      link_path: "/podcast".to_string(),
      self_path: "/podcast/feed.xml".to_string(),
      language: "zh-CN".to_string(),
      author: "Host & Co".to_string(),
      image_url: None,
      category: None,
      owner_email: Some("  podcast@example.com  ".to_string()),
    };
    let xml = build_podcast_rss_xml(&channel, &[], "https://example.com");
    assert!(xml.contains("<itunes:owner>"), "{xml}");
    assert!(xml.contains("<itunes:name>Host &amp; Co</itunes:name>"), "{xml}");
    assert!(xml.contains("<itunes:email>podcast@example.com</itunes:email>"), "{xml}");

    for invalid in [
      "",
      "   ",
      "no-at-sign",
      "a@b",
      "a@b.",
      "a@.b",
      "a b@example.com",
      "a@example.com\n",
      "a@b@c.com",
    ] {
      channel.owner_email = Some(invalid.to_string());
      let bad_xml = build_podcast_rss_xml(&channel, &[], "https://example.com");
      assert!(!bad_xml.contains("<itunes:owner>"), "invalid email {invalid:?} leaked: {bad_xml}");
    }
  }

  #[test]
  fn rss_duration_value_converts_clock_strings_to_seconds() {
    assert_eq!(rss_duration_value("05:01").as_deref(), Some("301"));
    assert_eq!(rss_duration_value("22:11").as_deref(), Some("1331"));
    assert_eq!(rss_duration_value("1:02:05").as_deref(), Some("3725"));
    assert_eq!(rss_duration_value("420").as_deref(), Some("420"));
    assert_eq!(rss_duration_value("00:00"), None);
    assert_eq!(rss_duration_value("0"), None);
    assert_eq!(rss_duration_value("   "), None);
    assert_eq!(rss_duration_value("about 5m").as_deref(), Some("about 5m"));
  }
}
