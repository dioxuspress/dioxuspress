use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
#[allow(unused_imports)]
use std::fs;
#[allow(unused_imports)]
use std::path::PathBuf;

/// 单个 podcast 节目的元数据 + 运行时信息
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Episode {
  pub id: i32,
  pub slug: String,
  pub title: String,
  pub description: String,
  pub duration: String,
  pub date: String,
  /// 可播放的音频地址；本地文件不存在时为 `None`（页面不渲染播放器）。
  pub url: Option<String>,
  #[serde(default)]
  pub guest: Option<String>,
  /// Optional top-level series/category label (e.g., "Paper Deep Dive", "Engineering").
  #[serde(default)]
  pub category: Option<String>,
  #[serde(default)]
  pub tags: Vec<String>,
  /// Optional cross-link URL (safe site-relative `/...` path or external `https://...` URL).
  #[serde(default)]
  pub link_url: Option<String>,
  /// Optional CTA label for `link_url`; falls back to i18n `podcast.read_source` when omitted.
  #[serde(default)]
  pub link_label: Option<String>,
  /// Local audio file size in bytes (used for Podcast RSS `<enclosure length>` and AudioObject).
  #[serde(default)]
  pub audio_bytes: Option<u64>,
  /// Audio MIME type inferred from audio URL/file extension (e.g. `"audio/mpeg"`, `"audio/mp4"`).
  #[serde(default)]
  pub audio_mime: Option<String>,
}

/// Infer the standard audio MIME type from an audio URL or file path extension.
pub fn audio_mime_for_url(url: &str) -> &'static str {
  let clean = url.split(['?', '#']).next().unwrap_or(url);
  let ext = clean.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
  match ext.as_deref() {
    Some("mp3" | "mpeg") => "audio/mpeg",
    Some("m4a" | "mp4") => "audio/mp4",
    Some("ogg" | "oga") => "audio/ogg",
    Some("opus") => "audio/opus",
    Some("wav") => "audio/wav",
    Some("flac") => "audio/flac",
    Some("aac") => "audio/aac",
    _ => "audio/mpeg",
  }
}

/// Format `"MM:SS"` or `"HH:MM:SS"` duration strings into Schema.org ISO 8601 duration
/// (e.g. `"03:43"` -> `"PT3M43S"`, `"1:02:05"` -> `"PT1H2M5S"`). Returns `None` on invalid or zero input.
pub fn format_iso8601_duration(raw: &str) -> Option<String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return None;
  }
  let parts: Vec<&str> = trimmed.split(':').collect();
  let (hours, minutes, seconds) = match parts.as_slice() {
    [m, s] => (0u64, m.trim().parse::<u64>().ok()?, s.trim().parse::<u64>().ok()?),
    [h, m, s] => {
      let hours = h.trim().parse::<u64>().ok()?;
      let minutes = m.trim().parse::<u64>().ok()?;
      let seconds = s.trim().parse::<u64>().ok()?;
      if minutes >= 60 {
        return None;
      }
      (hours, minutes, seconds)
    }
    _ => return None,
  };
  if seconds >= 60 || (hours == 0 && minutes == 0 && seconds == 0) {
    return None;
  }
  let mut out = String::from("PT");
  if hours > 0 {
    out.push_str(&format!("{hours}H"));
  }
  if minutes > 0 {
    out.push_str(&format!("{minutes}M"));
  }
  if seconds > 0 {
    out.push_str(&format!("{seconds}S"));
  }
  Some(out)
}

/// YAML frontmatter 文件中的字段
#[allow(dead_code)]
#[derive(Debug, Deserialize, Default)]
struct EpisodeMeta {
  #[serde(default)]
  id: i32,
  #[serde(default)]
  title: String,
  #[serde(default)]
  description: String,
  #[serde(default)]
  duration: String,
  #[serde(default)]
  date: String,
  #[serde(default)]
  audio_url: String,
  #[serde(default)]
  guest: Option<String>,
  #[serde(default)]
  category: Option<String>,
  #[serde(default)]
  tags: Vec<String>,
  #[serde(default)]
  link_url: Option<String>,
  #[serde(default)]
  link_label: Option<String>,
}

/// 自动探测 podcasts 资产根目录（优先 `$CONTENT_DIR/podcasts`，回退 `assets/podcasts`）
#[cfg(feature = "server")]
fn get_podcasts_root() -> PathBuf {
  app_core::utils::content_dir("podcasts")
}

/// 受支持的音频文件扩展名
#[cfg(feature = "server")]
const AUDIO_EXTENSIONS: &[&str] = &["m4a", "mp3", "wav", "ogg", "flac", "aac", "opus", "mpeg"];

/// Square show artwork filenames auto-detected at the podcasts root for Podcast RSS `<itunes:image>`.
#[cfg(feature = "server")]
const COVER_CANDIDATES: &[&str] = &["cover.jpg", "cover.jpeg", "cover.png"];

/// Probe a podcasts directory for a square show cover file (`cover.{jpg,jpeg,png}`).
#[cfg(feature = "server")]
pub fn resolve_podcast_cover_in(dir: &std::path::Path) -> Option<String> {
  COVER_CANDIDATES
    .iter()
    .find(|name| dir.join(name).is_file())
    .map(|name| format!("/podcasts/{name}"))
}

/// Resolve square podcast cover artwork (`/podcasts/cover.{jpg,jpeg,png}`) from the active
/// content directory first, falling back to bundled `assets/podcasts/`.
#[cfg(feature = "server")]
pub fn podcast_cover_url() -> Option<String> {
  let primary = get_podcasts_root();
  if let Some(url) = resolve_podcast_cover_in(&primary) {
    return Some(url);
  }
  let fallback = app_core::utils::get_asset_root().join("podcasts");
  if fallback != primary {
    return resolve_podcast_cover_in(&fallback);
  }
  None
}

/// server-only: 扫描节目目录中的音频文件，按文件名升序返回第一个
#[cfg(feature = "server")]
fn find_audio_file(dir: &std::path::Path) -> Option<String> {
  let mut audio_files: Vec<String> = fs::read_dir(dir)
    .ok()?
    .flatten()
    .filter(|e| e.path().is_file())
    .filter_map(|e| {
      let path = e.path();
      let ext = path.extension()?.to_str()?.to_lowercase();
      if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        Some(e.file_name().to_str()?.to_string())
      } else {
        None
      }
    })
    .collect();
  audio_files.sort();
  audio_files.into_iter().next()
}

/// 给 slug 生成一个稳定的正整数 id（用于无 YAML 场景）
#[cfg(feature = "server")]
fn slug_to_id(slug: &str) -> i32 {
  use std::collections::hash_map::DefaultHasher;
  use std::hash::{Hash, Hasher};
  let mut hasher = DefaultHasher::new();
  slug.hash(&mut hasher);
  let h = hasher.finish();
  // 取低 31 位保证为正数
  ((h & 0x7fff_ffff) as i32).max(1)
}

/// 文件 mtime 转为 YYYY-MM-DD 字符串
#[cfg(feature = "server")]
fn file_date(path: &std::path::Path) -> String {
  use chrono::{DateTime, Utc};
  fs::metadata(path)
    .and_then(|m| m.modified())
    .ok()
    .map(|t| {
      let dt: DateTime<Utc> = t.into();
      dt.format("%Y-%m-%d").to_string()
    })
    .unwrap_or_default()
}

/// 解析 audio_url 取得最终 `(url, audio_bytes, audio_mime)`。优先级：
/// 1. http(s) -> 原样保留（无法校验本地大小）
/// 2. `/audio/…`、`/podcasts/…` -> 资产根下文件存在才保留；其它 `/` 开头原样保留
/// 3. 相对路径 -> 节目目录下文件存在时为 /podcasts/<slug>/<file>
/// 4. 空 -> 扫描目录中的音频文件
///
/// `dir` 是 `<资产根>/podcasts/<slug>`。
#[cfg(feature = "server")]
fn resolve_audio_info(
  slug: &str,
  dir: &std::path::Path,
  audio_url: &str,
) -> (Option<String>, Option<u64>, Option<String>) {
  let resolved: Option<(String, Option<PathBuf>)> = if audio_url.starts_with("http") {
    Some((audio_url.to_string(), None))
  } else if let Some(rel) = audio_url.strip_prefix('/') {
    if !(rel.starts_with("audio/") || rel.starts_with("podcasts/")) {
      Some((audio_url.to_string(), None))
    } else {
      dir.parent().and_then(|p| p.parent()).and_then(|assets_root| {
        let local = assets_root.join(rel);
        local.is_file().then(|| (audio_url.to_string(), Some(local)))
      })
    }
  } else if !audio_url.is_empty() {
    let local = dir.join(audio_url);
    local.is_file().then(|| (format!("/podcasts/{}/{}", slug, audio_url), Some(local)))
  } else {
    find_audio_file(dir).map(|f| {
      let local = dir.join(&f);
      (format!("/podcasts/{}/{}", slug, f), Some(local))
    })
  };

  match resolved {
    Some((url, local_path)) => {
      let bytes = local_path.and_then(|p| fs::metadata(p).ok()).map(|m| m.len());
      let mime = Some(audio_mime_for_url(&url).to_string());
      (Some(url), bytes, mime)
    }
    None => (None, None, None),
  }
}

/// Validate an optional episode cross-link URL: allow only internal paths starting with `/`
/// (rejecting protocol-relative `//`) or external `https://` URLs without whitespace/controls.
#[cfg(feature = "server")]
fn clean_link_url(raw: Option<String>) -> Option<String> {
  let trimmed = raw?.trim().to_string();
  if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
    return None;
  }
  let valid_internal = trimmed.starts_with('/') && !trimmed.starts_with("//");
  let valid_https =
    trimmed.strip_prefix("https://").is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'));
  (valid_internal || valid_https).then_some(trimmed)
}

#[cfg(feature = "server")]
fn clean_opt(raw: Option<String>) -> Option<String> {
  raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[cfg(feature = "server")]
fn clean_tags(raw: Vec<String>) -> Vec<String> {
  let mut out = Vec::with_capacity(raw.len());
  for item in raw {
    let trimmed = item.trim();
    if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
      out.push(trimmed.to_string());
    }
  }
  out
}

/// server-only: 从某个节目目录读取 Episode（优先读 YAML，否则仅从音频文件推断）
#[cfg(feature = "server")]
pub fn read_episode_from_dir(dir: &std::path::Path) -> Option<Episode> {
  let slug = dir.file_name()?.to_str()?.to_string();
  let yaml_path = dir.join("episode.yaml");
  let yml_path = dir.join("episode.yml");
  let yaml_file = if yaml_path.exists() {
    Some(yaml_path)
  } else if yml_path.exists() {
    Some(yml_path)
  } else {
    None
  };

  if let Some(path) = yaml_file {
    // === 完整 YAML 元数据 ===
    let content = fs::read_to_string(&path).ok()?;
    let meta: EpisodeMeta = serde_yaml::from_str(&content).ok()?;

    let (url, audio_bytes, audio_mime) = resolve_audio_info(&slug, dir, &meta.audio_url);

    let id = if meta.id != 0 { meta.id } else { slug_to_id(&slug) };
    let guest = clean_opt(meta.guest);
    let category = clean_opt(meta.category);
    let tags = clean_tags(meta.tags);
    let link_url = clean_link_url(meta.link_url);
    let link_label = link_url.as_ref().and_then(|_| clean_opt(meta.link_label));

    Some(Episode {
      id,
      slug,
      title: meta.title,
      description: meta.description,
      duration: meta.duration,
      date: meta.date,
      url,
      guest,
      category,
      tags,
      link_url,
      link_label,
      audio_bytes,
      audio_mime,
    })
  } else {
    // === 仅有音频文件，无 YAML：推断元数据 ===
    let audio_file = find_audio_file(dir)?;
    let audio_path = dir.join(&audio_file);
    let audio_url = format!("/podcasts/{}/{}", slug, audio_file);
    let audio_bytes = fs::metadata(&audio_path).ok().map(|m| m.len());
    let audio_mime = Some(audio_mime_for_url(&audio_url).to_string());
    let url = Some(audio_url);

    // 标题 = 文件名（去扩展名）
    let title = std::path::Path::new(&audio_file)
      .file_stem()
      .and_then(|s| s.to_str())
      .unwrap_or(&slug)
      .to_string();

    Some(Episode {
      id: slug_to_id(&slug),
      slug,
      title,
      description: String::new(),
      duration: String::new(),
      date: file_date(&audio_path),
      url,
      guest: None,
      category: None,
      tags: vec![],
      link_url: None,
      link_label: None,
      audio_bytes,
      audio_mime,
    })
  }
}

/// server-only: 扫描 podcasts 目录返回按日期降序的 Episode 列表
#[cfg(feature = "server")]
pub fn scan_episodes(root: &std::path::Path) -> Vec<Episode> {
  if !root.exists() {
    return vec![];
  }
  let mut episodes: Vec<Episode> = fs::read_dir(root)
    .into_iter()
    .flatten()
    .flatten()
    .filter(|e| e.path().is_dir())
    .filter_map(|e| {
      let name = e.file_name().to_str()?.to_string();
      if name.starts_with('_') || name.starts_with('.') {
        return None;
      }
      read_episode_from_dir(&e.path())
    })
    .collect();
  // 按日期降序（最新在前），日期相同时 id 大的在前
  episodes.sort_by(|a, b| {
    let by_date = b.date.cmp(&a.date);
    if by_date == std::cmp::Ordering::Equal {
      b.id.cmp(&a.id)
    } else {
      by_date
    }
  });
  episodes
}

#[post("/api/podcasts/list")]
pub async fn list_episodes() -> Result<Vec<Episode>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    Ok(scan_episodes(&get_podcasts_root()))
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(vec![])
  }
}

#[post("/api/podcasts/get")]
pub async fn get_episode_by_id(id: i32) -> Result<Option<Episode>, ServerFnError> {
  #[cfg(feature = "server")]
  {
    Ok(scan_episodes(&get_podcasts_root()).into_iter().find(|e| e.id == id))
  }
  #[cfg(not(feature = "server"))]
  {
    Ok(None)
  }
}

// ========== Tests ==========

#[cfg(all(test, feature = "server"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
  use super::*;
  use std::path::Path;
  use tempfile::TempDir;

  fn write_yaml(dir: &Path, content: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("episode.yaml"), content).unwrap();
  }

  fn write_audio(dir: &Path, filename: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(filename), b"fake audio data").unwrap();
  }

  #[test]
  fn test_read_episode_basic() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("ep1");
    write_yaml(
      &dir,
      "id: 1\ntitle: T\ndescription: D\nduration: \"10:00\"\ndate: 2024-01-01\naudio_url: a.mp3\n",
    );
    write_audio(&dir, "a.mp3");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.id, 1);
    assert_eq!(ep.slug, "ep1");
    assert_eq!(ep.title, "T");
    // 相对 audio_url 解析为 /podcasts/<slug>/<file>
    assert_eq!(ep.url.as_deref(), Some("/podcasts/ep1/a.mp3"));
  }

  #[test]
  fn test_missing_local_audio_has_no_url() {
    // 文件不存在时不给 url（页面不渲染播放器），而不是给一个 404 的地址
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("podcasts/ep");
    write_yaml(&dir, "id: 1\ntitle: T\ndate: 2024-01-01\naudio_url: gone.mp3\n");
    assert_eq!(read_episode_from_dir(&dir).unwrap().url, None);
    write_yaml(&dir, "id: 1\ntitle: T\ndate: 2024-01-01\naudio_url: /audio/gone.m4a\n");
    assert_eq!(read_episode_from_dir(&dir).unwrap().url, None);
  }

  #[test]
  fn test_audio_url_absolute_kept_as_is() {
    // 资产根布局：<root>/podcasts/<slug>/ 与 <root>/audio/
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("podcasts/ep");
    write_yaml(
      &dir,
      "id: 2\ntitle: T\nduration: \"5:00\"\ndate: 2024-02-01\naudio_url: /audio/foo.m4a\n",
    );
    write_audio(&tmp.path().join("audio"), "foo.m4a");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.url.as_deref(), Some("/audio/foo.m4a"));
  }

  #[test]
  fn test_audio_url_http_kept_as_is() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("ep");
    write_yaml(&dir, "id: 3\ntitle: T\nduration: \"5:00\"\ndate: 2024-02-01\naudio_url: https://cdn.example.com/x.mp3\n");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.url.as_deref(), Some("https://cdn.example.com/x.mp3"));
  }

  #[test]
  fn test_audio_url_fallback_when_missing_and_no_files() {
    // 无 audio_url 且目录中没有音频文件：没有可播放的地址
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("noaudio");
    write_yaml(&dir, "id: 4\ntitle: T\nduration: \"5:00\"\ndate: 2024-02-01\n");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.url, None);
  }

  #[test]
  fn test_yaml_with_no_audio_url_auto_detects_file() {
    // YAML 没写 audio_url，但目录中有 .m4a 文件——应被自动拾取
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("auto");
    write_yaml(&dir, "id: 10\ntitle: T\ndate: 2024-04-01\n");
    write_audio(&dir, "my-show.m4a");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.url.as_deref(), Some("/podcasts/auto/my-show.m4a"));
  }

  #[test]
  fn test_audio_only_no_yaml() {
    // 只有 mp3 文件，没有 YAML——仍能生成节目
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("talk-001");
    write_audio(&dir, "深度对谈.mp3");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.slug, "talk-001");
    assert_eq!(ep.title, "深度对谈");
    assert_eq!(ep.url.as_deref(), Some("/podcasts/talk-001/深度对谈.mp3"));
    assert!(ep.id > 0);
    // date 应为文件创建时间（近期）
    assert!(!ep.date.is_empty(), "应该从文件 mtime 推导出日期");
  }

  #[test]
  fn test_audio_extensions_supported() {
    // 所有支持的音频格式都能被识别
    let exts = ["m4a", "mp3", "wav", "ogg", "flac", "aac", "opus"];
    for ext in exts {
      let tmp = TempDir::new().unwrap();
      let dir = tmp.path().join("ep");
      write_audio(&dir, &format!("audio.{}", ext));
      let found = find_audio_file(&dir);
      assert_eq!(found, Some(format!("audio.{}", ext)), "未识别扩展名 {}", ext);
    }
  }

  #[test]
  fn test_audio_picked_alphabetically() {
    // 有多个音频文件时，选择字母顺序第一个
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("ep");
    write_audio(&dir, "zzz.mp3");
    write_audio(&dir, "aaa.mp3");
    write_audio(&dir, "middle.mp3");
    let found = find_audio_file(&dir);
    assert_eq!(found, Some("aaa.mp3".to_string()));
  }

  #[test]
  fn test_non_audio_files_ignored() {
    // 非音频文件不被选中
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("ep");
    write_audio(&dir, "readme.txt"); // 重用辅助函数写入任意文件
    write_audio(&dir, "cover.png");
    let found = find_audio_file(&dir);
    assert_eq!(found, None);
  }

  #[test]
  fn test_slug_to_id_is_stable() {
    // 同一个 slug 应该产生相同的 id
    assert_eq!(slug_to_id("hello"), slug_to_id("hello"));
    assert!(slug_to_id("hello") > 0);
    // 不同 slug 产生不同 id
    assert_ne!(slug_to_id("foo"), slug_to_id("bar"));
  }

  #[test]
  fn test_scan_episodes_sorted_by_date_desc() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_yaml(
      &root.join("a"),
      "id: 1\ntitle: A\nduration: \"10:00\"\ndate: 2024-01-01\naudio_url: a.mp3\n",
    );
    write_yaml(
      &root.join("b"),
      "id: 2\ntitle: B\nduration: \"10:00\"\ndate: 2024-03-15\naudio_url: b.mp3\n",
    );
    write_yaml(
      &root.join("c"),
      "id: 3\ntitle: C\nduration: \"10:00\"\ndate: 2024-02-10\naudio_url: c.mp3\n",
    );

    let eps = scan_episodes(root);
    assert_eq!(eps.len(), 3);
    assert_eq!(eps[0].slug, "b"); // 2024-03-15
    assert_eq!(eps[1].slug, "c"); // 2024-02-10
    assert_eq!(eps[2].slug, "a"); // 2024-01-01
  }

  #[test]
  fn test_scan_skips_underscore_and_hidden() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_yaml(
      &root.join("visible"),
      "id: 1\ntitle: V\nduration: \"5:00\"\ndate: 2024-01-01\naudio_url: a.mp3\n",
    );
    write_yaml(
      &root.join("_draft"),
      "id: 2\ntitle: D\nduration: \"5:00\"\ndate: 2024-01-02\naudio_url: d.mp3\n",
    );
    write_yaml(
      &root.join(".hidden"),
      "id: 3\ntitle: H\nduration: \"5:00\"\ndate: 2024-01-03\naudio_url: h.mp3\n",
    );

    let eps = scan_episodes(root);
    assert_eq!(eps.len(), 1);
    assert_eq!(eps[0].slug, "visible");
  }

  #[test]
  fn test_scan_skips_dirs_without_yaml_or_audio() {
    // 既没 YAML 也没音频文件的目录被跳过
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_yaml(
      &root.join("withyaml"),
      "id: 1\ntitle: T\nduration: \"5:00\"\ndate: 2024-01-01\naudio_url: a.mp3\n",
    );
    std::fs::create_dir_all(root.join("empty")).unwrap();

    let eps = scan_episodes(root);
    assert_eq!(eps.len(), 1);
    assert_eq!(eps[0].slug, "withyaml");
  }

  #[test]
  fn test_scan_includes_audio_only_dirs() {
    // 只有音频文件的目录也会被收录
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_yaml(&root.join("with-yaml"), "id: 1\ntitle: T\ndate: 2024-01-01\naudio_url: a.mp3\n");
    write_audio(&root.join("audio-only"), "talk.m4a");

    let eps = scan_episodes(root);
    assert_eq!(eps.len(), 2);
    assert!(eps.iter().any(|e| e.slug == "audio-only"));
    assert!(eps.iter().any(|e| e.slug == "with-yaml"));
  }

  #[test]
  fn test_episode_optional_fields() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("ep");
    write_yaml(&dir,
            "id: 1\ntitle: T\nduration: \"5:00\"\ndate: 2024-01-01\naudio_url: a.mp3\nguest: \" Alice \"\ncategory: \" Paper Deep Dive \"\ntags: [\" rust \", ai, rust, \"  \"]\nlink_url: /blog/welcome\nlink_label: Read post →\n");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.guest, Some("Alice".to_string()));
    assert_eq!(ep.category, Some("Paper Deep Dive".to_string()));
    assert_eq!(ep.tags, vec!["rust", "ai"]);
    assert_eq!(ep.link_url.as_deref(), Some("/blog/welcome"));
    assert_eq!(ep.link_label.as_deref(), Some("Read post →"));
  }

  #[test]
  fn test_episode_blank_category_normalizes_to_none() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("ep-blank-cat");
    write_yaml(&dir, "id: 1\ntitle: T\ndate: 2024-01-01\ncategory: \"   \"\n");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.category, None);
  }

  #[test]
  fn test_episode_link_url_validation() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("ep-https");
    write_yaml(&dir, "id: 2\ntitle: T\ndate: 2024-01-01\nlink_url: https://example.com/paper\n");
    let ep = read_episode_from_dir(&dir).unwrap();
    assert_eq!(ep.link_url.as_deref(), Some("https://example.com/paper"));
    assert_eq!(ep.link_label, None);

    for unsafe_url in [
      "javascript:alert(1)",
      "//evil.example/phish",
      "http://insecure.example/x",
      "https://",
      "https:///bad",
      "data:text/html,<script>",
      "/path with spaces",
      "relative/path",
    ] {
      let bad_dir = tmp.path().join("ep-bad");
      write_yaml(
        &bad_dir,
        &format!(
          "id: 3\ntitle: T\ndate: 2024-01-01\nlink_url: \"{}\"\nlink_label: \"Ignored\"\n",
          unsafe_url
        ),
      );
      let bad = read_episode_from_dir(&bad_dir).unwrap();
      assert_eq!(bad.link_url, None, "unsafe link must be rejected: {unsafe_url}");
      assert_eq!(bad.link_label, None, "label must be cleared when link is rejected: {unsafe_url}");
    }
  }

  #[test]
  fn test_empty_root_returns_empty_list() {
    let tmp = TempDir::new().unwrap();
    let eps = scan_episodes(tmp.path());
    assert!(eps.is_empty());
  }

  #[test]
  fn test_nonexistent_root_returns_empty() {
    let path = std::path::Path::new("/this/path/should/not/exist/xyz123");
    let eps = scan_episodes(path);
    assert!(eps.is_empty());
  }

  #[test]
  fn test_same_date_breaks_tie_by_id_desc() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_yaml(
      &root.join("a"),
      "id: 1\ntitle: A\nduration: \"5:00\"\ndate: 2024-01-01\naudio_url: a.mp3\n",
    );
    write_yaml(
      &root.join("b"),
      "id: 5\ntitle: B\nduration: \"5:00\"\ndate: 2024-01-01\naudio_url: b.mp3\n",
    );
    write_yaml(
      &root.join("c"),
      "id: 3\ntitle: C\nduration: \"5:00\"\ndate: 2024-01-01\naudio_url: c.mp3\n",
    );

    let eps = scan_episodes(root);
    // 同日期下 id 大的在前
    assert_eq!(eps.iter().map(|e| e.id).collect::<Vec<_>>(), vec![5, 3, 1]);
  }

  #[test]
  fn test_audio_mime_for_url_maps_known_extensions() {
    assert_eq!(audio_mime_for_url("/podcasts/ep1/show.mp3"), "audio/mpeg");
    assert_eq!(audio_mime_for_url("/podcasts/ep1/show.M4A?v=2#t=10"), "audio/mp4");
    assert_eq!(audio_mime_for_url("/podcasts/ep1/show.ogg"), "audio/ogg");
    assert_eq!(audio_mime_for_url("/podcasts/ep1/show.opus"), "audio/opus");
    assert_eq!(audio_mime_for_url("/podcasts/ep1/show.wav"), "audio/wav");
    assert_eq!(audio_mime_for_url("/podcasts/ep1/show.flac"), "audio/flac");
    assert_eq!(audio_mime_for_url("/podcasts/ep1/show.aac"), "audio/aac");
    assert_eq!(audio_mime_for_url("/podcasts/ep1/unknown.bin"), "audio/mpeg");
  }

  #[test]
  fn test_format_iso8601_duration_parses_mm_ss_and_hh_mm_ss() {
    assert_eq!(format_iso8601_duration("03:43").as_deref(), Some("PT3M43S"));
    assert_eq!(format_iso8601_duration("05:00").as_deref(), Some("PT5M"));
    assert_eq!(format_iso8601_duration("00:45").as_deref(), Some("PT45S"));
    assert_eq!(format_iso8601_duration("1:02:05").as_deref(), Some("PT1H2M5S"));
    assert_eq!(format_iso8601_duration("1:00:00").as_deref(), Some("PT1H"));
    assert_eq!(format_iso8601_duration("00:00"), None);
    assert_eq!(format_iso8601_duration(""), None);
    assert_eq!(format_iso8601_duration("05:60"), None);
    assert_eq!(format_iso8601_duration("1:60:00"), None);
    assert_eq!(format_iso8601_duration("invalid"), None);
  }

  #[test]
  fn test_audio_bytes_and_mime_populated_for_local_and_remote_audio() {
    let tmp = TempDir::new().unwrap();
    let local_dir = tmp.path().join("ep-local");
    write_yaml(&local_dir, "id: 1\ntitle: Local\ndate: 2026-12-25\naudio_url: ep.m4a\n");
    write_audio(&local_dir, "ep.m4a");
    let local_ep = read_episode_from_dir(&local_dir).unwrap();
    assert_eq!(local_ep.audio_bytes, Some(b"fake audio data".len() as u64));
    assert_eq!(local_ep.audio_mime.as_deref(), Some("audio/mp4"));

    let remote_dir = tmp.path().join("ep-remote");
    write_yaml(
      &remote_dir,
      "id: 2\ntitle: Remote\ndate: 2026-12-25\naudio_url: https://cdn.example.com/a.mp3\n",
    );
    let remote_ep = read_episode_from_dir(&remote_dir).unwrap();
    assert_eq!(remote_ep.audio_bytes, None);
    assert_eq!(remote_ep.audio_mime.as_deref(), Some("audio/mpeg"));

    let missing_dir = tmp.path().join("ep-missing");
    write_yaml(&missing_dir, "id: 3\ntitle: Missing\ndate: 2026-12-25\naudio_url: gone.mp3\n");
    let missing_ep = read_episode_from_dir(&missing_dir).unwrap();
    assert_eq!(missing_ep.audio_bytes, None);
    assert_eq!(missing_ep.audio_mime, None);
  }

  #[test]
  fn test_resolve_podcast_cover_priority_and_scan_ignores_cover() {
    let tmp = TempDir::new().unwrap();
    assert_eq!(resolve_podcast_cover_in(tmp.path()), None);

    std::fs::write(tmp.path().join("cover.png"), b"png").unwrap();
    assert_eq!(resolve_podcast_cover_in(tmp.path()).as_deref(), Some("/podcasts/cover.png"));

    std::fs::write(tmp.path().join("cover.jpeg"), b"jpeg").unwrap();
    assert_eq!(resolve_podcast_cover_in(tmp.path()).as_deref(), Some("/podcasts/cover.jpeg"));

    std::fs::write(tmp.path().join("cover.jpg"), b"jpg").unwrap();
    assert_eq!(resolve_podcast_cover_in(tmp.path()).as_deref(), Some("/podcasts/cover.jpg"));

    assert!(scan_episodes(tmp.path()).is_empty());
  }
}
