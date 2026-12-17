//! 文档图表与配图统一可缩放查看器（[`ZoomableDiagram`] / [`ZoomableMermaid`]）。
//!
//! 统一复用 [`LightboxModal`] 全屏检视壳：
//! - 滚轮无级缩放（`50%–500%`）、鼠标/触控拖拽平移、双击切换 `180%`、`Esc`/`+`/`-`/`0` 快捷键。
//! - [`ZoomableDiagram`] 同时支持双主题架构图（`.light.*` + `.dark.*`，按各自尺寸预留空间）和单主题文档配图（自动隐藏主题切换按钮）。
//! - [`ZoomableMermaid`] 保留原 `pre.mermaid` 的 `dangerous_inner_html` 渲染与暗色模式自动重绘，
//!   点击后经 `web-sys` 快照已渲染的矢量 `<svg>` 内联展示（完整保留 `<foreignObject>` 中文标签），
//!   自动重写内部 ID 避免与页面原图冲突并解除 `max-width` 束缚。

use app_core::i18n::Language;
use dioxus::prelude::*;

use crate::browser::{on_document_keydown, set_class, snapshot_child_svg, KeyListener};

const MIN_SCALE: f64 = 0.5;
const MAX_SCALE: f64 = 5.0;
const ZOOM_STEP: f64 = 1.25;
const DOUBLE_CLICK_SCALE: f64 = 1.8;
const MERMAID_MODAL_MIN_WIDTH: f64 = 640.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThemeOverride {
  FollowSite,
  Light,
  Dark,
}

impl ThemeOverride {
  fn next(self) -> Self {
    match self {
      Self::FollowSite => Self::Light,
      Self::Light => Self::Dark,
      Self::Dark => Self::FollowSite,
    }
  }

  fn label(self, lang: Language) -> &'static str {
    match self {
      Self::FollowSite => lang.pick("跟随主题", "Auto"),
      Self::Light => lang.pick("浅色图", "Light"),
      Self::Dark => lang.pick("深色图", "Dark"),
    }
  }
}

pub(crate) fn clamp_scale(scale: f64) -> f64 {
  scale.clamp(MIN_SCALE, MAX_SCALE)
}

pub(crate) fn step_zoom(current: f64, zoom_in: bool) -> f64 {
  clamp_scale(if zoom_in { current * ZOOM_STEP } else { current / ZOOM_STEP })
}

/// 兼容原有固定画布的 WebP 封面。SVG 的尺寸来自文档响应。
fn legacy_webp_size(src: &str) -> Option<(u32, u32)> {
  let file = src.split(['?', '#']).next()?.rsplit('/').next()?;
  matches!(file.to_ascii_lowercase().as_str(), "arch.light.webp" | "arch.dark.webp")
    .then_some((1600, 1000))
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
  let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
  for &b in bytes {
    hash ^= u64::from(b);
    hash = hash.wrapping_mul(0x0100_0000_01b3);
  }
  hash
}

fn escape_markup(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  for ch in s.chars() {
    match ch {
      '&' => out.push_str("&amp;"),
      '<' => out.push_str("&lt;"),
      '>' => out.push_str("&gt;"),
      _ => out.push(ch),
    }
  }
  out
}

/// 从 Mermaid 源码首条非注释指令推断图种标题，用于检视层标题与无障碍标签。
pub(crate) fn mermaid_caption(code_text: &str, lang: Language) -> &'static str {
  let header = code_text
    .lines()
    .map(str::trim)
    .find(|line| !line.is_empty() && !line.starts_with("%%"))
    .unwrap_or("");
  let head = header.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
  if head.starts_with("sequencediagram") {
    lang.pick("Mermaid 时序图", "Mermaid sequence diagram")
  } else if head == "flowchart" || head == "graph" {
    lang.pick("Mermaid 流程图", "Mermaid flowchart")
  } else if head.starts_with("statediagram") {
    lang.pick("Mermaid 状态图", "Mermaid state diagram")
  } else if head.starts_with("classdiagram") {
    lang.pick("Mermaid 类图", "Mermaid class diagram")
  } else if head.starts_with("erdiagram") {
    lang.pick("Mermaid 实体关系图", "Mermaid entity relationship diagram")
  } else if head == "gantt" {
    lang.pick("Mermaid 甘特图", "Mermaid Gantt chart")
  } else if head == "mindmap" {
    lang.pick("Mermaid 思维导图", "Mermaid mind map")
  } else if head.starts_with("architecture") {
    lang.pick("Mermaid 架构图", "Mermaid architecture diagram")
  } else if head.starts_with("gitgraph") {
    lang.pick("Mermaid Git 分支图", "Mermaid Git graph")
  } else if head == "timeline" {
    lang.pick("Mermaid 时间线", "Mermaid timeline")
  } else if head == "pie" || head.starts_with("xychart") || head.starts_with("quadrant") {
    lang.pick("Mermaid 数据图表", "Mermaid chart")
  } else {
    lang.pick("Mermaid 图表", "Mermaid diagram")
  }
}

/// 从 `<svg ...>` 开头标签中解析 `viewBox="x y w h"` 的 `(w, h)`。
fn parse_svg_viewbox(open_tag: &str) -> Option<(f64, f64)> {
  let lower = open_tag.to_ascii_lowercase();
  let mut search_from = 0usize;
  while let Some(rel) = lower[search_from..].find("viewbox") {
    let idx = search_from + rel;
    let prev_ok = idx == 0 || open_tag.as_bytes()[idx - 1].is_ascii_whitespace();
    let after = idx + "viewbox".len();
    search_from = after;
    if !prev_ok {
      continue;
    }
    let rest = open_tag[after..].trim_start();
    let Some(rest) = rest.strip_prefix('=') else { continue };
    let rest = rest.trim_start();
    let mut chars = rest.chars();
    let quote = match chars.next() {
      Some(q @ ('"' | '\'')) => q,
      _ => continue,
    };
    let val = chars.as_str().split(quote).next()?;
    let nums: Vec<f64> = val
      .split(|c: char| c.is_ascii_whitespace() || c == ',')
      .filter(|s| !s.is_empty())
      .filter_map(|s| s.parse::<f64>().ok())
      .collect();
    if nums.len() == 4
      && nums[2].is_finite()
      && nums[3].is_finite()
      && nums[2] > 0.0
      && nums[3] > 0.0
    {
      return Some((nums[2], nums[3]));
    }
  }
  None
}

/// 从 `<svg ...>` 开头标签里移除指定属性（仅匹配空白边界后的完整属性名，避免误伤 `stroke-width`）。
fn strip_svg_attr(open_tag: &str, attr_name: &str) -> String {
  let bytes = open_tag.as_bytes();
  let mut out = String::with_capacity(open_tag.len());
  let mut i = 0usize;
  while i < bytes.len() {
    if bytes[i].is_ascii_whitespace() {
      let ws_start = i;
      while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
      }
      let name_start = i;
      while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b':')
      {
        i += 1;
      }
      let name = &open_tag[name_start..i];
      if name.eq_ignore_ascii_case(attr_name) {
        let mut j = i;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
          j += 1;
        }
        if j < bytes.len() && bytes[j] == b'=' {
          j += 1;
          while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
          }
          if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
            let quote = bytes[j];
            j += 1;
            while j < bytes.len() && bytes[j] != quote {
              j += 1;
            }
            if j < bytes.len() {
              j += 1;
            }
          } else {
            while j < bytes.len() && !bytes[j].is_ascii_whitespace() {
              j += 1;
            }
          }
          i = j;
          continue;
        }
      }
      out.push_str(&open_tag[ws_start..i]);
    } else {
      let Some(ch) = open_tag[i..].chars().next() else { break };
      out.push(ch);
      i += ch.len_utf8();
    }
  }
  out
}

/// 将 Mermaid 渲染出的原始 `<svg>` 加工为适合全屏缩放检视层的内联 SVG：
/// 1. 给根 `id` 及所有内部 `#id` / `marker` 引用追加 `-zoom` 后缀，避免与正文原 `<svg>` 冲突；
/// 2. 剥离根标签上的 `style`/`width`/`height` 约束，按 `viewBox` 宽高比赋予自适应全屏基线尺寸。
pub(crate) fn prepare_mermaid_svg_for_lightbox(raw_svg: &str, orig_id: Option<&str>) -> String {
  let deduped = match orig_id.filter(|id| !id.is_empty()) {
    Some(id) => raw_svg.replace(id, &format!("{id}-zoom")),
    None => raw_svg.to_string(),
  };
  let Some(open_end) = deduped.find('>') else {
    return deduped;
  };
  let open_tag = &deduped[..open_end];
  let rest = &deduped[open_end..];
  let viewbox = parse_svg_viewbox(open_tag);
  let cleaned =
    strip_svg_attr(&strip_svg_attr(&strip_svg_attr(open_tag, "style"), "width"), "height");

  let sizing = if let Some((vb_w, vb_h)) = viewbox {
    let target_w = vb_w.max(MERMAID_MODAL_MIN_WIDTH);
    let target_h = target_w * (vb_h / vb_w);
    let aspect = vb_w / vb_h;
    format!(
      r#" width="{target_w:.1}" height="{target_h:.1}" style="width: min({target_w:.1}px, 88vw, calc(76vh * {aspect:.6})); height: auto; aspect-ratio: {vb_w:.3} / {vb_h:.3}; display: block;""#
    )
  } else {
    r#" style="max-width: 88vw; max-height: 76vh; width: auto; height: auto; display: block;""#
      .to_string()
  };

  format!("{cleaned}{sizing}{rest}")
}

fn zoom_hint_badge(label: &str) -> Element {
  rsx! {
    span {
      "aria-hidden": "true",
      class: "pointer-events-none flex items-center justify-end gap-1.5 border-t border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900 px-3 py-2 text-xs font-medium text-slate-600 dark:text-slate-300 group-hover:text-primary group-focus-visible:text-primary",
      svg {
        class: "w-3.5 h-3.5",
        fill: "none",
        stroke: "currentColor",
        view_box: "0 0 24 24",
        path {
          stroke_linecap: "round",
          stroke_linejoin: "round",
          stroke_width: "2",
          d: "M21 21l-4.35-4.35M11 18a7 7 0 100-14 7 7 0 000 14zm0-10v6m-3-3h6",
        }
      }
      "{label}"
    }
  }
}

/// 公共全屏缩放与平移检视层：仅在 `open()` 为 `true` 时挂载，卸载时自动恢复页面滚动并移除键盘监听。
#[component]
fn LightboxModal(
  mut open: Signal<bool>,
  caption: String,
  aria_label: String,
  #[props(default)] toolbar_leading: Option<Element>,
  #[props(default)] toolbar_trailing: Option<Element>,
  children: Element,
) -> Element {
  let lang = crate::widget_language();
  let mut scale = use_signal(|| 1.0_f64);
  let mut tx = use_signal(|| 0.0_f64);
  let mut ty = use_signal(|| 0.0_f64);
  // (pointer_start_x, pointer_start_y, origin_tx, origin_ty)
  let mut drag_origin = use_signal(|| None::<(f64, f64, f64, f64)>);
  let mut drag_moved = use_signal(|| false);
  let mut key_listener = use_signal(|| None::<KeyListener>);

  use_drop(move || {
    set_class(false, "overflow-hidden", false);
  });

  use_effect(move || {
    set_class(false, "overflow-hidden", true);
    key_listener.set(Some(on_document_keydown(move |key, ctrl_or_meta| match key {
      "Escape" => {
        open.set(false);
        drag_origin.set(None);
        true
      }
      "+" | "=" if !ctrl_or_meta => {
        let next = step_zoom(*scale.peek(), true);
        scale.set(next);
        true
      }
      "-" | "_" if !ctrl_or_meta => {
        let next = step_zoom(*scale.peek(), false);
        scale.set(next);
        true
      }
      "0" if !ctrl_or_meta => {
        scale.set(1.0);
        tx.set(0.0);
        ty.set(0.0);
        true
      }
      _ => false,
    })));
  });

  let pct = (scale() * 100.0).round() as i32;

  rsx! {
    div {
      role: "dialog",
      lang: lang.pick("zh-CN", "en"),
      "aria-modal": "true",
      "aria-label": "{aria_label}",
      // 标注工具条使用 z-index 9999。全屏时不让正文操作浮在画布上方。
      class: "fixed inset-0 z-[10000] flex flex-col bg-slate-950/88 backdrop-blur-md select-none",
      onwheel: move |e: WheelEvent| {
        e.prevent_default();
        let dy = e.delta().strip_units().y;
        if dy.abs() > f64::EPSILON {
          let factor = if dy < 0.0 { 1.12 } else { 1.0 / 1.12 };
          scale.set(clamp_scale(scale() * factor));
        }
      },
      // 顶部工具栏
      div {
        class: "flex flex-wrap items-center justify-between gap-2 sm:gap-3 px-2 sm:px-6 py-3 border-b border-white/10 bg-slate-950/70 text-slate-200",
        onclick: move |e| e.stop_propagation(),
        p { class: "min-w-0 w-full sm:w-auto sm:flex-1 truncate text-xs sm:text-sm font-medium text-slate-200",
          "{caption}"
        }
        div { class: "flex w-full sm:w-auto items-center justify-between gap-1 sm:gap-2 text-xs",
          if let Some(leading) = toolbar_leading {
            {leading}
          }
          div { class: "inline-flex items-center rounded-lg border border-white/15 bg-white/5 overflow-hidden",
            button {
              r#type: "button",
              "aria-label": lang.pick("缩小", "Zoom out"),
              class: "px-2.5 py-1.5 hover:bg-white/15 text-slate-200 font-semibold transition-colors",
              onclick: move |_| scale.set(step_zoom(scale(), false)),
              "−"
            }
            button {
              r#type: "button",
              "aria-label": lang.pick("重置缩放比例", "Reset zoom"),
              class: "min-w-[3.5rem] px-2 py-1.5 hover:bg-white/15 text-center font-mono text-slate-100 transition-colors",
              onclick: move |_| {
                scale.set(1.0);
                tx.set(0.0);
                ty.set(0.0);
              },
              "{pct}%"
            }
            button {
              r#type: "button",
              "aria-label": lang.pick("放大", "Zoom in"),
              class: "px-2.5 py-1.5 hover:bg-white/15 text-slate-200 font-semibold transition-colors",
              onclick: move |_| scale.set(step_zoom(scale(), true)),
              "+"
            }
          }
          button {
            r#type: "button",
            class: "hidden sm:inline-flex rounded-lg border border-white/15 bg-white/5 hover:bg-white/15 px-2.5 py-1.5 font-medium text-slate-200 transition-colors",
            onclick: move |_| {
              scale.set(1.0);
              tx.set(0.0);
              ty.set(0.0);
            },
            {lang.pick("重置", "Reset")}
          }
          if let Some(trailing) = toolbar_trailing {
            {trailing}
          }
          button {
            r#type: "button",
            "aria-label": lang.pick("关闭预览", "Close preview"),
            class: "rounded-lg border border-white/15 bg-white/10 hover:bg-white/20 px-2.5 py-1.5 font-semibold text-white transition-colors",
            onclick: move |_| {
              open.set(false);
              drag_origin.set(None);
            },
            "✕"
          }
        }
      }
      // 画布舞台：拖拽平移、双击切换放大、点击空白处关闭
      div {
        class: if drag_origin().is_some() {
          "relative flex-1 overflow-hidden flex items-center justify-center p-4 sm:p-8 cursor-grabbing"
        } else {
          "relative flex-1 overflow-hidden flex items-center justify-center p-4 sm:p-8 cursor-grab"
        },
        style: "touch-action: none;",
        onpointerdown: move |e: PointerEvent| {
          let coords = e.client_coordinates();
          drag_origin.set(Some((coords.x, coords.y, tx(), ty())));
          drag_moved.set(false);
        },
        onpointermove: move |e: PointerEvent| {
          if let Some((sx, sy, ox, oy)) = drag_origin() {
            let coords = e.client_coordinates();
            let dx = coords.x - sx;
            let dy = coords.y - sy;
            if dx.hypot(dy) > 4.0 {
              drag_moved.set(true);
            }
            tx.set(ox + dx);
            ty.set(oy + dy);
          }
        },
        onpointerup: move |_| {
          drag_origin.set(None);
        },
        onpointercancel: move |_| {
          drag_origin.set(None);
        },
        onclick: move |_| {
          if !drag_moved() {
            open.set(false);
          }
        },
        div {
          style: "transform: translate3d({tx():.1}px, {ty():.1}px, 0) scale({scale():.3}); transform-origin: center center;",
          class: if drag_origin().is_some() {
            ""
          } else {
            "transition-transform duration-75 ease-out"
          },
          onclick: move |e| e.stop_propagation(),
          ondoubleclick: move |e| {
            e.stop_propagation();
            if (scale() - 1.0).abs() < 0.05 {
              scale.set(DOUBLE_CLICK_SCALE);
            } else {
              scale.set(1.0);
              tx.set(0.0);
              ty.set(0.0);
            }
          },
          {children}
        }
      }
      // 底部操作提示
      div {
        class: "pointer-events-none pb-3 text-center text-[11px] text-slate-400",
        {lang.pick("滚轮缩放 · 拖拽平移 · 双击切换 180% · 按 Esc 关闭", "Scroll to zoom · Drag to pan · Double-click to toggle 180% · Press Esc to close")}
      }
    }
  }
}

/// 可缩放图片查看器：传入 `dark_src` 时为双主题架构图模式，省略或为空时为单主题文档配图模式。
#[component]
pub fn ZoomableDiagram(
  light_src: String,
  #[props(into, default)] dark_src: Option<String>,
  #[props(default)] light_size: Option<(u32, u32)>,
  #[props(default)] dark_size: Option<(u32, u32)>,
  alt: String,
  title: String,
  #[props(default)] eager: bool,
) -> Element {
  let mut open = use_signal(|| false);
  let lang = crate::widget_language();
  let mut theme_mode = use_signal(|| ThemeOverride::FollowSite);

  let dark_src = dark_src.filter(|s| !s.is_empty());
  let is_dual = dark_src.is_some();

  let mut open_viewer = move || {
    theme_mode.set(ThemeOverride::FollowSite);
    open.set(true);
  };

  let light_size = light_size.or_else(|| legacy_webp_size(&light_src));
  let dark_size = dark_size.or_else(|| dark_src.as_deref().and_then(legacy_webp_size));
  let loading_attr = if eager { "eager" } else { "lazy" };
  let action = if is_dual {
    lang.pick("放大查看架构图", "Enlarge diagram")
  } else {
    lang.pick("放大查看图片", "Enlarge image")
  };
  let aria_open = if alt.is_empty() {
    action.to_string()
  } else {
    format!("{action}{}{alt}", lang.pick("：", " — "))
  };
  let caption = if !title.is_empty() { title.clone() } else { alt.clone() };
  let card_class = if is_dual {
    "group relative rounded-2xl overflow-hidden shadow-xl border border-slate-200 dark:border-slate-800 bg-slate-50/40 dark:bg-slate-900/40 cursor-zoom-in focus:outline-none focus-visible:ring-2 focus-visible:ring-primary"
  } else {
    "group relative w-fit max-w-full mx-auto rounded-2xl overflow-hidden shadow-xl border border-slate-200 dark:border-slate-800 bg-slate-50/40 dark:bg-slate-900/40 cursor-zoom-in focus:outline-none focus-visible:ring-2 focus-visible:ring-primary"
  };

  let toolbar_leading = is_dual.then(|| {
    rsx! {
      button {
        r#type: "button",
        class: "rounded-lg border border-white/15 bg-white/5 hover:bg-white/15 px-2.5 py-1.5 font-medium text-slate-200 transition-colors",
        onclick: move |_| theme_mode.set(theme_mode().next()),
        "{theme_mode().label(lang)}"
      }
    }
  });

  let toolbar_trailing = Some(match (dark_src.as_deref(), theme_mode()) {
    (Some(dark), ThemeOverride::FollowSite) => rsx! {
      a {
        href: "{light_src}",
        target: "_blank",
        rel: "noopener",
        class: "dark:hidden rounded-lg border border-white/15 bg-white/5 hover:bg-white/15 px-2.5 py-1.5 font-medium text-slate-200 no-underline transition-colors",
        {lang.pick("原图 ↗", "Original ↗")}
      }
      a {
        href: "{dark}",
        target: "_blank",
        rel: "noopener",
        class: "hidden dark:inline-flex rounded-lg border border-white/15 bg-white/5 hover:bg-white/15 px-2.5 py-1.5 font-medium text-slate-200 no-underline transition-colors",
        {lang.pick("原图 ↗", "Original ↗")}
      }
    },
    (Some(dark), ThemeOverride::Dark) => rsx! {
      a {
        href: "{dark}",
        target: "_blank",
        rel: "noopener",
        class: "rounded-lg border border-white/15 bg-white/5 hover:bg-white/15 px-2.5 py-1.5 font-medium text-slate-200 no-underline transition-colors",
        {lang.pick("原图 ↗", "Original ↗")}
      }
    },
    _ => rsx! {
      a {
        href: "{light_src}",
        target: "_blank",
        rel: "noopener",
        class: "rounded-lg border border-white/15 bg-white/5 hover:bg-white/15 px-2.5 py-1.5 font-medium text-slate-200 no-underline transition-colors",
        {lang.pick("原图 ↗", "Original ↗")}
      }
    },
  });

  rsx! {
    figure { class: "not-prose my-8", lang: lang.pick("zh-CN", "en"),
      div {
        role: "button",
        tabindex: "0",
        "aria-label": "{aria_open}",
        class: "{card_class}",
        onclick: move |_| open_viewer(),
        onkeydown: move |e: KeyboardEvent| {
          let k = e.key();
          if k == Key::Enter || k == Key::Character(" ".to_string()) {
            e.prevent_default();
            open_viewer();
          }
        },
        if let Some(dark) = dark_src.as_deref() {
          img {
            src: "{light_src}",
            alt: "{alt}",
            width: if let Some((w, _)) = light_size { "{w}" },
            height: if let Some((_, h)) = light_size { "{h}" },
            loading: "{loading_attr}",
            fetchpriority: if eager { "high" },
            decoding: "async",
            class: "dark:hidden w-full h-auto block mx-auto select-none",
          }
          img {
            src: "{dark}",
            alt: "{alt}",
            width: if let Some((w, _)) = dark_size { "{w}" },
            height: if let Some((_, h)) = dark_size { "{h}" },
            loading: "{loading_attr}",
            fetchpriority: if eager { "high" },
            decoding: "async",
            class: "hidden dark:block w-full h-auto block mx-auto select-none",
          }
        } else {
          img {
            src: "{light_src}",
            alt: "{alt}",
            loading: "{loading_attr}",
            decoding: "async",
            class: "max-w-full h-auto block mx-auto select-none",
          }
        }
        {zoom_hint_badge(lang.pick("放大检视", "Zoom in"))}
      }
      if !title.is_empty() {
        figcaption { class: "text-center text-sm text-slate-500 dark:text-slate-400 mt-3 italic",
          "{title}"
        }
      }

      if open() {
        LightboxModal {
          open,
          caption,
          aria_label: aria_open.clone(),
          toolbar_leading,
          toolbar_trailing,
          match (dark_src.as_deref(), theme_mode()) {
            (Some(dark), ThemeOverride::FollowSite) => rsx! {
              img {
                src: "{light_src}",
                alt: "{alt}",
                draggable: "false",
                class: "dark:hidden max-w-[92vw] max-h-[82vh] w-auto h-auto rounded-xl shadow-2xl pointer-events-none select-none",
              }
              img {
                src: "{dark}",
                alt: "{alt}",
                draggable: "false",
                class: "hidden dark:block max-w-[92vw] max-h-[82vh] w-auto h-auto rounded-xl shadow-2xl pointer-events-none select-none",
              }
            },
            (Some(dark), ThemeOverride::Dark) => rsx! {
              img {
                src: "{dark}",
                alt: "{alt}",
                draggable: "false",
                class: "max-w-[92vw] max-h-[82vh] w-auto h-auto rounded-xl shadow-2xl pointer-events-none select-none",
              }
            },
            _ => rsx! {
              img {
                src: "{light_src}",
                alt: "{alt}",
                draggable: "false",
                class: "max-w-[92vw] max-h-[82vh] w-auto h-auto rounded-xl shadow-2xl pointer-events-none select-none",
              }
            },
          }
        }
      }
    }
  }
}

fn try_open_mermaid_viewer(
  pre_id: &str,
  mut svg_snapshot: Signal<Option<String>>,
  mut open: Signal<bool>,
) {
  if let Some((raw_svg, orig_id)) = snapshot_child_svg(pre_id) {
    let prepared = prepare_mermaid_svg_for_lightbox(&raw_svg, orig_id.as_deref());
    svg_snapshot.set(Some(prepared));
    open.set(true);
  }
}

/// 可缩放 Mermaid 图表卡片：正文内保留原生 `pre.mermaid` 渐进渲染与暗色重绘，
/// 点击后以矢量 `<svg>` 形式弹出全屏无级缩放与拖拽平移检视层。
#[component]
pub fn ZoomableMermaid(code_text: String, #[props(default)] block_id: Option<String>) -> Element {
  let open = use_signal(|| false);
  let lang = crate::widget_language();
  let svg_snapshot = use_signal(|| None::<String>);

  let bid = block_id.unwrap_or_default();
  let has_bid = !bid.is_empty();
  let pre_id = if has_bid {
    format!("mermaid-pre-{bid}")
  } else {
    format!("mermaid-pre-{:016x}", fnv1a_64(code_text.as_bytes()))
  };
  let caption = mermaid_caption(&code_text, lang);
  let aria_open = format!("{}{caption}", lang.pick("放大查看", "Enlarge "));
  let escaped_src = escape_markup(&code_text);

  let pre_id_click = pre_id.clone();
  let pre_id_key = pre_id.clone();

  rsx! {
    div {
      id: if has_bid { "{bid}" },
      "data-block-id": if has_bid { "{bid}" },
      class: "not-prose my-6",
      lang: lang.pick("zh-CN", "en"),
      div {
        role: "button",
        tabindex: "0",
        "aria-label": "{aria_open}",
        class: "group relative rounded-2xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900 cursor-zoom-in focus:outline-none focus-visible:ring-2 focus-visible:ring-primary transition-colors hover:border-slate-300 dark:hover:border-slate-700",
        onclick: move |_| try_open_mermaid_viewer(&pre_id_click, svg_snapshot, open),
        onkeydown: move |e: KeyboardEvent| {
          let k = e.key();
          if k == Key::Enter || k == Key::Character(" ".to_string()) {
            e.prevent_default();
            try_open_mermaid_viewer(&pre_id_key, svg_snapshot, open);
          }
        },
        div { class: "overflow-x-auto p-6",
          // 内容走 dangerous_inner_html：mermaid / Prism 会改写块内节点，Dioxus 不能跟踪
          // 这些子节点，否则 hydration 找不到自己的标记而崩掉（之后整页的事件都失效）。
          // mermaid 给 svg 的是 width="100%" 加 max-width：pre 要占满整行，svg 才按自身宽度显示，
          // 否则 flex 里的 pre 收缩到内容宽度，与 svg 的 100% 互相依赖，图被压得很小。
          pre {
            id: "{pre_id}",
            lang: crate::article_language(),
            class: "mermaid w-full [&>svg]:mx-auto",
            dangerous_inner_html: "{escaped_src}",
          }
        }
        {zoom_hint_badge(lang.pick("放大检视", "Zoom in"))}
      }

      if open() {
        if let Some(svg_html) = svg_snapshot() {
          LightboxModal {
            open,
            caption: caption.to_string(),
            aria_label: aria_open.clone(),
            div {
              class: "rounded-2xl bg-white dark:bg-slate-900 border border-slate-200/80 dark:border-slate-700/80 shadow-2xl p-5 sm:p-8 pointer-events-none select-none",
              lang: crate::article_language(),
              dangerous_inner_html: "{svg_html}",
            }
          }
        }
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn viewer_and_code_actions_follow_the_language_context() {
    #[component]
    fn Example(language: Language) -> Element {
      use_context_provider(|| Signal::new(language));
      use_context_provider(|| Language::Zh);
      let open = use_signal(|| true);
      let content = "![Plan](/plan.light.svg)\n\n![Photo](/photo.png)\n\n```mermaid\nsequenceDiagram\n  A->>B: ping\n```\n\n:::code-tabs\n```rust\nlet x = 1;\n```\n```js\nlet x = 2;\n```\n:::\n";
      rsx! {
        crate::Markdown { content, blog_id: "example" }
        crate::OnThisPage {
          title: "Contents",
          entries: crate::heading_outline("## 一\n## 二\n## 三\n"),
        }
        LightboxModal { open, caption: "Plan", aria_label: "Plan", "Example" }
      }
    }
    let en = dioxus_ssr::render_element(rsx! { Example { language: Language::En } });
    let zh = dioxus_ssr::render_element(rsx! { Example { language: Language::Zh } });
    for part in ["<ul", "<pre", "<nav", "<figure", "<div role=\"dialog\""] {
      let start = en.find(part).expect("widget not rendered");
      let tag = en[start..].split('>').next().unwrap();
      let language = if matches!(part, "<ul" | "<pre") { "zh-CN" } else { "en" };
      assert!(tag.contains(&format!(r#"lang="{language}""#)), "{tag}");
    }
    for (english, chinese) in [
      ("Compare code", "代码对比"),
      ("Copy", "复制"),
      ("Enlarge diagram", "放大查看架构图"),
      ("Enlarge image", "放大查看图片"),
      ("Enlarge Mermaid sequence diagram", "放大查看Mermaid 时序图"),
      ("Zoom out", "缩小"),
      ("Zoom in", "放大"),
      ("Reset zoom", "重置缩放比例"),
      ("Close preview", "关闭预览"),
      ("Press Esc to close", "按 Esc 关闭"),
    ] {
      assert!(en.contains(english) && !en.contains(chinese), "expected {english} in English");
      assert!(zh.contains(chinese) && !zh.contains(english), "expected {chinese} in Chinese");
    }
    for html in [en, zh] {
      assert!(html.contains("sequenceDiagram") && html.contains("ping"));
      assert!(html.contains("Plan") && html.contains("Photo"));
    }
  }

  #[test]
  fn only_legacy_webp_covers_have_a_fixed_fallback() {
    assert_eq!(legacy_webp_size("/docs-files/guide/arch.light.svg"), None);
    assert_eq!(legacy_webp_size("/docs-files/guide/arch.light.webp?v=1"), Some((1600, 1000)));
    assert_eq!(legacy_webp_size("/docs-files/guide/arch.dark.webp#v"), Some((1600, 1000)));
    assert_eq!(legacy_webp_size("/docs-files/guide/bench.light.webp"), None);
  }

  #[test]
  fn step_zoom_clamps_within_bounds() {
    assert_eq!(clamp_scale(0.1), MIN_SCALE);
    assert_eq!(clamp_scale(9.0), MAX_SCALE);
    let z_in = step_zoom(1.0, true);
    assert!((z_in - 1.25).abs() < 1e-6);
    let z_out = step_zoom(z_in, false);
    assert!((z_out - 1.0).abs() < 1e-6);
  }

  #[test]
  fn mermaid_caption_detects_common_diagram_kinds() {
    assert_eq!(mermaid_caption("flowchart LR\n  A --> B", Language::Zh), "Mermaid 流程图");
    assert_eq!(
      mermaid_caption("%% comment\nsequenceDiagram\n  A->>B: hi", Language::Zh),
      "Mermaid 时序图"
    );
    assert_eq!(mermaid_caption("stateDiagram-v2\n  [*] --> S1", Language::Zh), "Mermaid 状态图");
    assert_eq!(mermaid_caption("architecture-beta\n  service api", Language::Zh), "Mermaid 架构图");
    assert_eq!(mermaid_caption("unknownDiagram\n  foo", Language::Zh), "Mermaid 图表");
  }

  #[test]
  fn prepare_mermaid_svg_dedups_ids_and_unconstrains_sizing() {
    let raw = r#"<svg id="mermaid-42" width="100%" style="max-width: 1200px; min-width: 560px;" stroke-width="2" viewBox="0 0 1400 420" xmlns="http://www.w3.org/2000/svg"><style>#mermaid-42 .node{fill:#fff;}</style><g><marker id="mermaid-42_point"></marker><path marker-end="url(#mermaid-42_point)" /></g></svg>"#;
    let prepared = prepare_mermaid_svg_for_lightbox(raw, Some("mermaid-42"));
    assert!(prepared.contains(r#"id="mermaid-42-zoom""#), "{prepared}");
    assert!(prepared.contains("#mermaid-42-zoom .node"), "{prepared}");
    assert!(prepared.contains(r#"id="mermaid-42-zoom_point""#), "{prepared}");
    assert!(prepared.contains(r#"url(#mermaid-42-zoom_point)"#), "{prepared}");
    assert!(prepared.contains(r#"stroke-width="2""#), "must keep stroke-width: {prepared}");
    assert!(!prepared.contains("max-width: 1200px"), "{prepared}");
    assert!(!prepared.contains("min-width: 560px"), "{prepared}");
    assert!(prepared.contains(r#"width="1400.0" height="420.0""#), "{prepared}");
    assert!(prepared.contains("width: min(1400.0px, 88vw, calc(76vh * 3.333333))"), "{prepared}");
  }

  #[test]
  fn prepare_mermaid_svg_scales_small_diagrams_to_readable_floor() {
    let raw = r#"<svg id="m1" viewBox="0 0 320 160"><rect width="320" height="160"/></svg>"#;
    let prepared = prepare_mermaid_svg_for_lightbox(raw, Some("m1"));
    assert!(prepared.contains(r#"width="640.0" height="320.0""#), "{prepared}");
    assert!(prepared.contains("aspect-ratio: 320.000 / 160.000"), "{prepared}");
  }
}
