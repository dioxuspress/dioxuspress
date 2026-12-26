//! SEO 注入（Phase 2.3）。
//!
//! 给定 [`crate::PostMetadata`] 和当前页面 URL，在 `<head>` 注入：
//! - `<title>`
//! - `<meta name="description">` / `<meta name="keywords">`
//! - Open Graph: `og:title` / `og:description` / `og:image` / `og:url` / `og:type`
//! - Twitter Card: `twitter:card` / `twitter:title` / `twitter:description` / `twitter:image`
//! - `<link rel="canonical">`
//! - `<script type="application/ld+json">` Article schema
//!
//! 设计要点：
//! 1. **不注入空 meta**：`description / keywords / image / author` 缺失时
//!    完全不输出对应 `<meta>`，避免 Lighthouse 检测到空 description。
//! 2. **canonical 自动派生**：未提供时使用 `base_url + path` 拼接；提供时
//!    保留原值（用于跨域同步内容）。
//! 3. **JSON-LD 容错**：序列化失败时退化为不输出 schema 节点，不 panic。
//! 4. **无副作用**：函数返回 `Element`，调用方决定挂在哪一棵 vdom 树上。
//!
//! ## 用法
//! ```ignore
//! use widgets::{parse_mdx, inject_seo};
//! let (meta, _body) = parse_mdx(&content);
//! rsx! {
//!     {inject_seo(&meta, "/blog/welcome", "https://example.com")}
//!     // ... rest of page
//! }
//! ```
//!
//! `base_url` 必填且应为站点公开访问根（含 scheme），通常从 `BASE_URL`
//! 环境变量读出。

use dioxus::prelude::*;

use crate::mdx::PostMetadata;

/// Phase 2.3: 返回站点根 URL（含 scheme），给 `inject_seo`
/// 拼接 canonical URL 使用。服务端读 `BASE_URL` 环境变量；未
/// 设置时返回空串（不报错，由 inject_seo 降级使用相对路径）。
#[post("/api/seo/base-url")]
pub async fn get_seo_base_url() -> Result<String, ServerFnError> {
  #[cfg(feature = "server")]
  {
    Ok(std::env::var("BASE_URL").unwrap_or_default())
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(String::new())
  }
}

/// 注入 SEO 元信息到当前页面 `<head>`。
///
/// - `meta`：MDX frontmatter 解析结果。
/// - `path`：当前页面路径（如 `/blog/welcome`）。允许带 leading slash 与否；
///   会自动归一化。
/// - `base_url`：站点根 URL（必须以 `http://` 或 `https://` 开头）。
pub fn inject_seo(meta: &PostMetadata, path: &str, base_url: &str) -> Element {
  let canonical = build_canonical(meta.canonical.as_deref(), path, base_url);
  let json_ld = build_json_ld(meta, &canonical, base_url);
  // 文章没配图时用站点默认分享图，分享卡片不至于空白
  let default_img = default_og_image();
  let image =
    absolute_url(meta.image.as_deref().filter(|s| !s.is_empty()).unwrap_or(&default_img), base_url);

  rsx! {
      crate::browser::PageTitle { title: page_title(&meta.title) }
      if let Some(desc) = meta.description.as_ref() {
          if !desc.is_empty() {
              document::Meta { name: "description", content: "{desc}" }
          }
      }
      if let Some(kw) = meta.keywords.as_ref() {
          if !kw.is_empty() {
              document::Meta { name: "keywords", content: "{kw}" }
          }
      }

      // ── Open Graph ──
      document::Meta { property: "og:title", content: "{meta.title}" }
      document::Meta { property: "og:type", content: "article" }
      document::Meta { property: "og:url", content: "{canonical}" }
      if let Some(desc) = meta.description.as_ref() {
          if !desc.is_empty() {
              document::Meta { property: "og:description", content: "{desc}" }
          }
      }
      document::Meta { property: "og:image", content: "{image}" }
      document::Meta { property: "og:site_name", content: site_name() }

      // ── Twitter Card ──
      document::Meta { name: "twitter:card", content: "summary_large_image" }
      if let Some(site_handle) = twitter_site() {
          document::Meta { name: "twitter:site", content: "{site_handle}" }
      }
      document::Meta { name: "twitter:title", content: "{meta.title}" }
      if let Some(desc) = meta.description.as_ref() {
          if !desc.is_empty() {
              document::Meta { name: "twitter:description", content: "{desc}" }
          }
      }
      document::Meta { name: "twitter:image", content: "{image}" }

      // ── Canonical link ──
      document::Link { rel: "canonical", href: "{canonical}" }

      // ── JSON-LD article schema ──
      if let Some(ld) = json_ld {
          document::Script { r#type: "application/ld+json", "{ld}" }
      }
  }
}

#[derive(Clone)]
struct SiteSeoMeta {
  site_name: String,
  og_image: String,
  twitter_handle: Option<String>,
  in_language: &'static str,
}

fn site_seo_slot() -> &'static std::sync::RwLock<SiteSeoMeta> {
  use std::sync::{OnceLock, RwLock};
  static META: OnceLock<RwLock<SiteSeoMeta>> = OnceLock::new();
  META.get_or_init(|| {
    #[derive(serde::Deserialize, Default)]
    struct PartialSite {
      site_name: Option<String>,
      og_image: Option<String>,
      twitter_handle: Option<String>,
      default_language: Option<String>,
    }
    let parsed = serde_json::from_str::<PartialSite>(include_str!("../../../assets/site.json"))
      .unwrap_or_default();
    let trim_non_empty =
      |opt: Option<String>| opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let in_language = match parsed.default_language.as_deref().map(str::trim) {
      Some(lang) if lang.eq_ignore_ascii_case("en") => "en-US",
      _ => "zh-CN",
    };
    RwLock::new(SiteSeoMeta {
      site_name: trim_non_empty(parsed.site_name).unwrap_or_else(|| "DioxusPress".to_string()),
      og_image: trim_non_empty(parsed.og_image).unwrap_or_else(|| DEFAULT_OG_IMAGE.to_string()),
      twitter_handle: trim_non_empty(parsed.twitter_handle),
      in_language,
    })
  })
}

fn site_seo_meta() -> SiteSeoMeta {
  site_seo_slot().read().map(|g| g.clone()).unwrap_or(SiteSeoMeta {
    site_name: "DioxusPress".to_string(),
    og_image: DEFAULT_OG_IMAGE.to_string(),
    twitter_handle: None,
    in_language: "zh-CN",
  })
}

/// 同步运行期生效的 `site.json` 品牌 SEO 元信息（支持零编译容器挂载 `/app/content/site.json` 与热重载）。
pub fn update_site_seo_meta(
  site_name: &str,
  og_image: &str,
  twitter_handle: Option<&str>,
  default_en: bool,
) {
  let name = site_name.trim();
  let og = og_image.trim();
  let next = SiteSeoMeta {
    site_name: if name.is_empty() { "DioxusPress".to_string() } else { name.to_string() },
    og_image: if og.is_empty() { DEFAULT_OG_IMAGE.to_string() } else { og.to_string() },
    twitter_handle: twitter_handle.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
    in_language: if default_en { "en-US" } else { "zh-CN" },
  };
  if let Ok(g) = site_seo_slot().read() {
    if g.site_name == next.site_name
      && g.og_image == next.og_image
      && g.twitter_handle == next.twitter_handle
      && g.in_language == next.in_language
    {
      return;
    }
  }
  if let Ok(mut w) = site_seo_slot().write() {
    *w = next;
  }
}

/// 读取当前生效站名（作为顶栏、页脚、Atom feed、schema.org 与所有页面 `<title>` 的后缀）；
/// 未配置或为空时回退到开源引擎名 `"DioxusPress"`。
pub fn site_name() -> String {
  site_seo_meta().site_name
}

/// 读取当前生效默认分享图路径；未配置时回退到 [`DEFAULT_OG_IMAGE`]。
pub fn default_og_image() -> String {
  site_seo_meta().og_image
}

/// 读取可选 `twitter_handle`（用于 `twitter:site`）。
pub fn twitter_site() -> Option<String> {
  site_seo_meta().twitter_handle
}

/// 页面没有自己的图时的分享图默认值（1200×630，`assets/images/og-default.jpg`）。
pub const DEFAULT_OG_IMAGE: &str = "/images/og-default.jpg";

/// 列表 / 落地页的元信息：`<title>`（`{title} - 站名`）、description、
/// og:title / og:description / og:url 与 canonical。文章页用 [`inject_seo`]。
/// `schema` 是可选的 schema.org 对象（G8），输出为 JSON-LD，`@context` 与 `url` 自动补上。
///
/// 自带 SuspenseBoundary（等 `BASE_URL` 时不渲染任何东西），调用方直接放进页面即可。
/// 已经在 SuspenseBoundary 里的组件用 [`PageMetaTags`]：两层 boundary 嵌套时
/// hydration 的节点编号会错位，之后的更新打到错误节点上，整页事件失效。
#[component]
pub fn PageMeta(
  title: String,
  description: String,
  path: String,
  #[props(default)] schema: Option<serde_json::Value>,
  /// 分享图（站内路径或绝对 URL）；不给用站点默认图
  #[props(default)]
  image: Option<String>,
  /// 页面有中英两版（英文版是 `path?lang=en`）时给 `Some(当前是否英文)`：输出 hreflang，
  /// canonical 指向当前语言那一版（docs/I18N_URLS.md）。`None`：只有中文版。
  #[props(default)]
  bilingual: Option<bool>,
  /// Open Graph `og:type`（缺省 `"website"`；文章、论文或播客单集可传 `Some("article")`）。
  #[props(default)]
  og_type: Option<String>,
  /// 可选 Open Graph 音频地址（站内路径 `/...` 自动补全为绝对 URL）。
  #[props(default)]
  og_audio: Option<String>,
  /// 可选 `og:audio:type` MIME 类型（如 `"audio/mpeg"`；仅在 `og_audio` 非空时输出）。
  #[props(default)]
  og_audio_type: Option<String>,
) -> Element {
  rsx! {
      SuspenseBoundary { fallback: |_| VNode::empty(),
          PageMetaTags {
              title,
              description,
              path,
              schema,
              image,
              bilingual,
              og_type,
              og_audio,
              og_audio_type,
          }
      }
  }
}

/// [`PageMeta`] 去掉自带的 SuspenseBoundary：等 `BASE_URL` 时挂起调用方所在的 boundary。
#[component]
pub fn PageMetaTags(
  title: String,
  description: String,
  path: String,
  #[props(default)] schema: Option<serde_json::Value>,
  /// 分享图（站内路径或绝对 URL）；不给用站点默认图
  #[props(default)]
  image: Option<String>,
  /// 见 [`PageMeta`] 的同名参数
  #[props(default)]
  bilingual: Option<bool>,
  /// 见 [`PageMeta`] 的同名参数
  #[props(default)]
  og_type: Option<String>,
  /// 见 [`PageMeta`] 的同名参数
  #[props(default)]
  og_audio: Option<String>,
  /// 见 [`PageMeta`] 的同名参数
  #[props(default)]
  og_audio_type: Option<String>,
) -> Element {
  let base_url_res =
    use_server_future(|| async move { get_seo_base_url().await.unwrap_or_default() })?;
  let base_url = base_url_res().unwrap_or_default();
  let canonical = build_canonical(None, &lang_path(&path, bilingual == Some(true)), &base_url);
  let alternates = bilingual.map(|_| {
    (
      build_canonical(None, &path, &base_url),
      build_canonical(None, &lang_path(&path, true), &base_url),
    )
  });
  let full_title = page_title(&title);
  let json_ld = schema.as_ref().and_then(|v| page_json_ld(v, &canonical, &base_url));
  let default_img = default_og_image();
  let image =
    absolute_url(image.as_deref().filter(|s| !s.is_empty()).unwrap_or(&default_img), &base_url);
  let og_type = og_type.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("website");
  let og_audio_abs = og_audio
    .as_deref()
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .map(|u| absolute_url(u, &base_url));
  let og_audio_mime = og_audio_type.as_deref().map(str::trim).filter(|s| !s.is_empty());
  rsx! {
      crate::browser::PageTitle { title: full_title.clone() }
      if !description.is_empty() {
          document::Meta { name: "description", content: "{description}" }
          document::Meta { property: "og:description", content: "{description}" }
          document::Meta { name: "twitter:description", content: "{description}" }
      }
      document::Meta { property: "og:title", content: "{full_title}" }
      document::Meta { property: "og:type", content: "{og_type}" }
      document::Meta { property: "og:url", content: "{canonical}" }
      document::Meta { property: "og:site_name", content: site_name() }
      document::Meta { property: "og:image", content: "{image}" }
      if let Some(ref audio) = og_audio_abs {
          document::Meta { property: "og:audio", content: "{audio}" }
          if let Some(mime) = og_audio_mime {
              document::Meta { property: "og:audio:type", content: "{mime}" }
          }
      }
      document::Meta { name: "twitter:card", content: "summary_large_image" }
      if let Some(site_handle) = twitter_site() {
          document::Meta { name: "twitter:site", content: "{site_handle}" }
      }
      document::Meta { name: "twitter:title", content: "{full_title}" }
      document::Meta { name: "twitter:image", content: "{image}" }
      document::Link { rel: "canonical", href: "{canonical}" }
      if let Some((zh, en)) = alternates {
          document::Link { rel: "alternate", hreflang: "zh-CN", href: "{zh}" }
          // 不写 x-default：它与 zh-CN 同一个 href，document::Link 按 href+rel 去重，
          // 只会留下一条（见 docs/I18N_URLS.md）
          document::Link { rel: "alternate", hreflang: "en", href: "{en}" }
          document::Meta { property: "og:locale", content: if bilingual == Some(true) { "en_US" } else { "zh_CN" } }
      }
      if let Some(ld) = json_ld {
          document::Script { r#type: "application/ld+json", "{ld}" }
      }
  }
}

/// 英文版的路径：`path?lang=en`（已有查询串时用 `&`）。
pub fn lang_path(path: &str, en: bool) -> String {
  match (en, path.contains('?')) {
    (false, _) => path.to_string(),
    (true, false) => format!("{path}?lang=en"),
    (true, true) => format!("{path}&lang=en"),
  }
}

/// 首页的 schema.org `WebSite`（G8）。
pub fn website_schema() -> serde_json::Value {
  serde_json::json!({
    "@type": "WebSite",
    "name": site_name(),
    "inLanguage": site_seo_meta().in_language
  })
}

/// JSON-LD URL keys whose site-relative `/...` string values are expanded to absolute URLs.
const JSON_LD_URL_KEYS: &[&str] = &["url", "contentUrl", "item", "image", "webFeed", "isBasedOn"];

fn absolutize_json_urls(value: &mut serde_json::Value, base_url: &str) {
  match value {
    serde_json::Value::Object(map) => {
      for (key, val) in map.iter_mut() {
        if JSON_LD_URL_KEYS.contains(&key.as_str()) {
          match val {
            serde_json::Value::String(s) => {
              if s.starts_with('/') && !s.starts_with("//") {
                *s = absolute_url(s, base_url);
              }
            }
            serde_json::Value::Array(items) => {
              for item in items.iter_mut() {
                if let serde_json::Value::String(s) = item {
                  if s.starts_with('/') && !s.starts_with("//") {
                    *s = absolute_url(s, base_url);
                  }
                } else {
                  absolutize_json_urls(item, base_url);
                }
              }
            }
            other => absolutize_json_urls(other, base_url),
          }
        } else {
          absolutize_json_urls(val, base_url);
        }
      }
    }
    serde_json::Value::Array(items) => {
      for item in items.iter_mut() {
        absolutize_json_urls(item, base_url);
      }
    }
    _ => {}
  }
}

/// PageMeta 的 JSON-LD：
/// - 顶层自动补 `@context: "https://schema.org"`；
/// - 单实体 schema 补顶层 `url` 为 `canonical`；含 `@graph` 的多实体容器不污染顶层 `url`；
/// - 递归将已知 URL 字段（`url` / `contentUrl` / `item` / `image` / `webFeed`）中的站内相对路径
///   转为绝对地址，并在序列化后转义 `<` 防止提前闭合 `<script>`。只接受 JSON 对象。
pub fn page_json_ld(schema: &serde_json::Value, canonical: &str, base_url: &str) -> Option<String> {
  let mut value = schema.clone();
  let obj = value.as_object_mut()?;
  obj.insert("@context".into(), "https://schema.org".into());
  if !obj.contains_key("@graph") {
    obj.insert("url".into(), canonical.into());
  }
  absolutize_json_urls(&mut value, base_url);
  ld_json_text(&value)
}

/// Collapse whitespace and truncate a meta description safely at a UTF-8 char boundary,
/// appending `…` when shortened so search snippets stay within `max_chars`.
pub fn truncate_meta_description(raw: &str, max_chars: usize) -> String {
  if max_chars == 0 {
    return String::new();
  }
  let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
  if collapsed.chars().count() <= max_chars {
    return collapsed;
  }
  if max_chars == 1 {
    return "…".to_string();
  }
  let prefix: String = collapsed.chars().take(max_chars - 1).collect();
  let trimmed = prefix.trim_end_matches(|c: char| {
    c.is_whitespace() || matches!(c, ',' | ';' | ':' | '，' | '、' | '；' | '：')
  });
  let head = if trimmed.is_empty() { prefix.trim_end() } else { trimmed };
  format!("{head}…")
}

/// 序列化为可直接放进 `<script>` 的 JSON：`<` 写成 `\u003c`，内容里的
/// `</script>` 不会提前结束脚本，JSON 语义不变。
fn ld_json_text(value: &serde_json::Value) -> Option<String> {
  serde_json::to_string(value).ok().map(|s| s.replace('<', "\\u003c"))
}

/// `{title} - 站名`；空标题只用站名。
pub fn page_title(title: &str) -> String {
  let name = site_name();
  if title.is_empty() {
    name.to_string()
  } else {
    format!("{title} - {name}")
  }
}

/// 构造 canonical URL：如果 `meta.canonical` 已显式提供则原样返回；否则
/// 以 `base_url + path` 拼接。`base_url` 末尾的 `/` 会被去掉，`path`
/// 前的 `/` 会被补上，避免 `https://x.com//foo` 双斜杠。
pub fn build_canonical(explicit: Option<&str>, path: &str, base_url: &str) -> String {
  if let Some(c) = explicit {
    if !c.is_empty() {
      return c.to_string();
    }
  }
  let base = base_url.trim_end_matches('/');
  if path.starts_with('/') {
    format!("{}{}", base, path)
  } else {
    format!("{}/{}", base, path)
  }
}

/// 站内路径（`/posts/...`）拼上站点根，已是绝对地址的原样返回。og:image 与 JSON-LD
/// 的图片必须是绝对地址；`base_url` 为空时无从拼接，保持原样。
fn absolute_url(url: &str, base_url: &str) -> String {
  if url.starts_with('/') && !url.starts_with("//") && !base_url.is_empty() {
    build_canonical(None, url, base_url)
  } else {
    url.to_string()
  }
}

/// 构造 JSON-LD Article schema。`title` 必填；其余字段缺失时跳过。
/// 序列化失败返回 `None`，调用方负责降级（不输出 `<script>` 节点）。
fn build_json_ld(meta: &PostMetadata, canonical: &str, base_url: &str) -> Option<String> {
  let mut value = serde_json::json!({
      "@context": "https://schema.org",
      "@type": "Article",
      "headline": meta.title,
      "url": canonical,
  });

  let obj = value.as_object_mut()?;
  if let Some(desc) = meta.description.as_ref() {
    if !desc.is_empty() {
      obj.insert("description".to_string(), serde_json::Value::String(desc.clone()));
    }
  }
  if let Some(img) = meta.image.as_ref() {
    if !img.is_empty() {
      obj.insert("image".to_string(), serde_json::Value::String(absolute_url(img, base_url)));
    }
  }
  if let Some(date) = meta.date.as_ref() {
    if !date.is_empty() {
      obj.insert("datePublished".to_string(), serde_json::Value::String(date.clone()));
      let modified = meta.updated.as_ref().filter(|u| !u.is_empty()).unwrap_or(date);
      obj.insert("dateModified".to_string(), serde_json::Value::String(modified.clone()));
    }
  }
  if let Some(author) = meta.author.as_ref() {
    if !author.is_empty() {
      obj.insert(
        "author".to_string(),
        serde_json::json!({
            "@type": "Person",
            "name": author,
        }),
      );
    }
  }
  if !meta.tags.is_empty() {
    obj.insert("keywords".to_string(), serde_json::Value::String(meta.tags.join(", ")));
  }

  ld_json_text(&value)
}

#[cfg(test)]
mod tests {
  #[test]
  fn lang_path_appends_query() {
    assert_eq!(super::lang_path("/papers", false), "/papers");
    assert_eq!(super::lang_path("/papers", true), "/papers?lang=en");
    assert_eq!(super::lang_path("/papers?topic=x", true), "/papers?topic=x&lang=en");
  }

  use super::*;

  fn meta_minimal(title: &str) -> PostMetadata {
    PostMetadata { title: title.to_string(), ..Default::default() }
  }

  fn meta_full() -> PostMetadata {
    PostMetadata {
      title: "Hello, Rust".into(),
      description: Some("A welcome post".into()),
      keywords: Some("rust,welcome".into()),
      image: Some("https://cdn.example.com/cover.png".into()),
      author: Some("Hal".into()),
      canonical: None,
      date: Some("2026-01-15".into()),
      tags: vec!["rust".into(), "welcome".into()],
      ..Default::default()
    }
  }

  #[test]
  fn page_title_appends_site_name() {
    let name = site_name();
    assert_eq!(page_title("案例"), format!("案例 - {name}"));
    assert_eq!(page_title(""), name);
  }

  #[test]
  fn build_canonical_appends_path() {
    let url = build_canonical(None, "/blog/foo", "https://example.com");
    assert_eq!(url, "https://example.com/blog/foo");
  }

  #[test]
  fn build_canonical_strips_trailing_slash_in_base() {
    let url = build_canonical(None, "/blog/foo", "https://example.com/");
    assert_eq!(url, "https://example.com/blog/foo");
  }

  #[test]
  fn build_canonical_inserts_leading_slash_when_path_missing_one() {
    let url = build_canonical(None, "blog/foo", "https://example.com");
    assert_eq!(url, "https://example.com/blog/foo");
  }

  #[test]
  fn build_canonical_uses_explicit_override_when_present() {
    let url =
      build_canonical(Some("https://other.com/canonical"), "/blog/foo", "https://example.com");
    assert_eq!(url, "https://other.com/canonical");
  }

  #[test]
  fn build_canonical_ignores_empty_explicit_string() {
    // 空字符串视为未提供
    let url = build_canonical(Some(""), "/blog/foo", "https://example.com");
    assert_eq!(url, "https://example.com/blog/foo");
  }

  /// G8：PageMeta 的 schema 补上 @context 与 url；`<` 转义，正文里的
  /// `</script>` 不会提前结束脚本。
  #[test]
  fn page_json_ld_adds_context_url_and_escapes_lt() {
    let schema = serde_json::json!({
      "@type": "Course",
      "name": "A</script><b>",
      "image": "/docs-files/tokio/arch.og.png"
    });
    let ld = page_json_ld(&schema, "https://example.com/course/a", "https://example.com")
      .expect("json-ld");
    assert!(ld.contains("\"@context\":\"https://schema.org\""));
    assert!(ld.contains("\"url\":\"https://example.com/course/a\""));
    assert!(ld.contains("\"image\":\"https://example.com/docs-files/tokio/arch.og.png\""), "{ld}");
    assert!(!ld.contains('<'), "{ld}");
    let back: serde_json::Value = serde_json::from_str(&ld).expect("still valid json");
    assert_eq!(back["name"], "A</script><b>");
    assert_eq!(page_json_ld(&serde_json::json!("x"), "u", ""), None, "只接受对象");
  }

  #[test]
  fn page_json_ld_supports_graph_and_recursively_absolutizes_urls() {
    let schema = serde_json::json!({
      "@graph": [
        {
          "@type": "PodcastEpisode",
          "name": "SMAT",
          "url": "/podcast/paper-2612-34628",
          "image": {
            "@type": "ImageObject",
            "url": "/papers-files/2612.34628/arch.og.png"
          },
          "associatedMedia": {
            "@type": "AudioObject",
            "contentUrl": "/podcasts/paper-2612-34628/audio.mp3"
          },
          "partOfSeries": {
            "@type": "PodcastSeries",
            "name": "Deep Podcast",
            "url": "/podcast",
            "webFeed": "/podcast/feed.xml"
          },
          "isBasedOn": "/papers/2612.34628",
          "protocolRelative": "//cdn.example.com/keep.png"
        },
        {
          "@type": "BreadcrumbList",
          "itemListElement": [
            { "@type": "ListItem", "position": 1, "name": "Podcast", "item": "/podcast" },
            { "@type": "ListItem", "position": 2, "name": "SMAT", "item": "/podcast/paper-2612-34628" }
          ]
        }
      ]
    });
    let ld =
      page_json_ld(&schema, "https://example.com/podcast/paper-2612-34628", "https://example.com/")
        .expect("graph json-ld");
    let parsed: serde_json::Value = serde_json::from_str(&ld).expect("valid json");
    assert_eq!(parsed["@context"], "https://schema.org");
    assert!(parsed.get("url").is_none(), "@graph root must not get a top-level url");
    let ep = &parsed["@graph"][0];
    assert_eq!(ep["url"], "https://example.com/podcast/paper-2612-34628");
    assert_eq!(ep["image"]["url"], "https://example.com/papers-files/2612.34628/arch.og.png");
    assert_eq!(
      ep["associatedMedia"]["contentUrl"],
      "https://example.com/podcasts/paper-2612-34628/audio.mp3"
    );
    assert_eq!(ep["partOfSeries"]["url"], "https://example.com/podcast");
    assert_eq!(ep["partOfSeries"]["webFeed"], "https://example.com/podcast/feed.xml");
    assert_eq!(ep["isBasedOn"], "https://example.com/papers/2612.34628");
    assert_eq!(ep["protocolRelative"], "//cdn.example.com/keep.png");
    let crumbs = &parsed["@graph"][1]["itemListElement"];
    assert_eq!(crumbs[0]["item"], "https://example.com/podcast");
    assert_eq!(crumbs[1]["item"], "https://example.com/podcast/paper-2612-34628");
  }

  #[test]
  fn page_json_ld_does_not_rewrite_protocol_relative_or_non_url_fields() {
    let schema = serde_json::json!({
      "@type": "Article",
      "image": ["//cdn.example.com/a.png", "/images/b.png"],
      "headline": "/not/a/url"
    });
    let ld =
      page_json_ld(&schema, "https://example.com/a", "https://example.com").expect("json-ld");
    let parsed: serde_json::Value = serde_json::from_str(&ld).expect("valid json");
    assert_eq!(parsed["image"][0], "//cdn.example.com/a.png");
    assert_eq!(parsed["image"][1], "https://example.com/images/b.png");
    assert_eq!(parsed["headline"], "/not/a/url");
  }

  #[test]
  fn truncate_meta_description_collapses_whitespace_and_truncates_utf8_safely() {
    assert_eq!(truncate_meta_description("  hello\n\tworld  ", 40), "hello world");
    assert_eq!(
      truncate_meta_description("基于 arXiv 精读，深度拆解架构与实验。", 10),
      "基于 arXiv…"
    );
    assert_eq!(
      truncate_meta_description("基于 arXiv 精读，深度拆解架构与实验。", 11),
      "基于 arXiv 精…"
    );
    assert_eq!(truncate_meta_description("第一句，第二句", 5), "第一句…");
    assert_eq!(truncate_meta_description("abc", 3), "abc");
    assert_eq!(truncate_meta_description("abcd", 1), "…");
    assert_eq!(truncate_meta_description("abcd", 0), "");
  }

  #[test]
  fn json_ld_minimal_contains_required_fields() {
    let meta = meta_minimal("Hi");
    let ld = build_json_ld(&meta, "https://example.com/p", "https://example.com").expect("json-ld");
    assert!(ld.contains("\"@type\":\"Article\""));
    assert!(ld.contains("\"headline\":\"Hi\""));
    assert!(ld.contains("\"url\":\"https://example.com/p\""));
  }

  #[test]
  fn json_ld_full_includes_all_optional_fields() {
    let meta = meta_full();
    let ld = build_json_ld(&meta, "https://example.com/blog/welcome", "https://example.com")
      .expect("json-ld");
    assert!(ld.contains("\"description\":\"A welcome post\""));
    assert!(ld.contains("\"image\":\"https://cdn.example.com/cover.png\""));
    assert!(ld.contains("\"datePublished\":\"2026-01-15\""));
    assert!(ld.contains("\"dateModified\":\"2026-01-15\""), "没有 updated 时用发布日期");
    assert!(ld.contains("\"name\":\"Hal\""));
    assert!(ld.contains("\"keywords\":\"rust, welcome\""));
  }

  /// 站内图片（`/posts/...`）在 og:image / JSON-LD 里必须是绝对地址，爬虫不认相对路径。
  #[test]
  fn absolute_url_prefixes_site_paths_only() {
    assert_eq!(
      absolute_url("/posts/a/b.png", "https://example.com/"),
      "https://example.com/posts/a/b.png"
    );
    assert_eq!(
      absolute_url("https://cdn.example.com/c.png", "https://example.com"),
      "https://cdn.example.com/c.png"
    );
    assert_eq!(absolute_url("/posts/a/b.png", ""), "/posts/a/b.png", "没配 BASE_URL 时保持原样");
  }

  #[test]
  fn json_ld_uses_absolute_image_and_updated_date() {
    let mut meta = meta_full();
    meta.image = Some("/posts/welcome/cover.png".into());
    meta.updated = Some("2026-02-01".into());
    let ld = build_json_ld(&meta, "https://example.com/blog/welcome", "https://example.com")
      .expect("json-ld");
    assert!(ld.contains("\"image\":\"https://example.com/posts/welcome/cover.png\""), "{ld}");
    assert!(ld.contains("\"dateModified\":\"2026-02-01\""), "{ld}");
  }

  #[test]
  fn json_ld_skips_missing_optional_fields() {
    let mut meta = meta_full();
    meta.description = None;
    meta.image = None;
    meta.date = None;
    meta.author = None;
    meta.tags.clear();
    let ld = build_json_ld(&meta, "https://example.com/p", "https://example.com").expect("json-ld");
    // 只剩 @context / @type / headline / url
    assert!(!ld.contains("\"description\""));
    assert!(!ld.contains("\"image\""));
    assert!(!ld.contains("\"datePublished\""));
    assert!(!ld.contains("\"dateModified\""));
    assert!(!ld.contains("\"author\""));
    assert!(!ld.contains("\"keywords\""));
  }

  #[test]
  fn json_ld_skips_empty_string_optional_fields() {
    // 空字符串不应导致输出空键
    let mut meta = meta_full();
    meta.description = Some(String::new());
    meta.image = Some(String::new());
    meta.author = Some(String::new());
    meta.date = Some(String::new());
    let ld = build_json_ld(&meta, "https://example.com/p", "https://example.com").expect("json-ld");
    assert!(!ld.contains("\"description\":\"\""));
    assert!(!ld.contains("\"image\":\"\""));
    assert!(!ld.contains("\"author\""));
    assert!(!ld.contains("\"datePublished\":\"\""));
  }

  #[test]
  fn inject_seo_returns_element_for_minimal_meta() {
    // 仅校验函数能返回 Ok(Element)，不试图 SSR 渲染
    let meta = meta_minimal("Hello");
    let el = inject_seo(&meta, "/blog/welcome", "https://example.com");
    assert!(el.is_ok(), "minimal inject_seo should return Ok element");
  }

  #[test]
  fn inject_seo_returns_element_for_full_meta() {
    let meta = meta_full();
    let el = inject_seo(&meta, "/blog/welcome", "https://example.com");
    assert!(el.is_ok());
  }
}
