//! Phase 3.3：Classic 布局 — 完整 Navbar + Footer。
//!
//! 内容与 Phase 3.0 之前的 `Navbar` 组件一致：左侧 Logo + 主导航，右侧搜索 /
//! ThemePicker / 语言 / 暗色 / 用户菜单，下方 main 嵌入 `Outlet::<Route>`，
//! 末尾 Footer。
//!
//! 与 [`super::minimal::MinimalShell`] 互为备选；由 `Navbar` 根据 server fn
//! `get_active_layout` 切换。

use dioxus::prelude::*;
use dioxus::router::Link;
use dioxus_shadcn::{
  Button, ButtonSize, ButtonVariant, Sheet, SheetClose, SheetContent, SheetOverlay, SheetSide,
  SheetTitle,
};

use crate::components::ecosystem_menu::EcosystemMenu;
use crate::components::lang_picker::LangPicker;
use crate::components::layouts::{path_within, FooterBoardLink, NavEcosystem};
use crate::components::module_gate::use_enabled_modules;
use crate::components::theme_picker::ThemePicker;
use crate::components::user_menu::UserMenu;
use crate::components::view::Container;
use crate::i18n::{t, use_i18n};
use module_search::search::SearchButton;

/// Classic shell：完整 Navbar+Footer。`children` 嵌于 main 中。
#[component]
pub fn ClassicShell(
  current_path: String,
  #[props(default)] ecosystems: Vec<NavEcosystem>,
  #[props(default)] extra_nav_links: Vec<FooterBoardLink>,
  #[props(default)] footer_boards: Vec<FooterBoardLink>,
  children: Element,
) -> Element {
  let lang = use_i18n();
  let mut is_dark = use_signal(|| false);
  let mut show_auth_modal = crate::use_auth_modal();
  let session_user = crate::use_session_user();
  // Phase 9.4：mobile 抽屉开关。md:hidden 显示一个 hamburger button，
  // 点击展开 header 下方的纵向 nav，让窄屏用户也能跳到板块。
  let mut show_mobile_menu = use_signal(|| false);

  // 同步翻译（方案 A）：读 `lang` 信号即可随语言切换重渲染，无服务端往返。
  let t_blog = t(lang(), "nav.blog");
  let t_podcast = t(lang(), "nav.podcast");
  let t_forum = t(lang(), "nav.forum");

  // Phase 3.4：站点模块开关（编译进来且 site.json 未关）。
  let enabled = use_enabled_modules();
  let on_blog = enabled.iter().any(|s| s == "blog");
  let on_podcast = enabled.iter().any(|s| s == "podcast");
  let on_cases = enabled.iter().any(|s| s == "cases");
  let on_course = enabled.iter().any(|s| s == "course");
  let on_forum = enabled.iter().any(|s| s == "forum");
  let on_docs = enabled.iter().any(|s| s == "docs");
  let on_about = enabled.iter().any(|s| s == "about");
  let extra_links: Vec<FooterBoardLink> =
    extra_nav_links.into_iter().filter(|l| enabled.iter().any(|s| s == l.module_id)).collect();
  // 页脚「专题」列：由宿主站点注入并按开关过滤。
  let boards: Vec<FooterBoardLink> =
    footer_boards.into_iter().filter(|b| enabled.iter().any(|s| s == b.module_id)).collect();

  let current_for_link = current_path.clone();
  let link_class = move |section: &str| {
    let is_active = path_within(&current_for_link, section);

    if is_active {
      "px-2 text-[var(--color-primary)] font-bold border-b-2 border-[var(--color-primary)] h-14 flex items-center whitespace-nowrap shrink-0"
    } else {
      "px-2 text-slate-700 hover:text-slate-900 dark:text-slate-200 dark:hover:text-white transition-colors h-14 flex items-center whitespace-nowrap shrink-0"
    }
  };

  // Initialize dark mode preference
  use_effect(move || {
    let dark = widgets::browser::dark_mode_preference();
    widgets::browser::set_class(true, "dark", dark);
    is_dark.set(dark);
  });

  let toggle_dark = move |_| {
    let new_val = !is_dark();
    is_dark.set(new_val);
    widgets::browser::set_dark_mode(new_val);
  };

  rsx! {
      div { class: "min-h-screen flex flex-col",
          a {
              href: "#main-content",
              class: "sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[100] focus:rounded-md focus:bg-primary focus:px-3 focus:py-2 focus:text-sm focus:font-semibold focus:text-primary-foreground focus:shadow-lg",
              "{t(lang(), \"nav.skip_to_content\")}"
          }
          header { class: "sticky top-0 z-50 border-b border-slate-200/70 bg-white/80 backdrop-blur dark:bg-slate-950/70 dark:border-slate-800",
              // 顶栏加宽容器（比正文 max-w-7xl 更宽）：双生态 mega + 4 内容入口 +
              // 完整站名 + 右侧控件，加宽后 justify-between 才有富余拉开间距。
              div { class: "mx-auto max-w-[88rem] px-4 sm:px-6 lg:px-8",
                  div { class: "h-14 flex items-center justify-between gap-4",
                      div { class: "flex items-center gap-3 min-w-0",
                          Link {
                              to: "/",
                              // 站名不截断（O8）：<sm 时主题 / 语言收进抽屉、登录只留图标，
                              // 右侧按钮组让出的宽度足够放下完整站名。
                              class: "font-extrabold tracking-tight text-flow whitespace-nowrap inline-flex items-center gap-2 shrink-0",
                              super::BrandMark {}
                          }
                          // 双生态为主：生态 mega 菜单 + 内容类型入口。
                          nav { class: "hidden xl:flex items-center gap-1 text-sm font-medium", "aria-label": "{t(lang(), \"nav.main\")}",
                              for eco in ecosystems.iter() {
                                  EcosystemMenu { key: "{eco.id}", eco: eco.clone(), current_path: current_path.clone(), enabled: enabled.clone() }
                              }
                              for item in extra_links.iter() {
                                  Link { key: "{item.path}", to: item.path, class: link_class(item.path), "{t(lang(), item.label_key)}" }
                              }
                              if on_cases {
                                  Link { to: "/case", class: link_class("/case"), "{t(lang(), \"nav.cases\")}" }
                              }
                              if on_course {
                                  Link { to: "/course", class: link_class("/course"), "{t(lang(), \"nav.course\")}" }
                              }
                              if on_blog {
                                  Link { to: "/blog", class: link_class("/blog"), "{t_blog}" }
                              }
                              if on_podcast {
                                  Link { to: "/podcast", class: link_class("/podcast"), "{t_podcast}" }
                              }
                              if on_forum {
                                  Link { to: "/topics", class: link_class("/topics"), "{t_forum}" }
                              }
                          }
                      }

                      div { class: "flex items-center gap-1.5 sm:gap-2 shrink-0",
                          // Phase 9.4: mobile / compact hamburger（xl:hidden）。点击展开板块抽屉，
                          // 避免 1024px–1279px 窄桌面下 8 项导航与右侧控件挤压碰撞。
                          Button {
                              r#type: "button",
                              variant: ButtonVariant::Ghost,
                              size: ButtonSize::Icon,
                              class: "xl:hidden h-9 w-9 text-muted-foreground",
                              onclick: move |_| show_mobile_menu.set(true),
                              "aria-label": "{t(lang(), \"nav.menu\")}",
                              "aria-expanded": show_mobile_menu().to_string(),
                              svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24", "aria-hidden": "true",
                                  path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M4 6h16M4 12h16M4 18h16" }
                              }
                          }

                          // Search
                          SearchButton {}

                          // Phase 3.1: Theme switcher / 语言下拉。<sm 收进移动抽屉（见下）。
                          div { class: "hidden sm:contents",
                              ThemePicker {}
                              LangPicker {}
                          }

                          // Dark Mode Toggle
                          Button {
                              r#type: "button",
                              variant: ButtonVariant::Ghost,
                              size: ButtonSize::Icon,
                              class: "h-9 w-9 text-muted-foreground",
                              onclick: toggle_dark,
                              "aria-label": "{t(lang(), \"nav.toggle_dark\")}",
                              "aria-pressed": is_dark().to_string(),
                              if is_dark() {
                                  svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
                                      path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M12 3v1m0 16v1m9-9h-1M4 12H3m15.364 6.364l-.707-.707M6.343 6.343l-.707-.707m12.728 0l-.707.707M6.343 17.657l-.707.707M16 12a4 4 0 11-8 0 4 4 0 018 0z" }
                                  }
                              } else {
                                  svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
                                      path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M20.354 15.354A9 9 0 018.646 3.646 9.003 9.003 0 0012 21a9.003 9.003 0 008.354-5.646z" }
                                  }
                              }
                          }

                          // User avatar / Sign In
                          if let Some(ref u) = session_user() {
                              UserMenu { user: u.clone(), compact: false, show_my_topics: on_forum }
                          } else if cfg!(feature = "accounts") {
                              Button {
                                  r#type: "button",
                                  variant: ButtonVariant::Ghost,
                                  size: ButtonSize::Sm,
                                  class: "gap-1.5 whitespace-nowrap",
                                  onclick: move |_| show_auth_modal.set(true),
                                  "aria-label": "{t(lang(), \"auth.sign_in\")}",
                                  svg { class: "w-4 h-4", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
                                      path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M15.75 6a3.75 3.75 0 11-7.5 0 3.75 3.75 0 017.5 0zM4.501 20.118a7.5 7.5 0 0114.998 0A17.933 17.933 0 0112 21.75c-2.676 0-5.216-.584-7.499-1.632z" }
                                  }
                                  span { class: "hidden sm:inline", "{t(lang(), \"auth.sign_in\")}" }
                              }
                          }
                      }
                  }

                  // Mobile 抽屉（<lg）：双生态分组（标题 + 该生态领域）在前，
                  // 内容类型入口（案例/课程/博客/播客/论坛）在后；点链接后自动收起。
              }
          }

          // 移动端板块抽屉：放在 header 之外——header 的 backdrop-filter 会成为
          // fixed 子元素的定位容器，全屏遮罩会被限制在 header 里。
          Sheet { open: show_mobile_menu(), on_open_change: move |v| show_mobile_menu.set(v),
              SheetOverlay { class: "xl:hidden" }
              SheetContent { side: SheetSide::Right, class: "xl:hidden w-72 max-w-[85vw] overflow-y-auto p-4", "aria-label": "{t(lang(), \"nav.menu\")}",
                  SheetTitle { class: "sr-only", "{t(lang(), \"nav.menu\")}" }
                  SheetClose { class: "p-1",
                      svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24", "aria-hidden": "true",
                          path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M6 18L18 6M6 6l12 12" }
                      }
                      span { class: "sr-only", "{t(lang(), \"auth.close\")}" }
                  }
                  nav { class: "flex flex-col text-sm font-medium", "aria-label": "{t(lang(), \"nav.menu\")}",
                      // 生态分组：标题 + 已启用领域链接
                      for eco in ecosystems.iter() {
                          {
                              let domains: Vec<_> = eco.domains.iter().filter(|d| enabled.iter().any(|e| e == d.module_id)).cloned().collect();
                              rsx! {
                                  if !domains.is_empty() {
                                      p { key: "{eco.id}-h", class: "px-2 pt-2 pb-1 text-xs font-semibold uppercase tracking-wider text-slate-400 dark:text-slate-500", "{t(lang(), eco.label_key)}" }
                                      for d in domains.iter() {
                                          Link { key: "{d.id}", to: d.path, class: "px-3 py-2 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-700 dark:text-slate-200 transition-colors", onclick: move |_| show_mobile_menu.set(false), "{t(lang(), d.label_key)}" }
                                      }
                                  }
                              }
                          }
                      }
                      if !ecosystems.is_empty() {
                          div { class: "my-2 border-t border-slate-200/70 dark:border-slate-800" }
                      }
                      // 内容类型入口
                      if on_cases {
                          Link { to: "/case", class: "px-2 py-2 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-700 dark:text-slate-200 transition-colors", onclick: move |_| show_mobile_menu.set(false), "{t(lang(), \"nav.cases\")}" }
                      }
                      if on_course {
                          Link { to: "/course", class: "px-2 py-2 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-700 dark:text-slate-200 transition-colors", onclick: move |_| show_mobile_menu.set(false), "{t(lang(), \"nav.course\")}" }
                      }
                      if on_blog {
                          Link { to: "/blog", class: "px-2 py-2 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-700 dark:text-slate-200 transition-colors", onclick: move |_| show_mobile_menu.set(false), "{t_blog}" }
                      }
                      if on_podcast {
                          Link { to: "/podcast", class: "px-2 py-2 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-700 dark:text-slate-200 transition-colors", onclick: move |_| show_mobile_menu.set(false), "{t_podcast}" }
                      }
                      if on_forum {
                          Link { to: "/topics", class: "px-2 py-2 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-700 dark:text-slate-200 transition-colors", onclick: move |_| show_mobile_menu.set(false), "{t_forum}" }
                      }
                      if on_docs {
                          Link { to: "/docs", class: "px-2 py-2 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-700 dark:text-slate-200 transition-colors", onclick: move |_| show_mobile_menu.set(false), "{t(lang(), \"nav.docs\")}" }
                      }
                      // <sm 顶栏放不下的主题 / 语言切换（主题列表在抽屉打开时才挂载，避免 SSR 重复序列化全部主题）
                      div { class: "sm:hidden mt-3 pt-3 border-t border-slate-200/70 dark:border-slate-800 flex items-center gap-2",
                          if show_mobile_menu() {
                              ThemePicker {}
                          }
                          LangPicker {}
                      }
                  }
              }
          }

          main { id: "main-content", class: "flex-1",
              {children}
          }

          footer { class: "border-t border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950 shrink-0",
              Container {
                  // 加厚 footer：品牌简介 + 内容栏 + 社区栏
                  div { class: "py-12 grid grid-cols-2 md:grid-cols-5 gap-8 text-sm",
                      div { class: "col-span-2 md:col-span-2",
                          Link {
                              to: "/",
                              class: "font-extrabold text-flow text-base inline-flex items-center gap-2",
                              super::BrandMark {}
                          }
                          p { class: "mt-2 max-w-sm text-slate-500 dark:text-slate-400 leading-relaxed",
                              "{app_core::settings::SiteConfig::active().footer_tagline(lang())}"
                          }
                      }
                      div {
                          p { class: "text-xs font-semibold uppercase tracking-wider text-slate-400 dark:text-slate-500 mb-3", "{t(lang(), \"footer.col.content\")}" }
                          div { class: "flex flex-col gap-2 text-slate-600 dark:text-slate-300",
                              for item in extra_links.iter() {
                                  Link { key: "f-{item.path}", to: item.path, class: "hover:text-[var(--color-primary)] transition-colors", "{t(lang(), item.label_key)}" }
                              }
                              if on_cases {
                                  Link { to: "/case", class: "hover:text-[var(--color-primary)] transition-colors", "{t(lang(), \"nav.cases\")}" }
                              }
                              if on_course {
                                  Link { to: "/course", class: "hover:text-[var(--color-primary)] transition-colors", "{t(lang(), \"nav.course\")}" }
                              }
                              if on_docs {
                                  Link { to: "/docs", class: "hover:text-[var(--color-primary)] transition-colors", "{t(lang(), \"mega.learn.docs\")}" }
                              }
                              if on_blog {
                                  Link { to: "/blog", class: "hover:text-[var(--color-primary)] transition-colors", "{t_blog}" }
                              }
                              if on_podcast {
                                  Link { to: "/podcast", class: "hover:text-[var(--color-primary)] transition-colors", "{t_podcast}" }
                              }
                          }
                      }
                      if !boards.is_empty() {
                          div {
                              p { class: "text-xs font-semibold uppercase tracking-wider text-slate-400 dark:text-slate-500 mb-3", "{t(lang(), \"footer.col.topics\")}" }
                              div { class: "flex flex-col gap-2 text-slate-600 dark:text-slate-300",
                                  for b in boards.iter() {
                                      Link { key: "{b.label_key}", to: b.path, class: "hover:text-[var(--color-primary)] transition-colors", "{t(lang(), b.label_key)}" }
                                  }
                              }
                          }
                      }
                      div {
                          p { class: "text-xs font-semibold uppercase tracking-wider text-slate-400 dark:text-slate-500 mb-3", "{t(lang(), \"footer.col.community\")}" }
                          div { class: "flex flex-col gap-2 text-slate-600 dark:text-slate-300",
                              if on_forum {
                                  Link { to: "/topics", class: "hover:text-[var(--color-primary)] transition-colors", "{t_forum}" }
                              }
                              // /feed.xml 是服务端路由，不走客户端 Router
                              a { href: "/feed.xml", class: "hover:text-[var(--color-primary)] transition-colors", "{t(lang(), \"footer.rss\")}" }
                              if on_about {
                                  Link { to: "/about", class: "hover:text-[var(--color-primary)] transition-colors", "{t(lang(), \"footer.about\")}" }
                              }
                              for item in app_core::settings::SiteConfig::active().footer.social.iter().filter(|s| !s.label.trim().is_empty() && !s.url.trim().is_empty()) {
                                  a {
                                      key: "{item.label}-{item.url}",
                                      href: "{item.url}",
                                      target: "_blank",
                                      rel: "noopener noreferrer",
                                      class: "hover:text-[var(--color-primary)] transition-colors",
                                      "{item.label}"
                                  }
                              }
                          }
                      }
                  }
                  {
                      let footer_cfg = app_core::settings::SiteConfig::active();
                      let legal_links = footer_cfg.footer.valid_legal_links();
                      let support_email = footer_cfg.footer_support_email();
                      let icp = footer_cfg.footer_icp();
                      rsx! {
                          div { class: "py-5 border-t border-slate-100 dark:border-slate-900 text-xs text-slate-400 flex flex-wrap items-center justify-between gap-4",
                              span { "© {footer_cfg.footer_copyright()}" }
                              if !legal_links.is_empty() || support_email.is_some() || icp.is_some() {
                                  div { class: "flex flex-wrap items-center gap-4",
                                      for (idx, lnk) in legal_links.iter().enumerate() {
                                          if let Some(href) = lnk.safe_href() {
                                              if href.starts_with('/') && href != "/feed.xml" && href != "/sitemap.xml" {
                                                  Link {
                                                      key: "legal-{idx}",
                                                      to: href.to_string(),
                                                      class: "hover:text-slate-600 dark:hover:text-slate-300 transition-colors",
                                                      "{lnk.label_for(lang())}"
                                                  }
                                              } else {
                                                  a {
                                                      key: "legal-{idx}",
                                                      href: "{href}",
                                                      target: if href.starts_with("http") { "_blank" },
                                                      rel: if href.starts_with("http") { "noopener noreferrer" },
                                                      class: "hover:text-slate-600 dark:hover:text-slate-300 transition-colors",
                                                      "{lnk.label_for(lang())}"
                                                  }
                                              }
                                          }
                                      }
                                      if let Some(email) = support_email {
                                          a {
                                              href: "mailto:{email}",
                                              class: "hover:text-slate-600 dark:hover:text-slate-300 transition-colors",
                                              "{email}"
                                          }
                                      }
                                      if let Some((icp_text, icp_url)) = icp {
                                          a {
                                              href: "{icp_url}",
                                              target: "_blank",
                                              rel: "noopener noreferrer",
                                              class: "hover:text-slate-600 dark:hover:text-slate-300 transition-colors",
                                              "{icp_text}"
                                          }
                                      }
                                  }
                              }
                          }
                      }
                  }
              }
          }
      }
  }
}
