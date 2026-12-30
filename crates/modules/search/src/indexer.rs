//! 索引源:从 `assets/posts/`、`assets/docs/` 与 PostgreSQL 中
//! 收集所有可被搜索的文档。
//!
//! 输出格式 [`IndexedDocument`] 与引擎层的 schema 一一对应。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::text::{markdown_to_plain, truncate_chars};

/// 索引文档(无 tantivy 类型,便于纯逻辑测试)。
#[derive(Debug, Clone)]
pub struct IndexedDocument {
  pub kind: String,
  pub ref_id: String,
  pub title: String,
  pub body: String,
  pub url: String,
  pub created_at: String,
}

/// 带 mtime 的文件来源文档。Phase 7.3.3 用于 mtime 差分增量索引。
#[derive(Debug, Clone)]
pub struct VersionedDoc {
  pub doc: IndexedDocument,
  pub mtime_secs: u64,
}

/// 持久化的索引清单。与 tantivy 索引文件并存于 `SEARCH_INDEX_DIR/manifest.json`。
///
/// - `files`：文件来源 (`blog`/`doc`/`embedded` 等) 的 `doc_uid → mtime_secs`，
///   用于 mtime 差分（mtime 不变 → 跳过；不同 → upsert；磁盘缺失 → delete）。
/// - `dyn_hashes`：动态来源（cases / courses / topics / 宿主注册的异步 DB 来源等）
///   的 `doc_uid → 128-bit content hash (32-char hex)`，仅在新增或内容实际变更时
///   才 upsert，避免定时增量刷新对未变动态文档反复建 writer 写段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexManifest {
  #[serde(default = "default_manifest_version")]
  pub version: u32,
  #[serde(default)]
  pub files: BTreeMap<String, u64>,
  #[serde(default)]
  pub dyn_hashes: BTreeMap<String, String>,
}

fn default_manifest_version() -> u32 {
  1
}

impl Default for IndexManifest {
  fn default() -> Self {
    Self { version: Self::CURRENT_VERSION, files: BTreeMap::new(), dyn_hashes: BTreeMap::new() }
  }
}

impl IndexManifest {
  pub const FILE_NAME: &'static str = "manifest.json";
  /// 索引字段生成规则或清单格式变更时递增版本号，触发存量索引在下次刷新时平滑重建基线。
  /// v4：将 `dyn_uids` 升级为 `dyn_hashes`，跳过未变更动态文档的无效重复 upsert。
  pub const CURRENT_VERSION: u32 = 4;

  /// 加载磁盘上的清单，同时返回磁盘是否已存在有效的当前版本清单。
  /// 不存在、解析失败或版本过期时返回 `(Self::default(), false)`（触发一次平滑同步）。
  pub fn load_with_status(dir: &Path) -> (Self, bool) {
    let path = dir.join(Self::FILE_NAME);
    let Ok(raw) = std::fs::read_to_string(&path) else {
      return (Self::default(), false);
    };
    let parsed: Self = match serde_json::from_str(&raw) {
      Ok(p) => p,
      Err(e) => {
        tracing::warn!(path = %path.display(), error = %e, "search: manifest parse failed, treating as empty");
        return (Self::default(), false);
      }
    };
    if parsed.version != Self::CURRENT_VERSION {
      tracing::info!(
        old_version = parsed.version,
        new_version = Self::CURRENT_VERSION,
        "search: manifest schema bumped, scheduling baseline refresh"
      );
      return (Self::default(), false);
    }
    (parsed, true)
  }

  /// 加载磁盘上的清单；不存在、解析失败或版本过期时返回默认空清单（触发全量刷新）。
  pub fn load(dir: &Path) -> Self {
    Self::load_with_status(dir).0
  }

  /// 原子写入：先写 `.tmp`，再 `rename` 替换正式文件。
  pub fn save(&self, dir: &Path) -> Result<(), String> {
    let final_path = dir.join(Self::FILE_NAME);
    let tmp_path = dir.join(format!("{}.tmp", Self::FILE_NAME));
    let raw = serde_json::to_string_pretty(self)
      .map_err(|e| format!("search: manifest serialize failed: {}", e))?;
    std::fs::write(&tmp_path, raw)
      .map_err(|e| format!("search: manifest write {} failed: {}", tmp_path.display(), e))?;
    std::fs::rename(&tmp_path, &final_path)
      .map_err(|e| format!("search: manifest rename failed: {}", e))
  }
}

/// 计算单篇索引文档的确定性内容指纹（长度前缀 SHA-256 截断 128-bit 小写 hex）。
///
/// 覆盖写入 Tantivy 的全部字段，避免字段边界拼接碰撞；供动态来源跳过未变文档。
pub fn document_content_hash(doc: &IndexedDocument) -> String {
  let mut hasher = Sha256::new();
  for field in [
    doc.kind.as_str(),
    doc.ref_id.as_str(),
    doc.title.as_str(),
    doc.body.as_str(),
    doc.url.as_str(),
    doc.created_at.as_str(),
  ] {
    hasher.update((field.len() as u64).to_le_bytes());
    hasher.update(field.as_bytes());
  }
  let digest = hasher.finalize();
  let mut hex = String::with_capacity(32);
  for byte in &digest[..16] {
    let _ = write!(&mut hex, "{byte:02x}");
  }
  hex
}

/// 增量 reindex 的差分结果：要 upsert 的文档 + 要 delete 的 uid + 下一版 manifest。
#[derive(Debug, Default, Clone)]
pub struct ReindexDiff {
  pub upserts: Vec<IndexedDocument>,
  pub deletes: Vec<String>,
  pub next: IndexManifest,
}

/// 计算增量差分（纯函数，便于单测）。
///
/// `current_files` 来自磁盘扫描（带 mtime），`current_dyn` 来自动态来源
/// （DB / 多文件聚合，无单文件 mtime，按 [`document_content_hash`] 差分跳过未变文档）。
pub fn diff_for_reindex(
  prev: &IndexManifest,
  current_files: Vec<VersionedDoc>,
  current_dyn: Vec<IndexedDocument>,
) -> ReindexDiff {
  let mut upserts = Vec::new();
  let mut deletes = Vec::new();
  let mut next_files = BTreeMap::new();

  // 文件来源：按 mtime 差分。
  let mut current_uids = BTreeSet::new();
  for VersionedDoc { doc, mtime_secs } in current_files {
    let uid = format!("{}:{}", doc.kind, doc.ref_id);
    let changed = match prev.files.get(&uid) {
      Some(prev_mtime) => *prev_mtime != mtime_secs,
      None => true,
    };
    if changed {
      upserts.push(doc);
    }
    next_files.insert(uid.clone(), mtime_secs);
    current_uids.insert(uid);
  }
  // prev.files 中本次未见的 uid → 已被删除
  for prev_uid in prev.files.keys() {
    if !current_uids.contains(prev_uid) {
      deletes.push(prev_uid.clone());
    }
  }

  // 动态来源：先按 uid 去重（同 uid 最后一条胜出，与 Tantivy 写入语义一致），
  // 再按内容指纹差分：仅新增或内容变化时 upsert，消失的 uid 记入 deletes。
  let mut dedup_dyn: BTreeMap<String, (String, IndexedDocument)> = BTreeMap::new();
  for d in current_dyn {
    let uid = format!("{}:{}", d.kind, d.ref_id);
    let hash = document_content_hash(&d);
    dedup_dyn.insert(uid, (hash, d));
  }
  let mut next_dyn = BTreeMap::new();
  for (uid, (hash, d)) in dedup_dyn {
    let changed = prev.dyn_hashes.get(&uid).map(String::as_str) != Some(hash.as_str());
    if changed {
      upserts.push(d);
    }
    next_dyn.insert(uid, hash);
  }
  for prev_uid in prev.dyn_hashes.keys() {
    if !next_dyn.contains_key(prev_uid) {
      deletes.push(prev_uid.clone());
    }
  }

  ReindexDiff {
    upserts,
    deletes,
    next: IndexManifest {
      version: IndexManifest::CURRENT_VERSION,
      files: next_files,
      dyn_hashes: next_dyn,
    },
  }
}

/// 文件 mtime（自 UNIX epoch 的秒数）。读不到时返回 0。
fn file_mtime_secs(path: &Path) -> u64 {
  std::fs::metadata(path)
    .and_then(|m| m.modified())
    .ok()
    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
    .map(|d| d.as_secs())
    .unwrap_or(0)
}

/// 解析 frontmatter 中常见的标量字段(title / description / date),
/// 不引入 serde_yaml 依赖以保持兼容,简单按行扫描。
fn parse_frontmatter_kv(content: &str) -> std::collections::HashMap<String, String> {
  let mut map = std::collections::HashMap::new();
  let Some((fm, _)) = widgets::split_frontmatter(content) else {
    return map;
  };
  for line in fm.lines() {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
      continue;
    }
    if let Some((k, v)) = line.split_once(':') {
      let key = k.trim().to_string();
      let value = v.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
      map.insert(key, value);
    }
  }
  map
}

fn read_md_file(path: &Path) -> Option<(String, String, String)> {
  let raw = std::fs::read_to_string(path).ok()?;
  let fm = parse_frontmatter_kv(&raw);
  let title = fm.get("title").cloned().filter(|t| !t.is_empty()).unwrap_or_else(|| {
    // 退化:首个 # 标题
    for line in raw.lines() {
      if let Some(rest) = line.trim_start().strip_prefix("# ") {
        return rest.trim().to_string();
      }
    }
    // 再退化:文件名
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string()
  });
  let date = fm.get("date").cloned().unwrap_or_default();
  let mut body = markdown_to_plain(&raw);
  // 描述、keywords、tags 只在 frontmatter 里时正文搜不到（如「PagedAttention」），
  // 附在正文后面一起进索引。
  let meta = widgets::parse_mdx(&raw).0;
  for extra in meta.description.into_iter().chain(meta.keywords).chain(meta.tags) {
    body.push('\n');
    body.push_str(&extra);
  }
  Some((title, body, date))
}

fn collect_blogs_versioned() -> Vec<VersionedDoc> {
  let mut out = Vec::new();
  let posts_dir = app_core::utils::content_dir("posts");
  let entries = match std::fs::read_dir(&posts_dir) {
    Ok(e) => e,
    Err(_) => return out,
  };
  for entry in entries.flatten() {
    let path = entry.path();
    if !path.is_dir() {
      continue;
    }
    let slug = match path.file_name().and_then(|s| s.to_str()) {
      Some(s) => s.to_string(),
      None => continue,
    };
    let mdx = path.join("index.mdx");
    let md = path.join("index.md");
    let chosen = if mdx.exists() {
      mdx
    } else if md.exists() {
      md
    } else {
      continue;
    };
    // 与博客列表一致：非法 slug（Z4）与草稿（Z3）不进索引。
    if !app_core::utils::is_safe_slug(&slug) {
      continue;
    }
    // 草稿不进索引（Z3），与博客列表同一套 frontmatter 解析。
    let is_draft =
      std::fs::read_to_string(&chosen).map(|raw| widgets::parse_mdx(&raw).0.draft).unwrap_or(false);
    if is_draft {
      continue;
    }
    if let Some((title, body, date)) = read_md_file(&chosen) {
      let mtime = file_mtime_secs(&chosen);
      out.push(VersionedDoc {
        doc: IndexedDocument {
          kind: "blog".to_string(),
          ref_id: slug.clone(),
          title,
          body,
          url: format!("/blog/{}", slug),
          created_at: date,
        },
        mtime_secs: mtime,
      });
    }
  }
  out
}

/// 宿主通过 [`crate::register_extra_search_kinds`] 注册且启用 `scan_topics_dir` 的自定义内容板块。
/// 优先扫描 `$CONTENT_DIR/topics/<board>/`，回退 `assets/topics/<board>/`。
fn collect_boards_versioned() -> Vec<VersionedDoc> {
  let mut out = Vec::new();
  for spec in crate::extra_search_kinds().into_iter().filter(|s| s.scan_topics_dir) {
    let board = spec.kind.as_str();
    let dir = app_core::utils::content_dir("topics").join(board);
    let dir =
      if dir.exists() { dir } else { app_core::utils::get_asset_root().join("topics").join(board) };
    let entries = match std::fs::read_dir(&dir) {
      Ok(e) => e,
      Err(_) => continue,
    };
    for entry in entries.flatten() {
      let path = entry.path();
      if !path.is_dir() {
        continue;
      }
      let slug = match path.file_name().and_then(|s| s.to_str()) {
        Some(s) => s.to_string(),
        None => continue,
      };
      let mdx = path.join("index.mdx");
      let md = path.join("index.md");
      let chosen = if mdx.exists() {
        mdx
      } else if md.exists() {
        md
      } else {
        continue;
      };
      if let Some((title, body, date)) = read_md_file(&chosen) {
        let mtime = file_mtime_secs(&chosen);
        out.push(VersionedDoc {
          doc: IndexedDocument {
            kind: board.to_string(),
            ref_id: slug.clone(),
            title,
            body,
            url: format!("/{}/{}", board, slug),
            created_at: date,
          },
          mtime_secs: mtime,
        });
      }
    }
  }
  out
}

fn collect_docs_versioned() -> Vec<VersionedDoc> {
  let mut out = Vec::new();
  let root = app_core::utils::content_dir("docs");
  if !root.exists() {
    return out;
  }
  walk_docs(&root, &root, &mut out);
  out
}

fn doc_volume_label(vol_dir: &Path, fallback_slug: &str) -> String {
  doc_volume_label_from_names(vol_dir, &["index.mdx", "index.md"], fallback_slug)
}

fn doc_volume_label_en(vol_dir: &Path, fallback_slug: &str) -> String {
  doc_volume_label_from_names(
    vol_dir,
    &["index.en.mdx", "index.en.md", "index.mdx", "index.md"],
    fallback_slug,
  )
}

fn doc_volume_label_from_names(vol_dir: &Path, names: &[&str], fallback_slug: &str) -> String {
  for name in names {
    let file = vol_dir.join(name);
    if let Ok(raw) = std::fs::read_to_string(&file) {
      let fm = parse_frontmatter_kv(&raw);
      if let Some(sl) = fm.get("sidebar_label").filter(|s| !s.is_empty()) {
        return sl.clone();
      }
      if let Some(t) = fm.get("title").filter(|s| !s.is_empty()) {
        return t.clone();
      }
      for line in raw.lines() {
        if let Some(rest) = line.trim_start().strip_prefix("# ") {
          let h = rest.trim();
          if !h.is_empty() {
            return h.to_string();
          }
        }
      }
    }
  }
  fallback_slug.to_string()
}

fn qualify_search_doc_title(title: String, rel_path: &str, vol_label: Option<&str>) -> String {
  let Some((vol_slug, _)) = rel_path.split_once('/') else {
    return title;
  };
  let label = vol_label.filter(|s| !s.is_empty()).unwrap_or(vol_slug);
  if title.is_empty() || label.is_empty() {
    return title;
  }
  let low = title.to_lowercase();
  if low.contains(&label.to_lowercase()) || low.contains(&vol_slug.to_lowercase()) {
    return title;
  }
  format!("{title} · {label}")
}

fn walk_docs(base: &Path, dir: &Path, out: &mut Vec<VersionedDoc>) {
  walk_docs_inner(base, dir, None, None, out);
}

fn walk_docs_inner(
  base: &Path,
  dir: &Path,
  vol_label: Option<&str>,
  vol_label_en: Option<&str>,
  out: &mut Vec<VersionedDoc>,
) {
  let entries = match std::fs::read_dir(dir) {
    Ok(e) => e,
    Err(_) => return,
  };
  for entry in entries.flatten() {
    let path = entry.path();
    if !path.is_dir() {
      continue;
    }
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
    if name.starts_with('_') || name.starts_with('.') {
      continue;
    }
    let next_vol_label = match vol_label {
      Some(v) => Some(v.to_string()),
      None if dir == base => Some(doc_volume_label(&path, name)),
      None => None,
    };
    let next_vol_label_en = match vol_label_en {
      Some(v) => Some(v.to_string()),
      None if dir == base => Some(doc_volume_label_en(&path, name)),
      None => None,
    };
    let rel = path.strip_prefix(base).unwrap_or(&path);
    let rel_str = rel.to_string_lossy().replace('\\', "/");

    // 当前目录的 index.{md,mdx}
    let mdx = path.join("index.mdx");
    let md = path.join("index.md");
    let chosen = if mdx.exists() {
      Some(mdx)
    } else if md.exists() {
      Some(md)
    } else {
      None
    };
    if let Some(file) = chosen {
      if let Some((title, body, date)) = read_md_file(&file) {
        let title = qualify_search_doc_title(title, &rel_str, next_vol_label.as_deref());
        let mtime = file_mtime_secs(&file);
        out.push(VersionedDoc {
          doc: IndexedDocument {
            kind: "doc".to_string(),
            ref_id: rel_str.clone(),
            title,
            body,
            url: format!("/docs/{}", rel_str),
            created_at: date,
          },
          mtime_secs: mtime,
        });
      }
    }

    // 若存在英文伴生文档 index.en.{mdx,md}，一并入库，检索命中后直跳 ?lang=en
    let en_mdx = path.join("index.en.mdx");
    let en_md = path.join("index.en.md");
    let chosen_en = if en_mdx.exists() {
      Some(en_mdx)
    } else if en_md.exists() {
      Some(en_md)
    } else {
      None
    };
    if let Some(file) = chosen_en {
      if let Some((title, body, date)) = read_md_file(&file) {
        let title = qualify_search_doc_title(title, &rel_str, next_vol_label_en.as_deref());
        let mtime = file_mtime_secs(&file);
        out.push(VersionedDoc {
          doc: IndexedDocument {
            kind: "doc".to_string(),
            ref_id: format!("{rel_str}#en"),
            title,
            body,
            url: format!("/docs/{rel_str}?lang=en"),
            created_at: date,
          },
          mtime_secs: mtime,
        });
      }
    }

    // 递归
    walk_docs_inner(base, &path, next_vol_label.as_deref(), next_vol_label_en.as_deref(), out);
  }
}

#[cfg(feature = "server")]
async fn collect_topics() -> Result<Vec<IndexedDocument>, String> {
  use app_core::entities::topic;
  use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

  let db = match app_core::db::get_or_init_pool().await {
    Ok(db) => db,
    Err(e) => {
      // 数据库不可用时不应阻塞索引构建
      tracing::warn!(error = %e, "search: DB unavailable, skipping topics");
      return Ok(vec![]);
    }
  };
  // 等人工审核的话题不进索引
  let rows: Vec<topic::Model> = topic::Entity::find()
    .filter(topic::Column::PendingReview.eq(false))
    .all(&db)
    .await
    .map_err(|e| e.to_string())?;
  let mut out = Vec::with_capacity(rows.len());
  for t in rows {
    let body = format!("{} {}", truncate_chars(&t.content, 4000), t.tag);
    out.push(IndexedDocument {
      kind: "topic".to_string(),
      ref_id: t.id.to_string(),
      title: t.title,
      body,
      url: format!("/topics/{}", t.id),
      created_at: t.created_at.format("%Y-%m-%d").to_string(),
    });
  }
  Ok(out)
}

/// 收集由 `app` 启动期注册的外部内容来源（如 cases）的索引文档。
///
/// Phase 重构 A3：原先直接 `module_cases::server::scan_cases()`，使 search 编译期
/// 依赖 cases。改走 [`app_core::engines::doc_source`] 注册表后，search 只依赖 core
/// 抽象；具体内容模块的数据由组合根 `app` 注入（见 `app/src/main.rs`）。
#[cfg(feature = "server")]
async fn collect_registered_external() -> Vec<IndexedDocument> {
  app_core::engines::doc_source::collect_registered_docs()
    .await
    .into_iter()
    .map(|d| IndexedDocument {
      kind: d.kind,
      ref_id: d.ref_id,
      title: d.title,
      body: d.body,
      url: d.url,
      created_at: d.created_at,
    })
    .collect()
}

/// 收集所有文件来源的索引文档（带 mtime，供 Phase 7.3.3 增量索引使用）。
///
/// 来源：blog / boards (`embedded`/`ai`/...) / doc。不包含 cases / topics
/// 等动态来源（见 [`collect_dyn_documents`]）。**不**应用模块开关过滤；
/// 由调用方在 diff/写入前用 [`filter_versioned_by_enabled`] 处理。
pub fn collect_file_documents() -> Vec<VersionedDoc> {
  let mut out = Vec::new();
  out.extend(collect_blogs_versioned());
  out.extend(collect_boards_versioned());
  out.extend(collect_docs_versioned());
  out
}

/// 收集所有动态来源（multi-file 聚合 / DB）文档：cases + topics。
///
/// 这些来源没有可靠的单文件 mtime（cases 是目录聚合，topics 来自 DB），
/// 因此增量索引时一律走「全量 upsert + 上次 uid 集合差分检测删除」路径。
#[cfg(feature = "server")]
pub async fn collect_dyn_documents() -> Vec<IndexedDocument> {
  let mut out = Vec::new();
  // 论坛没编译进来 / 已关闭时不去连库（basic 层没有数据库，docs/FEATURE_TIERS.md）。
  if app_core::engines::module::default_module_engine().is_enabled("forum") {
    match collect_topics().await {
      Ok(mut t) => out.append(&mut t),
      Err(e) => tracing::warn!(error = %e, "search: failed to collect topics"),
    }
  }
  out.extend(collect_registered_external().await);
  out
}

/// 按模块开关过滤 [`VersionedDoc`]（与 [`filter_documents_by_enabled`] 同语义）。
pub fn filter_versioned_by_enabled(
  docs: Vec<VersionedDoc>,
  enabled_module_ids: &[String],
) -> Vec<VersionedDoc> {
  let is_on = |id: String| enabled_module_ids.iter().any(|s| s == &id);
  docs.into_iter().filter(|v| crate::module_of_kind(&v.doc.kind).is_none_or(is_on)).collect()
}

/// Phase 3.4：按 module id 过滤已汇总的索引文档，便于上层显式调用。
///
/// `enabled_module_ids` 来自 [`app_core::engines::module::ModuleEngine::enabled_ids`]。
/// kind → module id：blog→blog / doc→docs / topic→forum / case→cases。该函数纯逻辑，便于单测覆盖。
pub fn filter_documents_by_enabled(
  docs: Vec<IndexedDocument>,
  enabled_module_ids: &[String],
) -> Vec<IndexedDocument> {
  let is_on = |id: String| enabled_module_ids.iter().any(|s| s == &id);
  docs.into_iter().filter(|d| crate::module_of_kind(&d.kind).is_none_or(is_on)).collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::fs;

  fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
      let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, content);
  }

  #[test]
  fn parse_frontmatter_kv_basic() {
    let raw = "---\ntitle: Hello\ndate: 2025-01-01\ndescription: \"a desc\"\n---\nbody";
    let fm = parse_frontmatter_kv(raw);
    assert_eq!(fm.get("title").map(|s| s.as_str()), Some("Hello"));
    assert_eq!(fm.get("date").map(|s| s.as_str()), Some("2025-01-01"));
    assert_eq!(fm.get("description").map(|s| s.as_str()), Some("a desc"));
  }

  #[test]
  fn parse_frontmatter_kv_no_fm() {
    let raw = "no fm here";
    assert!(parse_frontmatter_kv(raw).is_empty());
  }

  #[test]
  fn read_md_uses_h1_when_no_fm_title() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("a.md");
    write_file(&path, "# H1 Title\n\nbody content\n");
    let (title, body, date) = read_md_file(&path).expect("read");
    assert_eq!(title, "H1 Title");
    assert!(body.contains("body content"));
    assert!(date.is_empty());
  }

  #[test]
  fn read_md_uses_fm_title() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("a.md");
    write_file(&path, "---\ntitle: From FM\n---\n\n# Other\n");
    let (title, _, _) = read_md_file(&path).expect("read");
    assert_eq!(title, "From FM");
  }

  #[test]
  fn read_md_indexes_frontmatter_keywords_tags_description() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("a.md");
    write_file(
      &path,
      "---\ntitle: T\ndescription: 块池与块表\nkeywords: [PagedAttention, slot_mapping]\ntags: [vllm]\n---\n\n正文\n",
    );
    let (_, body, _) = read_md_file(&path).expect("read");
    assert!(body.contains("正文"));
    assert!(body.contains("PagedAttention"), "body: {body}");
    assert!(body.contains("slot_mapping"));
    assert!(body.contains("vllm"));
    assert!(body.contains("块池与块表"));
  }

  #[test]
  fn walk_docs_skips_underscore_and_hidden() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = tmp.path();
    write_file(&base.join("real/index.md"), "# real\nx");
    write_file(&base.join("_skip/index.md"), "# skip\nx");
    write_file(&base.join(".hidden/index.md"), "# h\nx");
    let mut out = Vec::new();
    walk_docs(base, base, &mut out);
    let ids: Vec<&str> = out.iter().map(|v| v.doc.ref_id.as_str()).collect();
    assert!(ids.contains(&"real"));
    assert!(!ids.iter().any(|s| s.contains("_skip")));
    assert!(!ids.iter().any(|s| s.contains(".hidden")));
  }

  #[test]
  fn walk_docs_nested() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = tmp.path();
    write_file(&base.join("axum/basic/index.md"), "# basic\nbody");
    write_file(&base.join("axum/index.md"), "# axum\nbody");
    let mut out = Vec::new();
    walk_docs(base, base, &mut out);
    let ids: Vec<&str> = out.iter().map(|v| v.doc.ref_id.as_str()).collect();
    assert!(ids.contains(&"axum"));
    assert!(ids.contains(&"axum/basic"));
    // url 与子章节标题后缀拼接正确
    let basic = out.iter().find(|v| v.doc.ref_id == "axum/basic").expect("found");
    assert_eq!(basic.doc.url, "/docs/axum/basic");
    assert_eq!(basic.doc.title, "basic · axum");
    let root = out.iter().find(|v| v.doc.ref_id == "axum").expect("root found");
    assert_eq!(root.doc.title, "axum");
    // mtime 已读取（tempdir 刚写入，应 > 0）
    assert!(basic.mtime_secs > 0);
  }

  #[test]
  fn case_documents_use_case_url_shape() {
    let doc = IndexedDocument {
      kind: "case".to_string(),
      ref_id: "demo".to_string(),
      title: "Demo".to_string(),
      body: "body".to_string(),
      url: "/case/demo".to_string(),
      created_at: "2026-01-01".to_string(),
    };
    assert_eq!(doc.kind, "case");
    assert_eq!(doc.url, "/case/demo");
  }

  fn doc(kind: &str, id: &str) -> IndexedDocument {
    IndexedDocument {
      kind: kind.to_string(),
      ref_id: id.to_string(),
      title: id.to_string(),
      body: String::new(),
      url: format!("/{}/{}", kind, id),
      created_at: String::new(),
    }
  }

  #[test]
  fn filter_documents_keeps_only_enabled_modules() {
    let all = vec![doc("blog", "a"), doc("doc", "b"), doc("topic", "1"), doc("case", "c")];
    let enabled = vec!["blog".to_string(), "docs".to_string()];
    let filtered = filter_documents_by_enabled(all, &enabled);
    let kinds: Vec<&str> = filtered.iter().map(|d| d.kind.as_str()).collect();
    assert!(kinds.contains(&"blog"));
    assert!(kinds.contains(&"doc"));
    assert!(!kinds.contains(&"topic"));
    assert!(!kinds.contains(&"case"));
  }

  #[test]
  fn filter_documents_drops_all_when_no_modules_enabled() {
    let all = vec![doc("blog", "a"), doc("doc", "b")];
    let filtered = filter_documents_by_enabled(all, &[]);
    assert!(filtered.is_empty());
  }

  #[test]
  fn filter_documents_keeps_unknown_kinds() {
    // 未来若新增 lesson / podcast 等 kind，不应被默认丢弃
    let all = vec![doc("lesson", "a"), doc("podcast", "b")];
    let filtered = filter_documents_by_enabled(all, &["blog".to_string()]);
    assert_eq!(filtered.len(), 2);
  }

  #[test]
  fn filter_documents_gates_content_boards_by_module() {
    crate::register_extra_search_kinds(vec![
      crate::SearchKindSpec::new("board_a", "board_a", "A").with_topics_dir(),
      crate::SearchKindSpec::new("board_b", "board_b", "B").with_topics_dir(),
      crate::SearchKindSpec::new("board_c", "board_c", "C").with_topics_dir(),
    ]);
    let all = vec![doc("board_a", "x"), doc("board_b", "y"), doc("board_c", "z")];
    let enabled = vec!["board_a".to_string(), "board_b".to_string()];
    let filtered = filter_documents_by_enabled(all, &enabled);
    let kinds: Vec<&str> = filtered.iter().map(|d| d.kind.as_str()).collect();
    assert!(kinds.contains(&"board_a"));
    assert!(kinds.contains(&"board_b"));
    assert!(!kinds.contains(&"board_c"));
  }

  // ---- Phase 7.3.3：IndexManifest / diff_for_reindex ----

  fn versioned(kind: &str, ref_id: &str, mtime: u64) -> VersionedDoc {
    VersionedDoc {
      doc: IndexedDocument {
        kind: kind.to_string(),
        ref_id: ref_id.to_string(),
        title: ref_id.to_string(),
        body: String::new(),
        url: format!("/{}/{}", kind, ref_id),
        created_at: String::new(),
      },
      mtime_secs: mtime,
    }
  }

  fn manifest(files: &[(&str, u64)], dyn_docs: &[IndexedDocument]) -> IndexManifest {
    IndexManifest {
      version: IndexManifest::CURRENT_VERSION,
      files: files.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
      dyn_hashes: dyn_docs
        .iter()
        .map(|d| (format!("{}:{}", d.kind, d.ref_id), document_content_hash(d)))
        .collect(),
    }
  }

  #[test]
  fn manifest_round_trip_through_disk() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut files = BTreeMap::new();
    files.insert("blog:a".to_string(), 100u64);
    files.insert("doc:b/c".to_string(), 200u64);
    let mut dyn_hashes = BTreeMap::new();
    let sample = doc("case", "demo");
    dyn_hashes.insert("case:demo".to_string(), document_content_hash(&sample));
    let m = IndexManifest { version: IndexManifest::CURRENT_VERSION, files, dyn_hashes };
    m.save(tmp.path()).expect("save");
    let (loaded, was_current) = IndexManifest::load_with_status(tmp.path());
    assert!(was_current);
    assert_eq!(loaded, m);
  }

  #[test]
  fn manifest_load_outdated_version_returns_default() {
    let tmp = tempfile::tempdir().expect("tempdir");
    std::fs::write(
      tmp.path().join(IndexManifest::FILE_NAME),
      r#"{"version":3,"files":{"doc:axum/10-pitfalls":123},"dyn_uids":["case:demo"]}"#,
    )
    .unwrap();
    let (loaded, was_current) = IndexManifest::load_with_status(tmp.path());
    assert!(!was_current, "v3 manifest must trigger one-time migration to v4");
    assert_eq!(loaded, IndexManifest::default());
  }

  #[test]
  fn manifest_load_missing_returns_default() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (loaded, was_current) = IndexManifest::load_with_status(tmp.path());
    assert!(!was_current);
    assert_eq!(loaded, IndexManifest::default());
  }

  #[test]
  fn manifest_load_corrupt_returns_default() {
    let tmp = tempfile::tempdir().expect("tempdir");
    std::fs::write(tmp.path().join(IndexManifest::FILE_NAME), "not json {").unwrap();
    let (loaded, was_current) = IndexManifest::load_with_status(tmp.path());
    assert!(!was_current);
    assert_eq!(loaded, IndexManifest::default());
  }

  #[test]
  fn document_content_hash_is_deterministic_and_length_prefixed() {
    let a = IndexedDocument {
      kind: "paper".to_string(),
      ref_id: "1".to_string(),
      title: "ab".to_string(),
      body: "c".to_string(),
      url: "/papers/1".to_string(),
      created_at: "2026-12-30".to_string(),
    };
    let b = IndexedDocument {
      kind: "paper".to_string(),
      ref_id: "1".to_string(),
      title: "a".to_string(),
      body: "bc".to_string(),
      url: "/papers/1".to_string(),
      created_at: "2026-12-30".to_string(),
    };
    let h_a = document_content_hash(&a);
    assert_eq!(h_a.len(), 32);
    assert_eq!(h_a, document_content_hash(&a));
    assert_ne!(h_a, document_content_hash(&b), "length-prefixed fields must not collide");
  }

  #[test]
  fn diff_detects_added_file() {
    let prev = IndexManifest::default();
    let current = vec![versioned("blog", "a", 100)];
    let d = diff_for_reindex(&prev, current, vec![]);
    assert_eq!(d.upserts.len(), 1);
    assert_eq!(d.upserts[0].ref_id, "a");
    assert!(d.deletes.is_empty());
    assert_eq!(d.next.files.get("blog:a"), Some(&100));
  }

  #[test]
  fn diff_detects_modified_file_via_mtime() {
    let prev = manifest(&[("blog:a", 100)], &[]);
    let current = vec![versioned("blog", "a", 200)];
    let d = diff_for_reindex(&prev, current, vec![]);
    assert_eq!(d.upserts.len(), 1);
    assert!(d.deletes.is_empty());
    assert_eq!(d.next.files.get("blog:a"), Some(&200));
  }

  #[test]
  fn diff_skips_unchanged_file() {
    let prev = manifest(&[("blog:a", 100)], &[]);
    let current = vec![versioned("blog", "a", 100)];
    let d = diff_for_reindex(&prev, current, vec![]);
    assert!(d.upserts.is_empty());
    assert!(d.deletes.is_empty());
  }

  #[test]
  fn diff_detects_removed_file() {
    let prev = manifest(&[("blog:a", 100), ("blog:b", 100)], &[]);
    let current = vec![versioned("blog", "a", 100)];
    let d = diff_for_reindex(&prev, current, vec![]);
    assert!(d.upserts.is_empty());
    assert_eq!(d.deletes, vec!["blog:b".to_string()]);
    assert!(!d.next.files.contains_key("blog:b"));
  }

  #[test]
  fn diff_dyn_skips_unchanged_documents_on_repeat_tick() {
    let initial = vec![doc("case", "demo"), doc("paper", "2612.00001")];
    let first = diff_for_reindex(&IndexManifest::default(), vec![], initial.clone());
    assert_eq!(first.upserts.len(), 2);
    assert!(first.deletes.is_empty());

    // 重复定时增量刷新且内容未变：必须零 upsert、零 delete，避免周期性写段与内存膨胀。
    let second = diff_for_reindex(&first.next, vec![], initial);
    assert!(second.upserts.is_empty(), "unchanged dynamic docs must be skipped");
    assert!(second.deletes.is_empty());
    assert_eq!(second.next, first.next);
  }

  #[test]
  fn diff_dyn_upserts_only_modified_document() {
    let a = doc("case", "a");
    let b = doc("paper", "2612.00001");
    let prev = manifest(&[], &[a.clone(), b.clone()]);

    let mut b_edited = b;
    b_edited.body = "updated digest summary".to_string();
    let d = diff_for_reindex(&prev, vec![], vec![a, b_edited]);
    assert_eq!(d.upserts.len(), 1);
    assert_eq!(d.upserts[0].ref_id, "2612.00001");
    assert!(d.deletes.is_empty());
  }

  #[test]
  fn diff_dyn_detects_removed_dyn_uid() {
    let a = doc("case", "a");
    let b = doc("case", "b");
    let prev = manifest(&[], &[a.clone(), b]);
    let d = diff_for_reindex(&prev, vec![], vec![a]);
    assert!(d.upserts.is_empty(), "unchanged case:a must not be re-upserted");
    assert_eq!(d.deletes, vec!["case:b".to_string()]);
  }

  #[test]
  fn diff_mixes_file_and_dyn_sources() {
    let unchanged_dyn = doc("case", "stable");
    let gone_dyn = doc("case", "gone");
    let prev =
      manifest(&[("blog:keep", 50), ("blog:remove", 50)], &[unchanged_dyn.clone(), gone_dyn]);
    let current_files = vec![versioned("blog", "keep", 50), versioned("blog", "new", 99)];
    let current_dyn = vec![unchanged_dyn, doc("case", "added")];
    let d = diff_for_reindex(&prev, current_files, current_dyn);

    // upserts：仅新增文件 + 新增动态文档；未变更文件与动态文档一律跳过
    let mut upsert_ids: Vec<&str> = d.upserts.iter().map(|u| u.ref_id.as_str()).collect();
    upsert_ids.sort();
    assert_eq!(upsert_ids, vec!["added", "new"]);

    // deletes：消失的文件 + 消失的动态 uid
    let mut deletes_sorted = d.deletes.clone();
    deletes_sorted.sort();
    assert_eq!(deletes_sorted, vec!["blog:remove".to_string(), "case:gone".to_string()]);
  }

  #[test]
  fn filter_versioned_by_enabled_respects_module_switches() {
    crate::register_extra_search_kinds(vec![
      crate::SearchKindSpec::new("custom-enabled", "custom-enabled", "CE"),
      crate::SearchKindSpec::new("custom-disabled", "custom-disabled", "CD"),
    ]);
    let docs = vec![
      versioned("blog", "a", 1),
      versioned("case", "b", 1),
      versioned("custom-enabled", "c", 1),
      versioned("custom-disabled", "d", 1),
    ];
    let enabled = vec!["blog".to_string(), "custom-enabled".to_string()];
    let filtered = filter_versioned_by_enabled(docs, &enabled);
    let kinds: Vec<&str> = filtered.iter().map(|v| v.doc.kind.as_str()).collect();
    assert!(kinds.contains(&"blog"));
    assert!(kinds.contains(&"custom-enabled"));
    assert!(!kinds.contains(&"case"));
    assert!(!kinds.contains(&"custom-disabled"));
  }
}
