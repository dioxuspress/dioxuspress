use dioxus::prelude::*;
use dioxus_shadcn::{
  badge_class, card_class, BadgeVariant, Empty, EmptyDescription, Spinner, SpinnerSize, TreeItem,
};

use crate::server::{
  doc_nav, get_doc_content, list_doc_volumes, DocTreeNode, DocVolume, CARD_CHAPTERS,
};
use widgets::Markdown;

use app_core::i18n::{t, Language};

/// 当前语言（缺省 Zh）。O11：文档页 UI 文案与伴生正文随语言切换。
fn current_lang() -> Language {
  try_consume_context::<Signal<Language>>().map(|s| s()).unwrap_or_default()
}

fn lang_param(lang: Language) -> Option<String> {
  match lang {
    Language::En => Some("en".to_string()),
    Language::Zh => Some("zh".to_string()),
  }
}

/// 给定文档路径段，构造 SPA URL（`/docs/<path>`）。
fn doc_href(path: &str) -> String {
  if path.is_empty() {
    "/docs".to_string()
  } else {
    format!("/docs/{}", path)
  }
}

/// /docs 文档首页：左侧一级分类列表 + 右侧欢迎页和分类卡片。
/// 重构 B4：树形导航改由 `DocsIndexInner` 用 use_server_future 服务端预取（随 SSR HTML 下发）。
#[component]
pub fn Docs() -> Element {
  rsx! {
      section { class: "min-h-screen bg-white dark:bg-slate-950",
          SuspenseBoundary {
              fallback: |_| rsx! {
                  div { class: "flex items-center justify-center py-20",
                      Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                  }
              },
              DocsIndexInner {}
          }
      }
  }
}

#[component]
fn DocsIndexInner() -> Element {
  let lang = current_lang();
  let lang_code = lang_param(lang);
  let tree = use_server_future(use_reactive!(|lang_code| async move {
    list_doc_volumes(lang_code).await.unwrap_or_default()
  }))?;
  let has_any_bilingual =
    tree().as_ref().is_some_and(|vols| vols.iter().any(|v| v.node.has_bilingual));

  rsx! {
      widgets::PageMetaTags {
          title: t(lang, "docs.title"),
          description: t(lang, "docs.subtitle"),
          path: "/docs".to_string(),
          bilingual: has_any_bilingual.then_some(lang == Language::En),
      }
      div { class: "max-w-7xl mx-auto flex",
              // 左侧导航：一级分类列表（仅桌面端显示）
              aside { class: "hidden lg:block shrink-0 w-64 sticky top-14 h-[calc(100vh-3.5rem)] overflow-y-auto border-r border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950 pt-8 pb-12 px-4",
                  nav {
                      h3 { class: "text-xs font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400 px-3 mb-4", "{t(lang, \"docs.nav\")}" }
                      if let Some(ref vols) = tree() {
                          for vol in vols.iter() {
                              {render_sidebar_link(vol)}
                          }
                      }
                  }
              }

              // 右侧：欢迎页 + 分类卡片
              div { class: "flex-1 min-w-0 px-6 lg:px-12 py-10",
                  div { class: "max-w-4xl mx-auto",
                      // 标题
                      div { class: "mb-12",
                          h1 { class: "text-3xl font-extrabold text-slate-900 dark:text-white mb-3", "{t(lang, \"docs.title\")}" }
                          p { class: "text-lg text-slate-600 dark:text-slate-400 leading-relaxed",
                              "{t(lang, \"docs.subtitle\")}"
                          }
                      }

                      // 分类卡片
                      match tree() {
                          Some(vols) if !vols.is_empty() => rsx! {
                              div { class: "grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6",
                                  for vol in vols.iter() {
                                      {render_doc_card(vol)}
                                  }
                              }
                          },
                          Some(_) => rsx! {
                              Empty { class: "py-20", EmptyDescription { "{t(lang, \"docs.empty\")}" } }
                          },
                          None => rsx! {
                              div { class: "flex items-center justify-center py-20",
                                  Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                              }
                          },
                      }
                  }
              }
          }
  }
}

/// 侧栏链接：一级分类项
fn render_sidebar_link(vol: &DocVolume) -> Element {
  let node = &vol.node;
  let href = if node.has_content { doc_href(&node.path) } else { "/docs".to_string() };
  let child_count = vol.pages;

  rsx! {
      Link {
          to: href.clone(),
          class: "flex items-center justify-between px-3 py-2.5 rounded-lg text-sm font-medium text-slate-700 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800 transition-colors mb-1",
          span { "{node.title}" }
          span { class: badge_class(BadgeVariant::Secondary, "rounded-full px-1.5 font-normal text-muted-foreground"),
              "{child_count}"
          }
      }
  }
}

/// 卷卡片：标题、页数、前几章
fn render_doc_card(vol: &DocVolume) -> Element {
  let lang = current_lang();
  let node = &vol.node;
  let href = if node.has_content { doc_href(&node.path) } else { "/docs".to_string() };
  let child_count = vol.pages;

  // 子项标题列表（服务端多给一个，用来判断有没有更多）
  let child_titles: Vec<String> =
    node.children.iter().take(CARD_CHAPTERS).map(|c| c.title.clone()).collect();
  let has_more = node.children.len() > CARD_CHAPTERS;

  rsx! {
      Link {
          to: href.clone(),
          class: card_class("group block p-6 rounded-2xl hover:border-primary/50 hover:shadow-lg transition-all"),
          // 标题行
          div { class: "flex items-center justify-between mb-3",
              h3 { class: "text-lg font-bold text-slate-900 dark:text-white group-hover:text-primary transition-colors",
                  "{node.title}"
              }
              span { class: badge_class(BadgeVariant::Secondary, "rounded-full font-normal text-muted-foreground"),
                  "{child_count} {t(lang, \"docs.count_unit\")}"
              }
          }
          // 子项列表
          if !child_titles.is_empty() {
              ul { class: "space-y-1",
                  for title in child_titles.iter() {
                      li { class: "text-sm text-slate-600 dark:text-slate-400 flex items-center gap-2",
                          span { class: "w-1 h-1 rounded-full bg-slate-400 dark:bg-slate-600 shrink-0" }
                          "{title}"
                      }
                  }
                  if has_more {
                      li { class: "text-xs text-slate-400 italic", "{t(lang, \"docs.more\")}" }
                  }
              }
          }
          // 底部箭头
          div { class: "mt-4 flex items-center text-sm font-medium text-primary opacity-0 group-hover:opacity-100 transition-opacity",
              "{t(lang, \"docs.start_reading\")}"
              svg { class: "w-4 h-4 ml-1", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
                  path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M9 5l7 7-7 7" }
              }
          }
      }
  }
}

/// 文档页面：左侧树形导航 + 右侧 Markdown 内容（手机上导航收进抽屉，`ReadingLayout`，T3）。
///
/// `footer` 插槽：标注层（AnnotationLayer）与讨论面板（DiscussionPanel）是跨模块
/// 组合（分属 course / forum），为避免 docs 模块编译期依赖兄弟模块，这两个组件
/// 由组合根 `app` 装配后通过该插槽注入；docs 自身只渲染内容主体。
/// 侧栏（`DocTree`）与正文（`DocPageInner`）都由 use_server_future 服务端预取
/// （随 SSR HTML 下发），各在一个 SuspenseBoundary 里：换页只有正文重取，侧栏留在原处不闪。
#[component]
pub fn DocPage(path: Vec<String>, footer: Element) -> Element {
  let doc_path = path.join("/");
  rsx! {
      section { class: "min-h-screen bg-white dark:bg-slate-950",
          widgets::ReadingLayout {
              path: doc_path.clone(),
              nav_label: t(current_lang(), "docs.nav"),
              nav: rsx! {
                  SuspenseBoundary { fallback: |_| VNode::empty(),
                      DocTree { active_path: doc_path.clone() }
                  }
              },
              // 正文 + 页内目录（DocPageInner 里，目录来自正文）
              SuspenseBoundary {
                  fallback: |_| rsx! {
                      div { class: "flex items-center justify-center py-20",
                          Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                      }
                  },
                  DocPageInner { path: path.clone(), footer: footer.clone() }
              }
          }
      }
  }
}

/// 侧栏树：服务端预取。用 use_resource 时 hydration 那一刻它还是 None，
/// SSR 出来的侧栏不会被接管，里面的 Link 点下去是整页刷新。
/// 有正文的节点值为站内路径（可导航），没有正文的值为 `group:<path>`（只展开）。
#[component]
fn DocTree(active_path: String) -> Element {
  // 只取当前卷的完整子树；同一卷内跳页 volume 不变不会重取，切换界面语言时立即重取本地化侧栏
  let volume = active_path.split('/').next().unwrap_or_default().to_string();
  let lang_code = lang_param(current_lang());
  let tree = use_server_future(use_reactive!(|(volume, lang_code)| async move {
    doc_nav(volume, lang_code).await.unwrap_or_default()
  }))?;
  let Some(nodes) = tree() else {
    return VNode::empty();
  };
  // 当前页所在的分支（含当前页自己）都展开
  let mut expand = Vec::new();
  collect_within(&nodes, &active_path, &mut expand);
  rsx! {
      nav { "aria-label": "{t(current_lang(), \"docs.nav\")}",
          widgets::NavTree {
              label: t(current_lang(), "docs.nav"),
              active: doc_href(&active_path),
              expand,
              for node in nodes.iter() {
                  {doc_tree_item(node, 1)}
              }
          }
      }
  }
}

fn tree_value(node: &DocTreeNode) -> String {
  if node.has_content {
    doc_href(&node.path)
  } else {
    format!("group:{}", node.path)
  }
}

/// `active_path` 所在的节点及其所有祖先的树值。
fn collect_within(nodes: &[DocTreeNode], active_path: &str, out: &mut Vec<String>) {
  for node in nodes {
    if is_path_within(node, active_path) {
      out.push(tree_value(node));
      collect_within(&node.children, active_path, out);
    }
  }
}

fn doc_tree_item(node: &DocTreeNode, level: u32) -> Element {
  let row_class = if level == 1 {
    "text-xs font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400 [[aria-selected=true]>&]:text-primary"
  } else {
    "text-sm text-slate-700 dark:text-slate-300 [[aria-selected=true]>&]:text-primary"
  };
  let group = (!node.children.is_empty()).then(|| {
    rsx! {
        for child in node.children.iter() {
            {doc_tree_item(child, level + 1)}
        }
    }
  });
  rsx! {
      TreeItem { value: tree_value(node), class: row_class, group,
          if node.has_content {
              Link { to: doc_href(&node.path), class: "flex-1 min-w-0 py-0.5", "{node.title}" }
          } else {
              span { class: "flex-1 min-w-0", "{node.title}" }
          }
      }
  }
}

#[component]
fn DocPageInner(path: Vec<String>, footer: Element) -> Element {
  let lang = current_lang();
  let lang_code = lang_param(lang);
  let doc_path = path.join("/");
  let doc_path_for_meta = doc_path.clone();
  // Markdown blog_id 携带 "doc:<path>" 前缀，JS 运行时以此识别资源归属
  let anno_blog_id = format!("doc:{}", doc_path);

  // 正文：use_server_future 服务端预取，随路由参数 doc_path 或语言 lang_code 变化重取。
  let content = use_server_future(use_reactive!(|(doc_path, lang_code)| async move {
    get_doc_content(doc_path, lang_code).await
  }))?;

  rsx! {
      match content() {
          Some(Ok(Some(resp))) => rsx! {
              div { class: "flex justify-center gap-10",
                  // 正文语言由服务端按实际命中的文件（英文伴生文件 vs 回退中文）标定，保证读屏与爬虫语义准确。
                  article { class: "min-w-0 flex-1 max-w-3xl", lang: "{resp.resolved_lang}",
                      // SEO：title / description / canonical / hreflang / og / JSON-LD 由 PageMetaTags 输出
                      // （服务端已从正文补齐），这里只补 keywords。
                      widgets::PageMetaTags {
                          title: resp.meta.title.clone(),
                          description: resp.meta.description.clone(),
                          path: format!("/docs/{}", doc_path_for_meta),
                          schema: Some(doc_schema(&resp.meta, &resp.resolved_lang)),
                          image: resp.meta.image.clone(),
                          bilingual: resp.has_bilingual.then_some(resp.resolved_lang == "en"),
                      }
                      if !resp.meta.keywords.is_empty() {
                          document::Meta { name: "keywords", content: "{resp.meta.keywords.join(\", \")}" }
                      }
                      if !resp.breadcrumbs.is_empty() {
                          nav {
                              "aria-label": "{t(lang, \"docs.breadcrumb_label\")}",
                              class: "mb-5 flex flex-wrap items-center gap-1.5 text-xs text-slate-500 dark:text-slate-400",
                              Link {
                                  to: "/docs",
                                  class: "hover:text-primary transition-colors inline-flex items-center gap-1",
                                  svg { class: "w-3.5 h-3.5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
                                      path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M3 12l2-2m0 0l7-7 7 7M5 10v10a1 1 0 001 1h3m10-11l2 2m-2-2v10a1 1 0 01-1 1h-3m-6 0a1 1 0 001-1v-4a1 1 0 011-1h2a1 1 0 011 1v4a1 1 0 001 1m-6 0h6" }
                                  }
                                  span { "{t(lang, \"docs.title\")}" }
                              }
                              for (idx, crumb) in resp.breadcrumbs.iter().enumerate() {
                                  span { class: "text-slate-300 dark:text-slate-600 select-none", "/" }
                                  if idx + 1 == resp.breadcrumbs.len() {
                                      span { class: "font-medium text-primary bg-primary/10 px-2 py-0.5 rounded-full", "{crumb.title}" }
                                  } else if !crumb.path.is_empty() {
                                      Link {
                                          to: doc_href(&crumb.path),
                                          class: "hover:text-primary transition-colors",
                                          "{crumb.title}"
                                      }
                                  } else {
                                      span { "{crumb.title}" }
                                  }
                              }
                          }
                      }
                      if let Some(ref src) = resp.meta.source {
                          a {
                              href: "https://docs.rs/{src.krate}/{src.version}",
                              target: "_blank",
                              rel: "noopener",
                              class: badge_class(BadgeVariant::Secondary, "mb-4 rounded-full font-normal text-muted-foreground"),
                              "{t(lang, \"docs.based_on\")} {src.krate} {src.version}"
                          }
                      }
                      div { class: "text-slate-700 dark:text-slate-200",
                          Markdown {
                              content: resp.content.clone(),
                              blog_id: anno_blog_id.clone(),
                              image_sizes: resp.image_sizes,
                          }
                      }
                      if let Some(edit_url) = app_core::settings::SiteConfig::active().docs_edit_url(&resp.source_file) {
                          div { class: "mt-8 flex items-center",
                              a {
                                  href: "{edit_url}",
                                  target: "_blank",
                                  rel: "noopener noreferrer",
                                  class: "inline-flex items-center gap-1.5 text-sm font-medium text-primary hover:underline",
                                  svg { class: "w-4 h-4", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
                                      path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z" }
                                  }
                                  "{t(lang, \"docs.edit_page\")}"
                              }
                          }
                      }
                      if resp.prev.is_some() || resp.next.is_some() {
                          nav { class: "mt-12 pt-6 border-t border-slate-200 dark:border-slate-800 grid grid-cols-1 sm:grid-cols-2 gap-4",
                              if let Some(ref link) = resp.prev {
                                  Link {
                                      to: doc_href(&link.path),
                                      rel: "prev",
                                      class: "block rounded-lg border border-slate-200 dark:border-slate-800 p-4 hover:border-primary transition-colors",
                                      span { class: "block text-xs text-slate-500 dark:text-slate-400", "← {t(lang, \"docs.prev\")}" }
                                      span { class: "block mt-1 font-medium text-slate-900 dark:text-white", "{link.title}" }
                                  }
                              }
                              if let Some(ref link) = resp.next {
                                  Link {
                                      to: doc_href(&link.path),
                                      rel: "next",
                                      class: "block rounded-lg border border-slate-200 dark:border-slate-800 p-4 hover:border-primary transition-colors text-right sm:col-start-2",
                                      span { class: "block text-xs text-slate-500 dark:text-slate-400", "{t(lang, \"docs.next\")} →" }
                                      span { class: "block mt-1 font-medium text-slate-900 dark:text-white", "{link.title}" }
                                  }
                              }
                          }
                      }
                      // 跨模块组合（标注层 + 讨论面板）由 app 层注入。
                      {footer.clone()}
                  }
                  aside { class: "hidden xl:block w-56 shrink-0",
                      div { class: "sticky top-20 max-h-[calc(100vh-6rem)] overflow-y-auto",
                          widgets::OnThisPage {
                              entries: widgets::heading_outline(&resp.content),
                              title: t(lang, "toc.title"),
                          }
                      }
                  }
              }
          },
          Some(Ok(None)) => rsx! { widgets::NotFound { message: t(lang, "docs.not_found") } },
          Some(Err(_)) => rsx! { widgets::LoadFailed { message: t(lang, "common.load_failed") } },
          None => rsx! {
              div { class: "flex items-center justify-center py-20",
                  Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
              }
          },
      }
  }
}

/// 判断 active_path 是否属于某节点及其子树
fn is_path_within(node: &DocTreeNode, active_path: &str) -> bool {
  if active_path == node.path || active_path.starts_with(&format!("{}/", node.path)) {
    return true;
  }
  node.children.iter().any(|c| is_path_within(c, active_path))
}

/// 文档页的 schema.org `TechArticle`；锁了源码版本的页面带上 `about`（对应的 crate 与版本）。
fn doc_schema(meta: &crate::server::DocMeta, in_language: &str) -> serde_json::Value {
  let mut v = serde_json::json!({
    "@type": "TechArticle",
    "headline": meta.title,
    "description": meta.description,
    "inLanguage": in_language,
    "isPartOf": { "@type": "WebSite", "name": widgets::site_name() },
  });
  if !meta.keywords.is_empty() {
    v["keywords"] = meta.keywords.join(", ").into();
  }
  if let Some(img) = meta.image.as_deref().filter(|s| !s.is_empty()) {
    v["image"] = img.into();
  }
  if let Some(src) = &meta.source {
    v["about"] = serde_json::json!({
      "@type": "SoftwareSourceCode",
      "name": src.krate,
      "version": src.version,
      "url": format!("https://docs.rs/{}/{}", src.krate, src.version),
      "programmingLanguage": "Rust",
    });
  }
  v
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::server::DocMeta;

  #[test]
  fn doc_schema_includes_image_only_when_non_empty() {
    let meta = DocMeta {
      title: "tokio 源码解析".into(),
      description: "异步运行时".into(),
      image: Some("/docs-files/tokio/arch.og.png".into()),
      ..Default::default()
    };
    let schema = doc_schema(&meta, "zh-CN");
    assert_eq!(schema["image"], "/docs-files/tokio/arch.og.png");

    let empty = DocMeta { title: "t".into(), image: Some(String::new()), ..Default::default() };
    assert!(doc_schema(&empty, "zh-CN").get("image").is_none());
  }
}
