use std::cmp::Reverse;
use std::collections::HashMap;

use crate::server::{
  audio_mime_for_url, format_iso8601_duration, get_episode_by_id, list_episodes, Episode,
};
use app_core::i18n::{t, Language};
use dioxus::prelude::try_use_context;
use dioxus::prelude::*;
use dioxus::router::Link;
use dioxus_shadcn::{
  badge_class, card_class, Alert, AlertDescription, AlertVariant, BadgeVariant, Button, ButtonSize,
  ButtonVariant, Dialog, DialogClose, DialogContent, DialogDescription, DialogOverlay, DialogTitle,
  DialogTrigger, DismissBehavior, Empty, EmptyDescription, Spinner, SpinnerSize,
};

const PAGE_SIZE: usize = 8;
/// Collapse secondary topic tags beyond this threshold to prevent filter bloat.
const TAG_COLLAPSE_LIMIT: usize = 8;
/// Maximum number of secondary topic tags previewed per item in the episode list.
const LIST_TAG_PREVIEW_LIMIT: usize = 2;

/// Static literal Tailwind classes for a muted semantic category palette.
/// Every class is written verbatim so Tailwind CSS v4 static scanning always preserves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CategoryTone {
  badge: &'static str,
  active: &'static str,
  dot: &'static str,
}

const CATEGORY_PALETTE: &[CategoryTone] = &[
  CategoryTone {
    badge: "bg-sky-50 text-sky-700 border-sky-200/80 hover:border-sky-300 dark:bg-sky-950/50 dark:text-sky-300 dark:border-sky-800/70 dark:hover:border-sky-700",
    active: "bg-sky-700 text-white border-sky-700 dark:bg-sky-400 dark:text-slate-950 dark:border-sky-400",
    dot: "bg-sky-500 dark:bg-sky-400",
  },
  CategoryTone {
    badge: "bg-violet-50 text-violet-700 border-violet-200/80 hover:border-violet-300 dark:bg-violet-950/50 dark:text-violet-300 dark:border-violet-800/70 dark:hover:border-violet-700",
    active: "bg-violet-700 text-white border-violet-700 dark:bg-violet-400 dark:text-slate-950 dark:border-violet-400",
    dot: "bg-violet-500 dark:bg-violet-400",
  },
  CategoryTone {
    badge: "bg-emerald-50 text-emerald-700 border-emerald-200/80 hover:border-emerald-300 dark:bg-emerald-950/50 dark:text-emerald-300 dark:border-emerald-800/70 dark:hover:border-emerald-700",
    active: "bg-emerald-700 text-white border-emerald-700 dark:bg-emerald-400 dark:text-slate-950 dark:border-emerald-400",
    dot: "bg-emerald-500 dark:bg-emerald-400",
  },
  CategoryTone {
    badge: "bg-amber-50 text-amber-800 border-amber-200/80 hover:border-amber-300 dark:bg-amber-950/50 dark:text-amber-300 dark:border-amber-800/70 dark:hover:border-amber-700",
    active: "bg-amber-700 text-white border-amber-700 dark:bg-amber-400 dark:text-slate-950 dark:border-amber-400",
    dot: "bg-amber-500 dark:bg-amber-400",
  },
  CategoryTone {
    badge: "bg-rose-50 text-rose-700 border-rose-200/80 hover:border-rose-300 dark:bg-rose-950/50 dark:text-rose-300 dark:border-rose-800/70 dark:hover:border-rose-700",
    active: "bg-rose-700 text-white border-rose-700 dark:bg-rose-400 dark:text-slate-950 dark:border-rose-400",
    dot: "bg-rose-500 dark:bg-rose-400",
  },
  CategoryTone {
    badge: "bg-teal-50 text-teal-700 border-teal-200/80 hover:border-teal-300 dark:bg-teal-950/50 dark:text-teal-300 dark:border-teal-800/70 dark:hover:border-teal-700",
    active: "bg-teal-700 text-white border-teal-700 dark:bg-teal-400 dark:text-slate-950 dark:border-teal-400",
    dot: "bg-teal-500 dark:bg-teal-400",
  },
  CategoryTone {
    badge: "bg-indigo-50 text-indigo-700 border-indigo-200/80 hover:border-indigo-300 dark:bg-indigo-950/50 dark:text-indigo-300 dark:border-indigo-800/70 dark:hover:border-indigo-700",
    active: "bg-indigo-700 text-white border-indigo-700 dark:bg-indigo-400 dark:text-slate-950 dark:border-indigo-400",
    dot: "bg-indigo-500 dark:bg-indigo-400",
  },
  CategoryTone {
    badge: "bg-orange-50 text-orange-800 border-orange-200/80 hover:border-orange-300 dark:bg-orange-950/50 dark:text-orange-300 dark:border-orange-800/70 dark:hover:border-orange-700",
    active: "bg-orange-700 text-white border-orange-700 dark:bg-orange-400 dark:text-slate-950 dark:border-orange-400",
    dot: "bg-orange-500 dark:bg-orange-400",
  },
];

/// Pure deterministic FNV-1a 64-bit hash (fixed seed across SSR, WASM, and restarts).
fn fnv1a_64(bytes: &[u8]) -> u64 {
  let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
  for &b in bytes {
    hash ^= u64::from(b);
    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
  }
  hash
}

/// Deterministically map any top-level category name (including future dynamic ones)
/// to a muted light/dark semantic palette entry with zero maintenance.
fn category_tone(name: &str) -> &'static CategoryTone {
  let normalized = name.trim().to_lowercase();
  let idx = (fnv1a_64(normalized.as_bytes()) as usize) % CATEGORY_PALETTE.len();
  &CATEGORY_PALETTE[idx]
}

fn category_filter_chip_class(category: &str, active: bool) -> String {
  let tone = category_tone(category);
  let state = if active { tone.active } else { tone.badge };
  format!(
    "inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-medium transition-colors cursor-pointer {state}"
  )
}

fn category_pill_class(category: &str) -> String {
  let tone = category_tone(category);
  format!(
    "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs font-medium transition-colors {}",
    tone.badge
  )
}

/// Secondary topic tag chip: primary solid when selected, neutral outline otherwise.
fn tag_chip_class(active: bool) -> String {
  if active {
    badge_class(BadgeVariant::Default, "gap-1 rounded-full px-3 py-1 font-medium cursor-pointer")
  } else {
    badge_class(
      BadgeVariant::Outline,
      "gap-1 rounded-full bg-background px-3 py-1 font-medium text-muted-foreground hover:border-primary hover:text-primary cursor-pointer",
    )
  }
}

/// Aggregate top-level categories sorted by episode count descending, then case-insensitive name.
fn collect_category_counts(episodes: &[Episode]) -> Vec<(String, usize)> {
  let mut counts: HashMap<String, usize> = HashMap::new();
  for ep in episodes {
    if let Some(cat) = ep.category.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
      *counts.entry(cat.to_string()).or_insert(0) += 1;
    }
  }
  let mut items: Vec<(String, usize)> = counts.into_iter().collect();
  items.sort_by(|a, b| {
    Reverse(a.1)
      .cmp(&Reverse(b.1))
      .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
      .then_with(|| a.0.cmp(&b.0))
  });
  items
}

/// Aggregate secondary topic tags within the active category scope (or all episodes),
/// sorted by count descending, then case-insensitive name.
fn collect_tag_counts(episodes: &[Episode], active_category: Option<&str>) -> Vec<(String, usize)> {
  let mut counts: HashMap<String, usize> = HashMap::new();
  for ep in episodes {
    if let Some(cat) = active_category {
      if ep.category.as_deref() != Some(cat) {
        continue;
      }
    }
    for tag in &ep.tags {
      let trimmed = tag.trim();
      if !trimmed.is_empty() {
        *counts.entry(trimmed.to_string()).or_insert(0) += 1;
      }
    }
  }
  let mut items: Vec<(String, usize)> = counts.into_iter().collect();
  items.sort_by(|a, b| {
    Reverse(a.1)
      .cmp(&Reverse(b.1))
      .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
      .then_with(|| a.0.cmp(&b.0))
  });
  items
}

/// Filter episodes by optional category and optional secondary tag.
fn filter_episodes(
  episodes: &[Episode],
  active_category: Option<&str>,
  active_tag: Option<&str>,
) -> Vec<Episode> {
  episodes
    .iter()
    .filter(|ep| {
      let cat_ok = active_category.is_none_or(|cat| ep.category.as_deref() == Some(cat));
      let tag_ok = active_tag.is_none_or(|tag| ep.tags.iter().any(|t| t == tag));
      cat_ok && tag_ok
    })
    .cloned()
    .collect()
}

/// Select visible tags under the collapse limit, always keeping the active tag visible.
/// Returns `(visible_tags, hidden_count)`.
fn visible_tags<'a>(
  all_tags: &'a [(String, usize)],
  active_tag: Option<&str>,
  expanded: bool,
  limit: usize,
) -> (Vec<&'a (String, usize)>, usize) {
  if expanded || all_tags.len() <= limit {
    return (all_tags.iter().collect(), 0);
  }
  let mut shown: Vec<&'a (String, usize)> = all_tags.iter().take(limit).collect();
  if let Some(active) = active_tag {
    if !shown.iter().any(|(t, _)| t == active) {
      if let Some(entry) = all_tags.iter().find(|(t, _)| t == active) {
        shown.push(entry);
      }
    }
  }
  let hidden = all_tags.len().saturating_sub(shown.len());
  (shown, hidden)
}

/// Read current UI language from context (defaults to Zh).
fn use_language_ctx() -> Language {
  try_use_context::<Signal<Language>>().map(|s| s()).unwrap_or(Language::Zh)
}

#[component]
fn LocalContainer(children: Element) -> Element {
  rsx! { div { class: "mx-auto max-w-7xl px-4 sm:px-6 lg:px-8", {children} } }
}

/// Maximum episodes included in the `/podcast` index JSON-LD `ItemList`.
const INDEX_SCHEMA_ITEM_LIMIT: usize = 50;
/// Target character cap for episode `<meta name="description">` search snippets.
const EPISODE_META_DESC_MAX_CHARS: usize = 155;

#[component]
fn RssIcon() -> Element {
  rsx! {
      svg {
          class: "w-3.5 h-3.5 shrink-0",
          fill: "none",
          stroke: "currentColor",
          view_box: "0 0 24 24",
          "aria-hidden": "true",
          path {
              stroke_linecap: "round",
              stroke_linejoin: "round",
              stroke_width: "2",
              d: "M4 11a9 9 0 019 9M4 4a16 16 0 0116 16",
          }
          circle { cx: "5", cy: "19", r: "1.5", fill: "currentColor", stroke: "none" }
      }
  }
}

#[component]
fn ApplePodcastsIcon() -> Element {
  rsx! {
      svg {
          class: "w-3.5 h-3.5 shrink-0",
          fill: "none",
          stroke: "currentColor",
          view_box: "0 0 24 24",
          "aria-hidden": "true",
          path {
              stroke_linecap: "round",
              stroke_linejoin: "round",
              stroke_width: "1.8",
              d: "M5.6 17.1a8.5 8.5 0 1 1 12.8 0",
          }
          path {
              stroke_linecap: "round",
              stroke_linejoin: "round",
              stroke_width: "1.8",
              d: "M8.5 14.8a4.8 4.8 0 1 1 7 0",
          }
          circle { cx: "12", cy: "11.5", r: "1.5", fill: "currentColor", stroke: "none" }
          path {
              stroke_linecap: "round",
              stroke_linejoin: "round",
              stroke_width: "2.2",
              d: "M12 15.2v5.6",
          }
      }
  }
}

#[component]
fn ExternalPodcastIcon() -> Element {
  rsx! {
      svg {
          class: "w-3.5 h-3.5 shrink-0",
          fill: "none",
          stroke: "currentColor",
          view_box: "0 0 24 24",
          "aria-hidden": "true",
          path {
              stroke_linecap: "round",
              stroke_linejoin: "round",
              stroke_width: "1.8",
              d: "M4 14v-2a8 8 0 1 1 16 0v2",
          }
          rect { x: "3", y: "13", width: "4", height: "7", rx: "1.5", stroke_width: "1.8" }
          rect { x: "17", y: "13", width: "4", height: "7", rx: "1.5", stroke_width: "1.8" }
      }
  }
}

/// Resolved external podcast directory button data for rendering and Schema.org `sameAs`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SubscribePlatform {
  label: String,
  url: String,
  is_apple: bool,
}

/// Detect whether a configured platform link targets Apple Podcasts by exact URL host or label.
fn is_apple_podcasts_platform(url: &str, label: &str) -> bool {
  let host = url
    .trim()
    .strip_prefix("https://")
    .and_then(|rest| rest.split(['/', '?', '#', ':']).next())
    .unwrap_or("");
  if host.eq_ignore_ascii_case("podcasts.apple.com")
    || host.eq_ignore_ascii_case("itunes.apple.com")
  {
    return true;
  }
  label.trim().to_ascii_lowercase().contains("apple podcast")
}

fn collect_subscribe_platforms(
  settings: &app_core::settings::PodcastSettings,
  lang: Language,
) -> Vec<SubscribePlatform> {
  settings
    .valid_platforms()
    .into_iter()
    .filter_map(|p| {
      let url = p.safe_url()?.to_string();
      let label = p.label_for(lang).to_string();
      let is_apple = is_apple_podcasts_platform(&url, &label);
      Some(SubscribePlatform { label, url, is_apple })
    })
    .collect()
}

#[component]
fn CopyIcon() -> Element {
  rsx! {
      svg {
          class: "w-3.5 h-3.5 shrink-0",
          fill: "none",
          stroke: "currentColor",
          view_box: "0 0 24 24",
          "aria-hidden": "true",
          rect {
              x: "9",
              y: "9",
              width: "13",
              height: "13",
              rx: "2",
              stroke_width: "1.8",
          }
          path {
              stroke_linecap: "round",
              stroke_linejoin: "round",
              stroke_width: "1.8",
              d: "M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1",
          }
      }
  }
}

#[component]
fn CheckIcon() -> Element {
  rsx! {
      svg {
          class: "w-3.5 h-3.5 shrink-0",
          fill: "none",
          stroke: "currentColor",
          view_box: "0 0 24 24",
          "aria-hidden": "true",
          path {
              stroke_linecap: "round",
              stroke_linejoin: "round",
              stroke_width: "2.2",
              d: "M5 13l4 4L19 7",
          }
      }
  }
}

/// Build an absolute feed URL for clipboard copy (`origin` + `/podcast/feed.xml`),
/// falling back to the normalized relative path when origin is unavailable.
fn resolve_rss_feed_url(origin: Option<&str>, feed_path: &str) -> String {
  let path =
    if feed_path.starts_with('/') { feed_path.to_string() } else { format!("/{feed_path}") };
  match origin.map(str::trim).filter(|s| s.starts_with("https://") || s.starts_with("http://")) {
    Some(base) => format!("{}{}", base.trim_end_matches('/'), path),
    None => path,
  }
}

/// Convert an absolute `https://` or `http://` RSS URL into a `podcast://` feed deep link
/// recognized by native podcast apps (e.g. Apple Podcasts on macOS/iOS).
fn podcast_app_url(rss_url: &str) -> Option<String> {
  if rss_url.chars().any(char::is_control) {
    return None;
  }
  let trimmed = rss_url.trim();
  if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
    return None;
  }
  let rest = trimmed.strip_prefix("https://").or_else(|| trimmed.strip_prefix("http://"))?;
  let host = rest.split(['/', '?', '#']).next().unwrap_or("");
  if host.is_empty() || host.starts_with('.') || host.ends_with('.') {
    return None;
  }
  Some(format!("podcast://{rest}"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CopyRssState {
  Idle,
  Copied,
  Failed,
}

#[component]
fn PodcastSubscribeLinks(
  platforms: Vec<SubscribePlatform>,
  initial_rss_url: String,
  lang: Language,
  compact: bool,
) -> Element {
  let mut modal_open = use_signal(|| false);
  let mut copy_state = use_signal(|| CopyRssState::Idle);
  let mut copy_seq = use_signal(|| 0_u64);
  let mut rss_url = use_signal(move || initial_rss_url.clone());

  // Post-hydration origin sync so preview/local deployments without BASE_URL still show
  // a full absolute RSS URL and `podcast://` link without causing SSR hydration mismatch.
  use_effect(move || {
    if let Some(origin) = widgets::browser::location_origin() {
      let resolved = resolve_rss_feed_url(Some(&origin), "/podcast/feed.xml");
      if rss_url() != resolved {
        rss_url.set(resolved);
      }
    }
  });

  let trigger_copy = move |_: MouseEvent| {
    let origin_url =
      resolve_rss_feed_url(widgets::browser::location_origin().as_deref(), "/podcast/feed.xml");
    let target = if origin_url.starts_with("https://") || origin_url.starts_with("http://") {
      if rss_url() != origin_url {
        rss_url.set(origin_url.clone());
      }
      origin_url
    } else {
      rss_url()
    };
    let next = copy_seq().wrapping_add(1);
    copy_seq.set(next);
    spawn(async move {
      if widgets::browser::copy_text(&target).await {
        copy_state.set(CopyRssState::Copied);
        widgets::browser::sleep_ms(5000).await;
        if copy_seq() == next {
          copy_state.set(CopyRssState::Idle);
        }
      } else {
        copy_state.set(CopyRssState::Failed);
      }
    });
  };

  let pad = if compact { "px-3 py-1" } else { "px-3.5 py-1.5" };
  let subscribe_btn_cls = format!(
    "inline-flex items-center gap-1.5 rounded-full border border-primary/40 bg-primary/10 {pad} text-xs font-medium text-primary hover:bg-primary/15 hover:border-primary/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring transition-colors cursor-pointer"
  );
  let neutral_cls = format!(
    "inline-flex items-center gap-1.5 rounded-full border border-border bg-background/80 {pad} text-xs font-medium text-muted-foreground hover:border-primary/60 hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring transition-colors"
  );
  let copy_btn_cls = format!("{neutral_cls} cursor-pointer");
  let copied_btn_cls = format!(
    "inline-flex items-center gap-1.5 rounded-full border border-emerald-200/80 bg-emerald-50 text-emerald-700 hover:border-emerald-300 dark:border-emerald-800/70 dark:bg-emerald-950/50 dark:text-emerald-300 dark:hover:border-emerald-700 {pad} text-xs font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring transition-colors cursor-pointer"
  );
  let modal_copy_btn_cls = "inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-border bg-background px-3 py-2 text-xs font-medium text-foreground hover:border-primary/60 hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring transition-colors cursor-pointer";
  let modal_copied_btn_cls = "inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-emerald-200/80 bg-emerald-50 px-3 py-2 text-xs font-medium text-emerald-700 dark:border-emerald-800/70 dark:bg-emerald-950/50 dark:text-emerald-300 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring transition-colors cursor-pointer";
  let apple_cls = "inline-flex items-center gap-1.5 rounded-full border border-violet-200/80 bg-violet-50 px-3.5 py-1.5 text-xs font-medium text-violet-700 hover:border-violet-300 dark:border-violet-800/70 dark:bg-violet-950/50 dark:text-violet-300 dark:hover:border-violet-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring transition-colors";
  let modal_platform_cls = "inline-flex items-center gap-1.5 rounded-full border border-border bg-background px-3.5 py-1.5 text-xs font-medium text-foreground hover:border-primary/60 hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring transition-colors";

  let state = copy_state();
  let is_copied = state == CopyRssState::Copied;
  let current_rss_url = rss_url();
  let app_deep_link = podcast_app_url(&current_rss_url);
  let has_apple = platforms.iter().any(|p| p.is_apple);
  let subscribe_label = t(lang, "podcast.subscribe");
  let copy_label =
    if is_copied { t(lang, "podcast.rss_copied") } else { t(lang, "podcast.copy_rss") };
  let modal_copy_label =
    if is_copied { t(lang, "podcast.subscribe_copied") } else { t(lang, "podcast.subscribe_copy") };
  let copy_title = t(lang, "podcast.copy_rss_title");
  let copy_hint = t(lang, "podcast.rss_copy_hint");
  let copy_failed = t(lang, "podcast.rss_copy_failed");
  let wrapper_cls =
    if compact { "flex flex-col items-end gap-1.5" } else { "flex flex-col items-center gap-2" };
  let row_cls = if compact {
    "flex flex-wrap items-center justify-end gap-2"
  } else {
    "flex flex-wrap items-center justify-center gap-2.5"
  };
  let status_align = if compact { "text-right" } else { "text-center" };
  let show_inline_status = !modal_open() && state != CopyRssState::Idle;

  rsx! {
      div { class: "{wrapper_cls}",
          Dialog {
              open: modal_open(),
              on_open_change: move |v| modal_open.set(v),
              div { class: "{row_cls}",
                  DialogTrigger {
                      class: "{subscribe_btn_cls}",
                      RssIcon {}
                      "{subscribe_label}"
                  }
                  button {
                      r#type: "button",
                      title: "{copy_title}",
                      class: if is_copied { copied_btn_cls } else { copy_btn_cls },
                      onclick: trigger_copy,
                      if is_copied {
                          CheckIcon {}
                      } else {
                          CopyIcon {}
                      }
                      "{copy_label}"
                  }
              }
              DialogOverlay {
                  class: "z-[60] bg-slate-900/50 backdrop-blur-xs overflow-hidden overscroll-contain",
                  dismiss: DismissBehavior { escape_key: true, outside_pointer: true, focus_outside: false },
              }
              DialogContent {
                  class: "z-[60] w-[calc(100%-2rem)] max-w-lg max-h-[85vh] overflow-y-auto overscroll-contain gap-4 rounded-2xl p-6 text-left",
                  div { class: "pr-8 space-y-1",
                      DialogTitle { class: "text-base font-semibold text-foreground",
                          "{t(lang, \"podcast.subscribe_title\")}"
                      }
                      DialogDescription { class: "text-xs leading-relaxed text-muted-foreground",
                          "{t(lang, \"podcast.subscribe_desc\")}"
                      }
                  }
                  DialogClose { class: "text-xl leading-none text-muted-foreground hover:text-foreground cursor-pointer",
                      span { "aria-hidden": "true", "×" }
                      span { class: "sr-only", "{t(lang, \"podcast.subscribe_close\")}" }
                  }

                  // RSS feed URL + 1-click copy + native podcast:// deep link
                  div { class: "space-y-2",
                      p { class: "text-xs font-medium text-foreground",
                          "{t(lang, \"podcast.subscribe_rss_label\")}"
                      }
                      div { class: "flex items-center gap-2",
                          input {
                              r#type: "text",
                              readonly: true,
                              value: "{current_rss_url}",
                              "aria-label": "{t(lang, \"podcast.subscribe_rss_label\")}",
                              class: "min-w-0 flex-1 rounded-lg border border-border bg-muted/50 px-3 py-2 font-mono text-xs text-foreground select-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
                          }
                          button {
                              r#type: "button",
                              class: if is_copied { modal_copied_btn_cls } else { modal_copy_btn_cls },
                              onclick: trigger_copy,
                              if is_copied {
                                  CheckIcon {}
                              } else {
                                  CopyIcon {}
                              }
                              "{modal_copy_label}"
                          }
                      }
                      p { class: "text-xs leading-relaxed text-muted-foreground",
                          "{t(lang, \"podcast.subscribe_browser_note\")}"
                      }
                      if modal_open() && state != CopyRssState::Idle {
                          p {
                              role: "status",
                              "aria-live": "polite",
                              class: if is_copied {
                                  "text-xs text-emerald-700 dark:text-emerald-300"
                              } else {
                                  "text-xs text-amber-700 dark:text-amber-300"
                              },
                              if is_copied {
                                  "{t(lang, \"podcast.subscribe_copied_note\")}"
                              } else {
                                  "{t(lang, \"podcast.subscribe_copy_failed\")}"
                              }
                          }
                      }
                      if let Some(deep_link) = app_deep_link {
                          div { class: "pt-1",
                              a {
                                  href: "{deep_link}",
                                  class: "inline-flex items-center gap-1.5 rounded-lg border border-border bg-background px-3 py-1.5 text-xs font-medium text-foreground hover:border-primary/60 hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring transition-colors",
                                  ExternalPodcastIcon {}
                                  "{t(lang, \"podcast.subscribe_open_app\")}"
                              }
                          }
                      }
                  }

                  // Persistent device-specific follow-by-URL steps
                  div { class: "rounded-xl border border-border/70 bg-muted/40 p-3.5 space-y-2",
                      p { class: "text-xs font-semibold text-foreground",
                          "{t(lang, \"podcast.subscribe_steps_title\")}"
                      }
                      ul { class: "space-y-1.5 text-xs leading-relaxed text-muted-foreground",
                          li {
                              span { class: "font-medium text-foreground", "{t(lang, \"podcast.subscribe_step_macos_label\")}" }
                              " "
                              "{t(lang, \"podcast.subscribe_step_macos\")}"
                          }
                          li {
                              span { class: "font-medium text-foreground", "{t(lang, \"podcast.subscribe_step_ios_label\")}" }
                              " "
                              "{t(lang, \"podcast.subscribe_step_ios\")}"
                          }
                          li {
                              span { class: "font-medium text-foreground", "{t(lang, \"podcast.subscribe_step_other_label\")}" }
                              " "
                              "{t(lang, \"podcast.subscribe_step_other\")}"
                          }
                      }
                  }

                  // External podcast directories (Apple Podcasts, Xiaoyuzhou, Spotify, etc.)
                  if !platforms.is_empty() {
                      div { class: "space-y-2",
                          p { class: "text-xs font-medium text-foreground",
                              "{t(lang, \"podcast.subscribe_platforms_label\")}"
                          }
                          div { class: "flex flex-wrap items-center gap-2",
                              for platform in platforms.iter() {
                                  a {
                                      key: "platform-{platform.url}",
                                      href: "{platform.url}",
                                      target: "_blank",
                                      rel: "noopener noreferrer",
                                      class: if platform.is_apple { apple_cls } else { modal_platform_cls },
                                      if platform.is_apple {
                                          ApplePodcastsIcon {}
                                      } else {
                                          ExternalPodcastIcon {}
                                      }
                                      "{platform.label}"
                                  }
                              }
                          }
                          if has_apple {
                              p { class: "text-xs leading-relaxed text-muted-foreground",
                                  "{t(lang, \"podcast.subscribe_apple_region_note\")}"
                              }
                          }
                      }
                  }

                  // Subtle raw XML link for developers and feed validators
                  div { class: "flex items-center justify-between border-t border-border/70 pt-3",
                      a {
                          href: "/podcast/feed.xml",
                          target: "_blank",
                          rel: "noopener noreferrer",
                          class: "inline-flex items-center gap-1 text-xs text-muted-foreground hover:text-foreground transition-colors",
                          "{t(lang, \"podcast.subscribe_raw_xml\")}"
                      }
                  }
              }
          }
          p {
              role: "status",
              "aria-live": "polite",
              class: if !show_inline_status {
                  "sr-only".to_string()
              } else if is_copied {
                  format!("text-xs text-emerald-700 dark:text-emerald-300 {status_align}")
              } else {
                  format!("text-xs text-muted-foreground {status_align}")
              },
              if show_inline_status {
                  match state {
                      CopyRssState::Idle => rsx! {},
                      CopyRssState::Copied => rsx! { "{copy_hint}" },
                      CopyRssState::Failed => rsx! {
                          "{copy_failed} "
                          code { class: "select-all font-mono text-foreground", "{current_rss_url}" }
                      },
                  }
              }
          }
      }
  }
}

/// Resolve the active episode for `/podcast` (first item) or `/podcast/:slug` (exact match or `None` -> 404).
fn resolve_active_episode<'a>(
  episodes: &'a [Episode],
  initial_slug: Option<&str>,
) -> Option<&'a Episode> {
  match initial_slug {
    Some(slug) => episodes.iter().find(|e| e.slug == slug),
    None => episodes.first(),
  }
}

/// Build Schema.org `@graph` JSON-LD for the `/podcast` index (`PodcastSeries` + `ItemList`).
fn podcast_index_schema(
  series_title: &str,
  series_desc: &str,
  in_language: &str,
  episodes: &[Episode],
  same_as: &[String],
) -> serde_json::Value {
  let publisher = widgets::site_name();
  let items: Vec<serde_json::Value> = episodes
    .iter()
    .take(INDEX_SCHEMA_ITEM_LIMIT)
    .enumerate()
    .map(|(idx, ep)| {
      serde_json::json!({
        "@type": "ListItem",
        "position": idx + 1,
        "url": format!("/podcast/{}", ep.slug),
        "name": ep.title,
      })
    })
    .collect();
  let mut series_obj = serde_json::Map::new();
  series_obj.insert("@type".into(), "PodcastSeries".into());
  series_obj.insert("name".into(), series_title.into());
  series_obj.insert("description".into(), series_desc.into());
  series_obj.insert("url".into(), "/podcast".into());
  series_obj.insert("webFeed".into(), "/podcast/feed.xml".into());
  series_obj.insert("inLanguage".into(), in_language.into());
  if !same_as.is_empty() {
    series_obj.insert("sameAs".into(), serde_json::json!(same_as));
  }
  series_obj.insert(
    "publisher".into(),
    serde_json::json!({
      "@type": "Organization",
      "name": publisher,
      "url": "/",
    }),
  );
  serde_json::json!({
    "@graph": [
      serde_json::Value::Object(series_obj),
      {
        "@type": "ItemList",
        "name": series_title,
        "numberOfItems": episodes.len(),
        "itemListElement": items,
      },
    ]
  })
}

/// Build Schema.org `@graph` JSON-LD for a `/podcast/:slug` detail page
/// (`PodcastEpisode` + `AudioObject` + `BreadcrumbList`).
fn podcast_episode_schema(
  series_title: &str,
  ep: &Episode,
  in_language: &str,
  same_as: &[String],
) -> serde_json::Value {
  let publisher = widgets::site_name();
  let ep_path = format!("/podcast/{}", ep.slug);
  let iso_duration = format_iso8601_duration(&ep.duration);

  let mut episode_obj = serde_json::Map::new();
  episode_obj.insert("@type".into(), "PodcastEpisode".into());
  episode_obj.insert("name".into(), ep.title.clone().into());
  episode_obj.insert("url".into(), ep_path.clone().into());
  episode_obj.insert("inLanguage".into(), in_language.into());
  if !ep.description.trim().is_empty() {
    episode_obj.insert("description".into(), ep.description.trim().into());
  }
  if !ep.date.trim().is_empty() {
    episode_obj.insert("datePublished".into(), ep.date.trim().into());
  }
  if let Some(ref iso) = iso_duration {
    episode_obj.insert("timeRequired".into(), iso.clone().into());
  }
  if !ep.tags.is_empty() {
    episode_obj.insert("keywords".into(), ep.tags.join(", ").into());
  }
  if let Some(ref link_url) = ep.link_url {
    episode_obj.insert("isBasedOn".into(), link_url.clone().into());
  }
  if let Some(ref audio_url) = ep.url {
    let mime = ep.audio_mime.clone().unwrap_or_else(|| audio_mime_for_url(audio_url).to_string());
    let mut audio_obj = serde_json::Map::new();
    audio_obj.insert("@type".into(), "AudioObject".into());
    audio_obj.insert("contentUrl".into(), audio_url.clone().into());
    audio_obj.insert("encodingFormat".into(), mime.into());
    if let Some(bytes) = ep.audio_bytes {
      audio_obj.insert("contentSize".into(), bytes.to_string().into());
    }
    if let Some(ref iso) = iso_duration {
      audio_obj.insert("duration".into(), iso.clone().into());
    }
    episode_obj.insert("associatedMedia".into(), serde_json::Value::Object(audio_obj));
  }
  let mut part_of_series = serde_json::Map::new();
  part_of_series.insert("@type".into(), "PodcastSeries".into());
  part_of_series.insert("name".into(), series_title.into());
  part_of_series.insert("url".into(), "/podcast".into());
  part_of_series.insert("webFeed".into(), "/podcast/feed.xml".into());
  if !same_as.is_empty() {
    part_of_series.insert("sameAs".into(), serde_json::json!(same_as));
  }
  episode_obj.insert("partOfSeries".into(), serde_json::Value::Object(part_of_series));
  episode_obj.insert(
    "publisher".into(),
    serde_json::json!({
      "@type": "Organization",
      "name": publisher,
      "url": "/",
    }),
  );

  serde_json::json!({
    "@graph": [
      serde_json::Value::Object(episode_obj),
      {
        "@type": "BreadcrumbList",
        "itemListElement": [
          { "@type": "ListItem", "position": 1, "name": publisher, "item": "/" },
          { "@type": "ListItem", "position": 2, "name": series_title, "item": "/podcast" },
          { "@type": "ListItem", "position": 3, "name": ep.title, "item": ep_path },
        ],
      },
    ]
  })
}

/// Main podcast page. Episodes are pre-fetched on the server via `use_server_future`
/// so SSR HTML includes the active episode metadata and listing immediately.
/// `initial_slug` supports `/podcast/:slug` deep links; `footer` is injected by the host app.
#[component]
pub fn PodcastPage(#[props(default)] initial_slug: Option<String>, footer: Element) -> Element {
  rsx! {
      section { class: "py-12 bg-[var(--color-bg)] transition-colors duration-300",
          LocalContainer {
              SuspenseBoundary {
                  fallback: |_| rsx! {
                      div { class: "flex items-center justify-center py-20",
                          Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                      }
                  },
                  PodcastBody { initial_slug, footer }
              }
          }
      }
  }
}

/// Top filter bar + theme-adaptive player card + crawlable episode list.
#[component]
fn PodcastBody(#[props(default)] initial_slug: Option<String>, footer: Element) -> Element {
  let lang = use_language_ctx();
  let episodes_res =
    use_server_future(|| async move { list_episodes().await.unwrap_or_default() })?;
  let episodes: Vec<Episode> = episodes_res().unwrap_or_default();
  let base_url_res =
    use_server_future(|| async move { widgets::get_seo_base_url().await.unwrap_or_default() })?;
  let initial_rss_url = resolve_rss_feed_url(
    base_url_res().as_deref().map(str::trim).filter(|s| !s.is_empty()),
    "/podcast/feed.xml",
  );
  let mut is_playing = use_signal(|| false);
  let mut active_category = use_signal::<Option<String>>(|| None);
  let mut active_tag = use_signal::<Option<String>>(|| None);
  let mut all_tags_open = use_signal(|| false);
  let mut current_page = use_signal::<Option<usize>>(|| None);

  let slug_for_effect = initial_slug.clone();
  use_effect(use_reactive!(|slug_for_effect| {
    let _ = slug_for_effect;
    is_playing.set(false);
  }));

  let is_detail = initial_slug.is_some();
  let current_episode: Option<Episode> =
    resolve_active_episode(&episodes, initial_slug.as_deref()).cloned();

  // Unknown `/podcast/:slug` MUST return HTTP 404 (not a soft-404 HTTP 200).
  if is_detail && current_episode.is_none() {
    return rsx! {
        widgets::NotFound { message: t(lang, "podcast.not_found") }
    };
  }

  let series_title = t(lang, "podcast.title");
  let series_subtitle = t(lang, "podcast.subtitle");
  let in_language = lang.pick("zh-CN", "en-US");
  let rss_title = format!("{} · {}", widgets::site_name(), series_title);
  let site_cfg = app_core::settings::SiteConfig::active();
  let subscribe_platforms = collect_subscribe_platforms(&site_cfg.podcast, lang);
  let same_as: Vec<String> = subscribe_platforms.iter().map(|p| p.url.clone()).collect();

  let (meta_title, meta_desc, meta_path, meta_schema, og_type, og_audio, og_audio_type) =
    match current_episode.as_ref().filter(|_| is_detail) {
      Some(ep) => {
        let desc = if ep.description.trim().is_empty() {
          series_subtitle.clone()
        } else {
          widgets::truncate_meta_description(&ep.description, EPISODE_META_DESC_MAX_CHARS)
        };
        let mime = ep
          .url
          .as_deref()
          .map(|u| ep.audio_mime.clone().unwrap_or_else(|| audio_mime_for_url(u).to_string()));
        (
          format!("{} · {}", ep.title, series_title),
          desc,
          format!("/podcast/{}", ep.slug),
          Some(podcast_episode_schema(&series_title, ep, in_language, &same_as)),
          Some("article".to_string()),
          ep.url.clone(),
          mime,
        )
      }
      None => (
        series_title.clone(),
        series_subtitle.clone(),
        "/podcast".to_string(),
        Some(podcast_index_schema(
          &series_title,
          &series_subtitle,
          in_language,
          &episodes,
          &same_as,
        )),
        None,
        None,
        None,
      ),
    };

  let cur_category = active_category();
  let cur_tag = active_tag();
  let category_counts = collect_category_counts(&episodes);
  let tag_counts = collect_tag_counts(&episodes, cur_category.as_deref());
  let (shown_tags, hidden_tag_count) =
    visible_tags(&tag_counts, cur_tag.as_deref(), all_tags_open(), TAG_COLLAPSE_LIMIT);
  let show_tag_toggle =
    hidden_tag_count > 0 || (all_tags_open() && tag_counts.len() > TAG_COLLAPSE_LIMIT);
  let has_filters = cur_category.is_some() || cur_tag.is_some();

  let filtered = filter_episodes(&episodes, cur_category.as_deref(), cur_tag.as_deref());

  let total_pages = filtered.len().div_ceil(PAGE_SIZE).max(1);
  let default_page = current_episode
    .as_ref()
    .and_then(|ep| filtered.iter().position(|e| e.id == ep.id))
    .map(|idx| idx / PAGE_SIZE)
    .unwrap_or(0);
  let safe_page = current_page().unwrap_or(default_page).min(total_pages - 1);
  let paged: Vec<Episode> =
    filtered.iter().skip(safe_page * PAGE_SIZE).take(PAGE_SIZE).cloned().collect();

  let has_any_taxonomy = !category_counts.is_empty() || !tag_counts.is_empty();

  rsx! {
      widgets::PageMetaTags {
          title: meta_title,
          description: meta_desc,
          path: meta_path,
          schema: meta_schema,
          og_type,
          og_audio,
          og_audio_type,
      }
      document::Link {
          rel: "alternate",
          r#type: "application/rss+xml",
          title: rss_title,
          href: "/podcast/feed.xml",
      }
      if is_detail {
          div { class: "mb-4 flex flex-wrap items-center justify-between gap-3",
              Link {
                  to: "/podcast".to_string(),
                  class: "inline-flex items-center gap-1.5 text-sm font-medium text-muted-foreground hover:text-primary transition-colors".to_string(),
                  "{t(lang, \"podcast.back_all\")}"
              }
              PodcastSubscribeLinks {
                  platforms: subscribe_platforms.clone(),
                  initial_rss_url: initial_rss_url.clone(),
                  lang,
                  compact: true,
              }
          }
      } else {
          div { class: "text-center mb-8",
              h1 { class: "text-3xl font-bold tracking-tight text-foreground sm:text-4xl",
                  "{series_title}"
              }
              p { class: "mt-3 text-base sm:text-lg leading-7 text-muted-foreground max-w-2xl mx-auto",
                  "{series_subtitle}"
              }
              div { class: "mt-4",
                  PodcastSubscribeLinks {
                      platforms: subscribe_platforms.clone(),
                      initial_rss_url: initial_rss_url.clone(),
                      lang,
                      compact: false,
                  }
              }
          }
      }
      match current_episode {
          None => rsx! {
              Empty { class: "py-20", EmptyDescription { "{t(lang, \"podcast.empty\")}" } }
          },
          Some(active) => rsx! {
              // ── Top taxonomy filter bar (Tier-1 muted semantic categories + Tier-2 neutral topic tags) ──
              if has_any_taxonomy {
                  div { class: card_class("mt-2 rounded-2xl p-4 sm:p-5 shadow-none space-y-3"),
                      if !category_counts.is_empty() {
                          div { class: "flex flex-wrap items-center gap-2",
                              span { class: "text-xs font-semibold text-muted-foreground uppercase tracking-wider mr-1",
                                  "{t(lang, \"podcast.categories\")}"
                              }
                              {
                                  let is_all_cat = cur_category.is_none();
                                  rsx! {
                                      button {
                                          r#type: "button",
                                          "aria-pressed": is_all_cat.to_string(),
                                          onclick: move |_| {
                                              active_category.set(None);
                                              current_page.set(Some(0));
                                          },
                                          class: tag_chip_class(is_all_cat),
                                          "{t(lang, \"podcast.all\")}"
                                          span { class: "opacity-60 tabular-nums", "{episodes.len()}" }
                                      }
                                  }
                              }
                              for (cat, count) in category_counts.iter() {
                                  {
                                      let cat_val = cat.clone();
                                      let cat_label = cat.clone();
                                      let episodes_for_click = episodes.clone();
                                      let is_active = cur_category.as_deref() == Some(cat.as_str());
                                      let tone = category_tone(cat);
                                      let dot_class = if is_active { "bg-current opacity-85" } else { tone.dot };
                                      rsx! {
                                          button {
                                              key: "cat-{cat_label}",
                                              r#type: "button",
                                              "aria-pressed": is_active.to_string(),
                                              onclick: move |_| {
                                                  let next_cat = if active_category().as_deref() == Some(cat_val.as_str()) {
                                                      None
                                                  } else {
                                                      Some(cat_val.clone())
                                                  };
                                                  // Clear active tag only if it no longer matches under the chosen category.
                                                  if let (Some(ref c), Some(ref tg)) = (&next_cat, active_tag()) {
                                                      let still_valid = episodes_for_click
                                                          .iter()
                                                          .any(|e| e.category.as_deref() == Some(c.as_str()) && e.tags.iter().any(|x| x == tg));
                                                      if !still_valid {
                                                          active_tag.set(None);
                                                      }
                                                  }
                                                  active_category.set(next_cat);
                                                  current_page.set(Some(0));
                                              },
                                              class: category_filter_chip_class(cat, is_active),
                                              span { class: "h-1.5 w-1.5 rounded-full shrink-0 {dot_class}", "aria-hidden": "true" }
                                              "{cat_label}"
                                              span { class: "opacity-70 tabular-nums", "{count}" }
                                          }
                                      }
                                  }
                              }
                              if has_filters {
                                  button {
                                      r#type: "button",
                                      onclick: move |_| {
                                          active_category.set(None);
                                          active_tag.set(None);
                                          current_page.set(Some(0));
                                      },
                                      class: "ml-auto text-xs font-medium text-muted-foreground hover:text-primary transition-colors cursor-pointer",
                                      "{t(lang, \"podcast.clear_filters\")}"
                                  }
                              }
                          }
                      }

                      if !tag_counts.is_empty() {
                          div { class: format_args!(
                              "flex flex-wrap items-center gap-2 {}",
                              if !category_counts.is_empty() { "pt-3 border-t border-border/70" } else { "" }
                          ),
                              span { class: "text-xs font-semibold text-muted-foreground uppercase tracking-wider mr-1",
                                  "{t(lang, \"podcast.filter\")}"
                              }
                              if category_counts.is_empty() {
                                  {
                                      let is_all_tag = cur_tag.is_none();
                                      rsx! {
                                          button {
                                              r#type: "button",
                                              "aria-pressed": is_all_tag.to_string(),
                                              onclick: move |_| {
                                                  active_tag.set(None);
                                                  current_page.set(Some(0));
                                              },
                                              class: tag_chip_class(is_all_tag),
                                              "{t(lang, \"podcast.all\")}"
                                              span { class: "opacity-60 tabular-nums", "{episodes.len()}" }
                                          }
                                      }
                                  }
                              }
                              for (tag, count) in shown_tags.iter() {
                                  {
                                      let tag_val = tag.clone();
                                      let tag_label = tag.clone();
                                      let is_active = cur_tag.as_deref() == Some(tag.as_str());
                                      rsx! {
                                          button {
                                              key: "tag-{tag_label}",
                                              r#type: "button",
                                              "aria-pressed": is_active.to_string(),
                                              onclick: move |_| {
                                                  let next_tag = if active_tag().as_deref() == Some(tag_val.as_str()) {
                                                      None
                                                  } else {
                                                      Some(tag_val.clone())
                                                  };
                                                  active_tag.set(next_tag);
                                                  current_page.set(Some(0));
                                              },
                                              class: tag_chip_class(is_active),
                                              "#{tag_label}"
                                              span { class: "opacity-60 tabular-nums", "{count}" }
                                          }
                                      }
                                  }
                              }
                              if show_tag_toggle {
                                  button {
                                      r#type: "button",
                                      "aria-expanded": all_tags_open().to_string(),
                                      onclick: move |_| all_tags_open.toggle(),
                                      class: "rounded-full px-2.5 py-1 text-xs font-medium text-primary hover:underline cursor-pointer",
                                      // Single text expression avoids hydration ElementId mismatch on toggle.
                                      {if all_tags_open() { t(lang, "podcast.fewer_tags") } else { format!("{} (+{hidden_tag_count})", t(lang, "podcast.more_tags")) }}
                                  }
                              }
                              if category_counts.is_empty() && has_filters {
                                  button {
                                      r#type: "button",
                                      onclick: move |_| {
                                          active_tag.set(None);
                                          current_page.set(Some(0));
                                      },
                                      class: "ml-auto text-xs font-medium text-muted-foreground hover:text-primary transition-colors cursor-pointer",
                                      "{t(lang, \"podcast.clear_filters\")}"
                                  }
                              }
                          }
                      }
                  }
              }

              // ── Main 2-column layout: left = theme-adaptive player, right = episode list ──
              div { class: "grid grid-cols-1 lg:grid-cols-2 gap-6 mt-6 lg:items-start",

                  // ── Left column: Theme-adaptive player card ──
                  div { class: "lg:sticky lg:top-20 flex flex-col gap-4",
                      div { class: card_class("overflow-hidden rounded-2xl shadow-sm"),
                          // Subtle primary accent bar that follows light/dark and all preset themes.
                          div { class: "h-1 w-full bg-gradient-to-r from-primary/80 via-primary to-primary/40", "aria-hidden": "true" }
                          div { class: "p-6 sm:p-8",
                              if active.category.is_some() || active.guest.is_some() {
                                  div { class: "flex flex-wrap items-center gap-2.5 mb-3",
                                      if let Some(ref cat) = active.category {
                                          {
                                              let cat_val = cat.clone();
                                              let cat_label = cat.clone();
                                              let episodes_for_click = episodes.clone();
                                              let is_active_cat = cur_category.as_deref() == Some(cat.as_str());
                                              let tone = category_tone(cat);
                                              let dot_class = if is_active_cat { "bg-current opacity-85" } else { tone.dot };
                                              rsx! {
                                                  button {
                                                      r#type: "button",
                                                      "aria-pressed": is_active_cat.to_string(),
                                                      onclick: move |_| {
                                                          let next_cat = if active_category().as_deref() == Some(cat_val.as_str()) {
                                                              None
                                                          } else {
                                                              Some(cat_val.clone())
                                                          };
                                                          if let (Some(ref c), Some(ref tg)) = (&next_cat, active_tag()) {
                                                              let still_valid = episodes_for_click
                                                                  .iter()
                                                                  .any(|e| e.category.as_deref() == Some(c.as_str()) && e.tags.iter().any(|x| x == tg));
                                                              if !still_valid {
                                                                  active_tag.set(None);
                                                              }
                                                          }
                                                          active_category.set(next_cat);
                                                          current_page.set(Some(0));
                                                      },
                                                      class: category_filter_chip_class(cat, is_active_cat),
                                                      span { class: "h-1.5 w-1.5 rounded-full shrink-0 {dot_class}", "aria-hidden": "true" }
                                                      "{cat_label}"
                                                  }
                                              }
                                          }
                                      }
                                      if let Some(ref guest) = active.guest {
                                          span { class: "text-xs font-semibold text-primary tracking-wide",
                                              "{t(lang, \"podcast.guest\")}: {guest}"
                                          }
                                      }
                                  }
                              }

                              if is_detail {
                                  h1 { class: "text-2xl md:text-3xl font-bold tracking-tight text-foreground leading-snug",
                                      "{active.title}"
                                  }
                              } else {
                                  h2 { class: "text-2xl md:text-3xl font-bold tracking-tight text-foreground leading-snug",
                                      "{active.title}"
                                  }
                              }
                              if !active.description.is_empty() {
                                  p { class: "mt-4 text-sm sm:text-base leading-relaxed text-muted-foreground",
                                      "{active.description}"
                                  }
                              }
                              div { class: "mt-4 flex items-center gap-2.5 text-xs sm:text-sm text-muted-foreground tabular-nums",
                                  span { "{active.date}" }
                                  if !active.duration.is_empty() {
                                      span { "·" }
                                      span { "{active.duration}" }
                                  }
                              }
                              if !active.tags.is_empty() {
                                  div { class: "mt-4 flex flex-wrap gap-2",
                                      for tag in active.tags.iter() {
                                          {
                                              let tag_val = tag.clone();
                                              let tag_label = tag.clone();
                                              let is_active = cur_tag.as_deref() == Some(tag.as_str());
                                              rsx! {
                                                  button {
                                                      key: "active-tag-{tag_label}",
                                                      r#type: "button",
                                                      "aria-pressed": is_active.to_string(),
                                                      onclick: move |_| {
                                                          let next_tag = if active_tag().as_deref() == Some(tag_val.as_str()) {
                                                              None
                                                          } else {
                                                              Some(tag_val.clone())
                                                          };
                                                          active_tag.set(next_tag);
                                                          current_page.set(Some(0));
                                                      },
                                                      class: format_args!(
                                                          "text-xs px-2.5 py-1 rounded-full border transition-colors cursor-pointer {}",
                                                          if is_active {
                                                              "bg-primary/15 text-primary border-primary/40 font-medium"
                                                          } else {
                                                              "bg-muted/70 text-muted-foreground border-border/60 hover:border-primary/50 hover:text-primary"
                                                          }
                                                      ),
                                                      "#{tag_label}"
                                                  }
                                              }
                                          }
                                      }
                                  }
                              }
                              div { class: "mt-6",
                                  if let Some(ref url) = active.url {
                                      div { class: "rounded-xl bg-muted/60 dark:bg-muted/40 border border-border/70 p-2.5",
                                          audio {
                                              key: "{active.slug}",
                                              class: "w-full focus:outline-none",
                                              controls: true,
                                              preload: "metadata",
                                              src: "{url}",
                                              onplay: move |_| is_playing.set(true),
                                              onpause: move |_| is_playing.set(false),
                                              onended: move |_| is_playing.set(false),
                                              "Your browser does not support the audio element."
                                          }
                                      }
                                  } else {
                                      p { class: "text-sm text-muted-foreground", "{t(lang, \"podcast.no_audio\")}" }
                                  }
                              }
                              if let Some(ref link_url) = active.link_url {
                                  {
                                      let is_external = link_url.starts_with("https://");
                                      let label = active
                                          .link_label
                                          .clone()
                                          .unwrap_or_else(|| t(lang, "podcast.read_source"));
                                      rsx! {
                                          div { class: "mt-6 pt-5 border-t border-border flex flex-wrap items-center justify-between gap-3",
                                              a {
                                                  href: "{link_url}",
                                                  target: if is_external { Some("_blank") } else { None },
                                                  rel: if is_external { Some("noopener noreferrer") } else { None },
                                                  class: "inline-flex items-center gap-2 rounded-xl bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground hover:opacity-90 transition-opacity",
                                                  "{label}"
                                              }
                                          }
                                      }
                                  }
                              }
                          }
                      }
                  }

                  // ── Right column: Episode list with crawlable `<a href="/podcast/:slug">` links ──
                  div { class: card_class("lg:sticky lg:top-20 rounded-2xl shadow-none flex flex-col"),
                      div { class: "flex items-center justify-between px-5 pt-5 pb-3",
                          h2 { class: "text-sm font-semibold text-foreground",
                              "{t(lang, \"podcast.more\")}"
                          }
                          span { class: "text-xs text-muted-foreground tabular-nums",
                              "{filtered.len()} / {episodes.len()}"
                          }
                      }
                      div { class: "border-t border-border" }

                      div { class: "divide-y divide-border",
                          if paged.is_empty() {
                              div { class: "text-center text-muted-foreground text-sm py-10 space-y-3",
                                  p { "{t(lang, \"podcast.no_results\")}" }
                                  if has_filters {
                                      button {
                                          r#type: "button",
                                          onclick: move |_| {
                                              active_category.set(None);
                                              active_tag.set(None);
                                              current_page.set(Some(0));
                                          },
                                          class: "text-xs font-medium text-primary hover:underline cursor-pointer",
                                          "{t(lang, \"podcast.clear_filters\")}"
                                      }
                                  }
                              }
                          }
                          for episode in paged.iter() {
                              {
                                  let ep_href = format!("/podcast/{}", episode.slug);
                                  let is_active_ep = active.id == episode.id;
                                  let indicator_class = if is_active_ep && is_playing() {
                                      "bg-primary animate-pulse"
                                  } else if is_active_ep {
                                      "bg-primary"
                                  } else {
                                      "bg-muted-foreground/35"
                                  };
                                  let row_class = format!(
                                      "block w-full text-left px-5 py-4 transition-colors {}",
                                      if is_active_ep {
                                          "bg-primary/10"
                                      } else {
                                          "hover:bg-muted/60"
                                      }
                                  );
                                  rsx! {
                                      Link {
                                          key: "{episode.id}",
                                          to: ep_href,
                                          class: row_class,
                                          div { class: "flex items-start gap-3",
                                              div { class: "mt-1.5 shrink-0 w-2 h-2 rounded-full {indicator_class}" }
                                              div { class: "flex-auto min-w-0",
                                                  h3 { class: format_args!(
                                                      "text-sm font-medium line-clamp-2 leading-snug {}",
                                                      if is_active_ep { "text-primary" } else { "text-foreground" }
                                                  ),
                                                      "{episode.title}"
                                                  }
                                                  div { class: "mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground tabular-nums",
                                                      span { "{episode.date}" }
                                                      if !episode.duration.is_empty() {
                                                          span { "·" }
                                                          span { "{episode.duration}" }
                                                      }
                                                      if let Some(ref cat) = episode.category {
                                                          {
                                                              let tone = category_tone(cat);
                                                              rsx! {
                                                                  span { class: "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-medium leading-none {tone.badge}",
                                                                      span { class: "h-1.5 w-1.5 rounded-full shrink-0 {tone.dot}", "aria-hidden": "true" }
                                                                      "{cat}"
                                                                  }
                                                              }
                                                          }
                                                      }
                                                      for tag in episode.tags.iter().take(LIST_TAG_PREVIEW_LIMIT) {
                                                          span { class: "rounded-full bg-muted/80 px-2 py-0.5 text-[11px] leading-none text-muted-foreground",
                                                              "#{tag}"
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

                      if total_pages > 1 {
                          div { class: "flex items-center justify-between px-5 py-3 border-t border-border",
                              Button {
                                  variant: ButtonVariant::Ghost,
                                  size: ButtonSize::Sm,
                                  disabled: safe_page == 0,
                                  "aria-label": t(lang, "podcast.prev"),
                                  onclick: move |_| { if safe_page > 0 { current_page.set(Some(safe_page - 1)); } },
                                  "←"
                              }
                              span { class: "text-xs text-muted-foreground tabular-nums",
                                  "{safe_page + 1} / {total_pages}"
                              }
                              Button {
                                  variant: ButtonVariant::Ghost,
                                  size: ButtonSize::Sm,
                                  disabled: safe_page + 1 >= total_pages,
                                  "aria-label": t(lang, "podcast.next"),
                                  onclick: move |_| { if safe_page + 1 < total_pages { current_page.set(Some(safe_page + 1)); } },
                                  "→"
                              }
                          }
                      }
                  }
              }
          },
      }
      div { class: "mx-auto max-w-2xl", {footer} }
  }
}

/// Embeddable `<PodcastCard id="..." />` MDX component.
#[component]
pub fn PodcastCard(id: i32) -> Element {
  let lang = use_language_ctx();
  let episode_res = use_resource(move || async move { get_episode_by_id(id).await.ok().flatten() });

  let state = episode_res.read().clone();
  match state {
    Some(Some(ep)) => rsx! {
        div { class: card_class("not-prose my-8 p-6 rounded-2xl flex flex-col md:flex-row gap-6 items-center"),
            div { class: "flex-1 w-full",
                div { class: "flex flex-wrap items-center gap-2 mb-2",
                    span { class: "text-xs font-bold text-primary uppercase tracking-widest", "{t(lang, \"podcast.featured\")}" }
                    if let Some(ref cat) = ep.category {
                        {
                            let tone = category_tone(cat);
                            rsx! {
                                span { class: "{category_pill_class(cat)}",
                                    span { class: "h-1.5 w-1.5 rounded-full shrink-0 {tone.dot}", "aria-hidden": "true" }
                                    "{cat}"
                                }
                            }
                        }
                    }
                }
                h4 { class: "text-xl font-extrabold text-foreground mb-2", "{ep.title}" }
                div { class: "text-sm text-muted-foreground mb-4 tabular-nums", "{ep.date} · {ep.duration}" }
                if let Some(ref url) = ep.url {
                    audio { class: "w-full h-10", controls: true, src: "{url}" }
                }
            }
        }
    },
    Some(None) => rsx! {
        Alert { variant: AlertVariant::Warning, class: "not-prose my-8",
            AlertDescription { variant: AlertVariant::Warning, "{t(lang, \"podcast.not_found\")} (#{id})" }
        }
    },
    None => rsx! {
        div { class: "not-prose my-8 p-4 rounded-lg border border-border bg-muted/40 text-sm text-muted-foreground",
            "{t(lang, \"podcast.loading\")}"
        }
    },
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn ep(id: i32, slug: &str, category: Option<&str>, tags: &[&str]) -> Episode {
    Episode {
      id,
      slug: slug.to_string(),
      title: slug.to_string(),
      description: String::new(),
      duration: "10:00".to_string(),
      date: "2026-12-25".to_string(),
      url: None,
      guest: None,
      category: category.map(str::to_string),
      tags: tags.iter().map(|s| (*s).to_string()).collect(),
      link_url: None,
      link_label: None,
      audio_bytes: None,
      audio_mime: None,
    }
  }

  #[test]
  fn resolves_episode_by_deeplink_or_first_and_rejects_unknown_slug() {
    let eps = vec![ep(3, "ep-3", None, &[]), ep(2, "ep-2", None, &[]), ep(1, "ep-1", None, &[])];
    assert_eq!(resolve_active_episode(&eps, None).map(|e| e.slug.as_str()), Some("ep-3"));
    assert_eq!(resolve_active_episode(&eps, Some("ep-2")).map(|e| e.slug.as_str()), Some("ep-2"));
    assert_eq!(
      resolve_active_episode(&eps, Some("missing")),
      None,
      "unknown slug must return None to trigger HTTP 404"
    );
    assert!(resolve_active_episode(&[], None).is_none());
    assert!(resolve_active_episode(&[], Some("ep-1")).is_none());
  }

  #[test]
  fn podcast_index_and_episode_schemas_produce_valid_absolutized_json_ld() {
    let mut e1 = ep(1, "paper-2612-34628", Some("论文精读"), &["Agent", "多智能体"]);
    e1.title = "SMAT 深度对话".to_string();
    e1.description = "深入讨论 SMAT 自管理智能体团队。".to_string();
    e1.duration = "05:01".to_string();
    e1.url = Some("/podcasts/paper-2612-34628/smat.mp3".to_string());
    e1.audio_bytes = Some(4_800_000);
    e1.audio_mime = Some("audio/mpeg".to_string());
    e1.link_url = Some("/papers/2612.34628".to_string());

    let same_as = vec!["https://podcasts.apple.com/podcast/id6852631433".to_string()];
    let idx_schema =
      podcast_index_schema("深度播客", "探索技术边界", "zh-CN", &[e1.clone()], &same_as);
    let idx_ld =
      widgets::page_json_ld(&idx_schema, "https://example.com/podcast", "https://example.com")
        .expect("index json-ld");
    let idx_val: serde_json::Value = serde_json::from_str(&idx_ld).expect("valid json");
    assert_eq!(idx_val["@context"], "https://schema.org");
    assert!(idx_val.get("url").is_none());
    assert_eq!(idx_val["@graph"][0]["@type"], "PodcastSeries");
    assert_eq!(idx_val["@graph"][0]["webFeed"], "https://example.com/podcast/feed.xml");
    assert_eq!(
      idx_val["@graph"][0]["sameAs"],
      serde_json::json!(["https://podcasts.apple.com/podcast/id6852631433"])
    );
    assert_eq!(idx_val["@graph"][1]["@type"], "ItemList");
    assert_eq!(
      idx_val["@graph"][1]["itemListElement"][0]["url"],
      "https://example.com/podcast/paper-2612-34628"
    );

    let empty_idx = podcast_index_schema("深度播客", "探索技术边界", "zh-CN", &[e1.clone()], &[]);
    assert!(empty_idx["@graph"][0].get("sameAs").is_none());

    let ep_schema = podcast_episode_schema("深度播客", &e1, "zh-CN", &same_as);
    let ep_ld = widgets::page_json_ld(
      &ep_schema,
      "https://example.com/podcast/paper-2612-34628",
      "https://example.com",
    )
    .expect("episode json-ld");
    let ep_val: serde_json::Value = serde_json::from_str(&ep_ld).expect("valid json");
    let node = &ep_val["@graph"][0];
    assert_eq!(node["@type"], "PodcastEpisode");
    assert_eq!(node["url"], "https://example.com/podcast/paper-2612-34628");
    assert_eq!(node["timeRequired"], "PT5M1S");
    assert_eq!(node["isBasedOn"], "https://example.com/papers/2612.34628");
    assert_eq!(
      node["associatedMedia"]["contentUrl"],
      "https://example.com/podcasts/paper-2612-34628/smat.mp3"
    );
    assert_eq!(node["associatedMedia"]["encodingFormat"], "audio/mpeg");
    assert_eq!(node["associatedMedia"]["contentSize"], "4800000");
    assert_eq!(node["associatedMedia"]["duration"], "PT5M1S");
    assert_eq!(node["partOfSeries"]["webFeed"], "https://example.com/podcast/feed.xml");
    assert_eq!(
      node["partOfSeries"]["sameAs"],
      serde_json::json!(["https://podcasts.apple.com/podcast/id6852631433"])
    );
    let crumbs = &ep_val["@graph"][1];
    assert_eq!(crumbs["@type"], "BreadcrumbList");
    assert_eq!(crumbs["itemListElement"][1]["item"], "https://example.com/podcast");
    assert_eq!(
      crumbs["itemListElement"][2]["item"],
      "https://example.com/podcast/paper-2612-34628"
    );
  }

  #[test]
  fn resolves_absolute_rss_feed_url_from_origin_with_safe_fallback() {
    assert_eq!(
      resolve_rss_feed_url(Some("https://rustineverything.app"), "/podcast/feed.xml"),
      "https://rustineverything.app/podcast/feed.xml"
    );
    assert_eq!(
      resolve_rss_feed_url(Some("https://rustineverything.app/"), "podcast/feed.xml"),
      "https://rustineverything.app/podcast/feed.xml"
    );
    assert_eq!(
      resolve_rss_feed_url(Some("http://127.0.0.1:8080"), "/podcast/feed.xml"),
      "http://127.0.0.1:8080/podcast/feed.xml"
    );
    assert_eq!(resolve_rss_feed_url(None, "/podcast/feed.xml"), "/podcast/feed.xml");
    assert_eq!(resolve_rss_feed_url(Some("null"), "/podcast/feed.xml"), "/podcast/feed.xml");
    assert_eq!(
      resolve_rss_feed_url(Some("javascript:alert(1)"), "/podcast/feed.xml"),
      "/podcast/feed.xml"
    );
  }

  #[test]
  fn converts_absolute_rss_url_to_podcast_deep_link_safely() {
    assert_eq!(
      podcast_app_url("https://rustineverything.app/podcast/feed.xml").as_deref(),
      Some("podcast://rustineverything.app/podcast/feed.xml")
    );
    assert_eq!(
      podcast_app_url("http://127.0.0.1:8080/podcast/feed.xml").as_deref(),
      Some("podcast://127.0.0.1:8080/podcast/feed.xml")
    );
    assert_eq!(podcast_app_url("/podcast/feed.xml"), None);
    assert_eq!(podcast_app_url(""), None);
    assert_eq!(podcast_app_url("https:///podcast/feed.xml"), None);
    assert_eq!(podcast_app_url("https://example.com/feed.xml\n"), None);
    assert_eq!(podcast_app_url("https://example.com/feed\n.xml"), None);
    assert_eq!(podcast_app_url("https://example.com/feed xml"), None);
    assert_eq!(podcast_app_url("javascript:alert(1)"), None);
  }

  #[test]
  fn detects_apple_podcasts_by_exact_host_or_label_only() {
    assert!(is_apple_podcasts_platform(
      "https://podcasts.apple.com/podcast/id6852631433",
      "Apple Podcasts"
    ));
    assert!(is_apple_podcasts_platform(
      "https://podcasts.apple.com/us/podcast/show/id1",
      "苹果播客"
    ));
    assert!(is_apple_podcasts_platform("https://itunes.apple.com/podcast/id1", "Show"));
    assert!(is_apple_podcasts_platform("https://example.com/listen", "Apple Podcasts"));
    assert!(!is_apple_podcasts_platform("https://podcasts.apple.com.evil.example/id1", "Show"));
    assert!(!is_apple_podcasts_platform("https://www.xiaoyuzhoufm.com/podcast/1", "小宇宙"));
  }

  #[test]
  fn collects_valid_subscribe_platforms_with_language_fallback() {
    let settings = app_core::settings::PodcastSettings {
      platforms: vec![
        app_core::settings::PodcastPlatformLink {
          label: "Apple Podcasts".to_string(),
          label_en: None,
          url: "https://podcasts.apple.com/podcast/id6852631433".to_string(),
        },
        app_core::settings::PodcastPlatformLink {
          label: "小宇宙".to_string(),
          label_en: Some("Xiaoyuzhou".to_string()),
          url: "https://www.xiaoyuzhoufm.com/podcast/123".to_string(),
        },
        app_core::settings::PodcastPlatformLink {
          label: "Bad".to_string(),
          label_en: None,
          url: "javascript:alert(1)".to_string(),
        },
      ],
    };

    let zh = collect_subscribe_platforms(&settings, Language::Zh);
    assert_eq!(zh.len(), 2);
    assert!(zh[0].is_apple);
    assert_eq!(zh[0].label, "Apple Podcasts");
    assert!(!zh[1].is_apple);
    assert_eq!(zh[1].label, "小宇宙");

    let en = collect_subscribe_platforms(&settings, Language::En);
    assert_eq!(en[1].label, "Xiaoyuzhou");
  }

  #[test]
  fn category_tone_is_deterministic_normalized_and_static() {
    let a = category_tone("Paper Deep Dive");
    let b = category_tone("  paper deep dive  ");
    assert_eq!(a, b);
    assert_eq!(category_tone("论文精读"), category_tone(" 论文精读 "));
    for tone in CATEGORY_PALETTE {
      assert!(tone.badge.contains("dark:"), "badge must include dark variant");
      assert!(tone.active.contains("dark:"), "active must include dark variant");
      assert!(tone.dot.contains("dark:"), "dot must include dark variant");
    }
  }

  #[test]
  fn collects_categories_and_tags_sorted_by_frequency_desc() {
    let eps = vec![
      ep(3, "ep-3", Some("论文精读"), &["语音安全", "AI"]),
      ep(2, "ep-2", Some("论文精读"), &["视觉表征", "AI"]),
      ep(1, "ep-1", Some("Rust 实战"), &["异步", "AI"]),
    ];
    let cats = collect_category_counts(&eps);
    assert_eq!(cats, vec![("论文精读".to_string(), 2), ("Rust 实战".to_string(), 1)]);

    let all_tags = collect_tag_counts(&eps, None);
    assert_eq!(all_tags[0], ("AI".to_string(), 3));
    assert_eq!(all_tags.len(), 4);

    let scoped_tags = collect_tag_counts(&eps, Some("Rust 实战"));
    assert_eq!(scoped_tags, vec![("AI".to_string(), 1), ("异步".to_string(), 1)]);
  }

  #[test]
  fn filters_episodes_by_category_and_tag_combination() {
    let eps = vec![
      ep(3, "ep-3", Some("论文精读"), &["语音安全", "AI"]),
      ep(2, "ep-2", Some("论文精读"), &["视觉表征"]),
      ep(1, "ep-1", Some("Rust 实战"), &["AI"]),
    ];
    assert_eq!(filter_episodes(&eps, None, None).len(), 3);
    assert_eq!(filter_episodes(&eps, Some("论文精读"), None).len(), 2);
    assert_eq!(filter_episodes(&eps, None, Some("AI")).len(), 2);
    let combined = filter_episodes(&eps, Some("论文精读"), Some("AI"));
    assert_eq!(combined.len(), 1);
    assert_eq!(combined[0].slug, "ep-3");
  }

  #[test]
  fn visible_tags_collapses_tail_while_retaining_active_tag() {
    let tags: Vec<(String, usize)> = (1..=10).map(|i| (format!("tag-{i:02}"), 11 - i)).collect();
    let (shown, hidden) = visible_tags(&tags, None, false, 8);
    assert_eq!(shown.len(), 8);
    assert_eq!(hidden, 2);

    // Selecting a collapsed tail tag keeps it visible alongside the top 8.
    let (shown_active, hidden_active) = visible_tags(&tags, Some("tag-10"), false, 8);
    assert_eq!(shown_active.len(), 9);
    assert!(shown_active.iter().any(|(t, _)| t == "tag-10"));
    assert_eq!(hidden_active, 1);

    let (shown_all, hidden_all) = visible_tags(&tags, None, true, 8);
    assert_eq!(shown_all.len(), 10);
    assert_eq!(hidden_all, 0);
  }
}
