//! 阅读页外壳与导航树（T3，设计见 docs/READING_LAYOUT_SPEC.md）：文档页与课节页共用。
//! 左侧是跨页导航：手机（<768px）收进抽屉；桌面端按视口宽度自动展开或收起
//! （普通阅读页 <1024px 自动折叠，含配套代码的宽屏工作台 <1536px 自动折叠），
//! 并支持用户随时手动切换，且当浏览器窗口收窄跨过断点时自动收起。

use dioxus::prelude::*;
use dioxus_shadcn::{Sidebar, SidebarProvider, Tree};

use crate::browser::{match_media, on_media_query_change, MediaQueryListener};

/// 桌面是 sticky 侧栏（`md:` 前缀只作用于桌面形态，抽屉形态由组件库定位）。
/// 抽屉要等 hydration 后才知道屏幕宽度，在那之前组件按桌面渲染：手机上先藏起来，
/// 免得一列侧栏挤在正文旁边（`data-mobile` 在抽屉形态下为 true）。
const SIDEBAR_CLASS: &str = "reading-sidebar shrink-0 md:sticky md:top-14 md:h-[calc(100vh-3.5rem)] overflow-y-auto overflow-x-hidden bg-white dark:bg-slate-950 border-slate-200 dark:border-slate-800 pt-6 pb-12 px-3 max-md:data-[mobile=false]:hidden";

const DESKTOP_MEDIA_QUERY: &str = "(min-width: 768px)";
const NORMAL_AUTO_OPEN_QUERY: &str = "(min-width: 1024px)";
const WIDE_AUTO_OPEN_QUERY: &str = "(min-width: 1536px)";
const WIDE_DOCK_MEDIA_QUERY: &str = "(min-width: 1280px)";

/// 桌面端左侧大纲的显隐偏好：`Auto` 跟随视口断点，`Open`/`Closed` 为用户手动覆盖。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarPref {
  Auto,
  Open,
  Closed,
}

impl SidebarPref {
  pub fn as_attr(self) -> &'static str {
    match self {
      Self::Auto => "auto",
      Self::Open => "open",
      Self::Closed => "closed",
    }
  }
}

/// 纯函数：在当前偏好与视口是否满足自动展开阈值下，桌面侧栏是否可见。
pub fn desktop_sidebar_visible(pref: SidebarPref, viewport_wide: bool) -> bool {
  match pref {
    SidebarPref::Auto => viewport_wide,
    SidebarPref::Open => true,
    SidebarPref::Closed => false,
  }
}

/// 纯函数：用户点击桌面侧栏开关后的下一个偏好。
pub fn next_pref_on_toggle(pref: SidebarPref, viewport_wide: bool) -> SidebarPref {
  if desktop_sidebar_visible(pref, viewport_wide) {
    SidebarPref::Closed
  } else {
    SidebarPref::Open
  }
}

/// 纯函数：浏览器宽度跨过断点后的偏好同步。
/// 收窄跨过阈值（`now_wide == false`）时强制回归 `Auto`（自动收起），
/// 即使此前手动展开过；拉宽跨过阈值时保留显式 `Closed` 偏好，其余回归 `Auto`。
pub fn next_pref_on_viewport_change(pref: SidebarPref, now_wide: bool) -> SidebarPref {
  if !now_wide {
    SidebarPref::Auto
  } else if pref == SidebarPref::Closed {
    SidebarPref::Closed
  } else {
    SidebarPref::Auto
  }
}

/// 阅读页外壳向子页面提供的响应式控制上下文（切换宽屏模式与大纲抽屉/侧栏）。
#[derive(Clone, Copy)]
pub struct ReadingWorkspaceControl {
  wide_mode: Signal<bool>,
  nav_pref: Signal<SidebarPref>,
  viewport_wide: Signal<bool>,
  mobile_open: Signal<bool>,
}

impl ReadingWorkspaceControl {
  /// 子页面（如含配套源码的课节页）声明当前是否处于宽屏双栏工作台模式。
  pub fn set_wide_mode(&mut self, wide: bool) {
    if *self.wide_mode.peek() != wide {
      self.wide_mode.set(wide);
      // 切入或退出宽屏工作台时回归自动响应，避免旧页面的手动展开状态挤压新布局。
      if *self.nav_pref.peek() == SidebarPref::Open && wide {
        self.nav_pref.set(SidebarPref::Auto);
      }
    }
  }

  /// 当前桌面侧栏是否处于展开状态（供按钮文案与 `aria-expanded` 使用）。
  pub fn is_desktop_open(&self) -> bool {
    desktop_sidebar_visible((self.nav_pref)(), (self.viewport_wide)())
  }

  /// 切换导航大纲：手机端打开/关闭抽屉，桌面端切换侧栏展开/收起。
  pub fn toggle_nav(&mut self) {
    let is_desktop = match_media(DESKTOP_MEDIA_QUERY);
    if !is_desktop {
      let next = !(self.mobile_open)();
      self.mobile_open.set(next);
      return;
    }
    let query = if (self.wide_mode)() { WIDE_AUTO_OPEN_QUERY } else { NORMAL_AUTO_OPEN_QUERY };
    let wide_now = match_media(query);
    self.viewport_wide.set(wide_now);
    let next = next_pref_on_toggle((self.nav_pref)(), wide_now);
    self.nav_pref.set(next);
  }
}

/// 读取最近一层 [`ReadingLayout`] 提供的控制上下文。
pub fn use_reading_workspace() -> Option<ReadingWorkspaceControl> {
  try_consume_context::<ReadingWorkspaceControl>()
}

/// 统一的左侧导航开关按钮（手机开抽屉、桌面切换大纲收起/展开，带无障碍状态）。
#[component]
pub fn ReadingNavToggle(
  label: String,
  #[props(default)] collapse_label: String,
  #[props(default)] class: String,
) -> Element {
  let Some(mut ctrl) = use_reading_workspace() else {
    return VNode::empty();
  };
  let open = ctrl.is_desktop_open();
  let lang = crate::widget_language();
  let close_text = if collapse_label.is_empty() {
    lang.pick("收起目录", "Hide outline").to_string()
  } else {
    collapse_label
  };
  let title_text = if open { close_text.clone() } else { label.clone() };
  let extra_cls = if class.is_empty() {
    "inline-flex items-center gap-1.5 h-8 rounded-lg border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900 px-2.5 text-xs font-medium text-slate-700 dark:text-slate-200 hover:border-primary/60 hover:text-primary transition-colors cursor-pointer shrink-0".to_string()
  } else {
    class
  };
  rsx! {
      button {
          r#type: "button",
          class: "{extra_cls}",
          title: "{title_text}",
          "aria-label": "{title_text}",
          "aria-expanded": open.to_string(),
          onclick: move |_| ctrl.toggle_nav(),
          svg {
              class: "w-4 h-4 shrink-0",
              fill: "none",
              stroke: "currentColor",
              view_box: "0 0 24 24",
              "aria-hidden": "true",
              rect { x: "3", y: "4", width: "18", height: "16", rx: "2", stroke_width: "1.8" }
              line { x1: "9", y1: "4", x2: "9", y2: "20", stroke_width: "1.8" }
          }
          span { class: "max-sm:hidden",
              if open { "{close_text}" } else { "{label}" }
          }
          span { class: "sm:hidden", "{label}" }
      }
  }
}

/// 阅读页：左侧 `nav` + 正文 `children`。`path` 变化（换页）时关上手机/窄屏浮层抽屉；
/// `nav_label` 是抽屉按钮文字与侧栏名称，由调用方按语言传入。
/// 当调用方（如课节页）自己把 [`ReadingNavToggle`] 整合进顶部工具栏时，传 `custom_nav_trigger: true`。
#[component]
pub fn ReadingLayout(
  path: String,
  nav_label: String,
  #[props(default = false)] custom_nav_trigger: bool,
  nav: Element,
  children: Element,
) -> Element {
  let mut mobile_open = use_signal(|| false);
  let wide_mode = use_signal(|| false);
  let mut nav_pref = use_signal(|| SidebarPref::Auto);
  // 初始值在 SSR 与首帧水合保持一致（false），水合后由 matchMedia 立即同步。
  let mut viewport_wide = use_signal(|| false);
  let mut mq_listener = use_signal(|| None::<MediaQueryListener>);

  let ctrl = ReadingWorkspaceControl { wide_mode, nav_pref, viewport_wide, mobile_open };
  use_context_provider(|| ctrl);

  // 路由换页：收起手机抽屉；窄屏宽工作台手动浮出的侧栏也自动收起。
  use_effect(use_reactive!(|path| {
    let _ = path;
    mobile_open.set(false);
    if *wide_mode.peek()
      && *nav_pref.peek() == SidebarPref::Open
      && !match_media(WIDE_DOCK_MEDIA_QUERY)
    {
      nav_pref.set(SidebarPref::Auto);
    }
  }));

  // 随视口断点监听缩放：浏览器收窄跨过阈值自动收起侧栏，拉宽自动恢复。
  use_effect(move || {
    let is_wide = wide_mode();
    let query = if is_wide { WIDE_AUTO_OPEN_QUERY } else { NORMAL_AUTO_OPEN_QUERY };
    let matches = match_media(query);
    viewport_wide.set(matches);
    let listener = on_media_query_change(query, move |now_wide| {
      viewport_wide.set(now_wide);
      let current = *nav_pref.peek();
      let next = next_pref_on_viewport_change(current, now_wide);
      if next != current {
        nav_pref.set(next);
      }
    });
    mq_listener.set(Some(listener));
  });

  let show_overlay_backdrop = nav_pref() == SidebarPref::Open && wide_mode() && !viewport_wide();

  rsx! {
      SidebarProvider {
          off_canvas: true,
          mobile_open: Some(mobile_open()),
          on_mobile_open_change: move |open| mobile_open.set(open),
          div {
              class: "reading-shell mx-auto flex relative",
              "data-nav-pref": nav_pref().as_attr(),
              if show_overlay_backdrop {
                  div {
                      class: "hidden md:block xl:hidden fixed inset-0 top-14 z-30 bg-black/25 backdrop-blur-[1px]",
                      "aria-hidden": "true",
                      onclick: move |_| nav_pref.set(SidebarPref::Auto),
                  }
              }
              Sidebar { "aria-label": "{nav_label}", class: SIDEBAR_CLASS, {nav} }
              div { class: "reading-main flex-1 min-w-0 px-4 sm:px-6 lg:px-8 xl:px-10 py-6 sm:py-8",
                  if !custom_nav_trigger {
                      div { class: "mb-5 flex items-center",
                          ReadingNavToggle { label: nav_label.clone() }
                      }
                  }
                  {children}
              }
          }
      }
  }
}

/// 由路由驱动的导航树：`active` 是当前页的项（选中），`expand` 是要展开的项（当前页的祖先）。
/// 换页时补进新的 `expand`，用户手动展开 / 折叠的保留。
///
/// 项的 `value` 约定：页面用它的站内路径（以 `/` 开头），只是分组的用别的值。键盘 Enter /
/// 点行的空白处只会「选中」，这里把选中页面变成导航；点的是行里的 `Link` 时路由已经切过去，
/// 与当前地址相同就不再 push，免得历史记录里多一条。
#[component]
pub fn NavTree(label: String, active: String, expand: Vec<String>, children: Element) -> Element {
  let mut expanded = use_signal(|| expand.clone());
  use_effect(use_reactive!(|expand| {
    let missing: Vec<String> =
      expand.into_iter().filter(|v| !expanded.peek().contains(v)).collect();
    if !missing.is_empty() {
      expanded.write().extend(missing);
    }
  }));
  rsx! {
      Tree {
          "aria-label": "{label}",
          class: "min-w-0",
          expanded: Some(expanded()),
          on_expanded_change: move |v| expanded.set(v),
          selected: Some(active.clone()),
          on_selected_change: move |value: String| {
              if value.starts_with('/') && router().full_route_string() != value {
                  navigator().push(value);
              }
          },
          {children}
      }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn toggle_flips_effective_visibility_from_auto() {
    assert_eq!(next_pref_on_toggle(SidebarPref::Auto, true), SidebarPref::Closed);
    assert_eq!(next_pref_on_toggle(SidebarPref::Auto, false), SidebarPref::Open);
    assert_eq!(next_pref_on_toggle(SidebarPref::Open, false), SidebarPref::Closed);
    assert_eq!(next_pref_on_toggle(SidebarPref::Closed, true), SidebarPref::Open);
  }

  #[test]
  fn narrowing_viewport_auto_collapses_manual_open_sidebar() {
    assert_eq!(next_pref_on_viewport_change(SidebarPref::Open, false), SidebarPref::Auto);
    assert_eq!(next_pref_on_viewport_change(SidebarPref::Auto, false), SidebarPref::Auto);
    assert!(!desktop_sidebar_visible(SidebarPref::Auto, false));
  }

  #[test]
  fn widening_viewport_reexpands_auto_but_respects_manual_close() {
    assert_eq!(next_pref_on_viewport_change(SidebarPref::Auto, true), SidebarPref::Auto);
    assert!(desktop_sidebar_visible(SidebarPref::Auto, true));
    assert_eq!(next_pref_on_viewport_change(SidebarPref::Closed, true), SidebarPref::Closed);
    assert!(!desktop_sidebar_visible(SidebarPref::Closed, true));
    assert_eq!(next_pref_on_viewport_change(SidebarPref::Open, true), SidebarPref::Auto);
  }
}
