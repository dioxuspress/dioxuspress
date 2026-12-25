use std::cmp::Reverse;
use std::collections::HashMap;

use crate::server::{get_episode_by_id, list_episodes, Episode};
use app_core::i18n::{t, Language};
use dioxus::prelude::try_use_context;
use dioxus::prelude::*;
use dioxus_shadcn::{
  badge_class, card_class, Alert, AlertDescription, AlertVariant, BadgeVariant, Button, ButtonSize,
  ButtonVariant, Empty, EmptyDescription, Spinner, SpinnerSize,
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

#[component]
fn LocalSectionTitle(title: String, subtitle: Option<String>) -> Element {
  rsx! {
      div { class: "text-center mb-8",
          h1 { class: "text-3xl font-bold tracking-tight text-foreground sm:text-4xl", "{title}" }
          if let Some(s) = subtitle {
              p { class: "mt-3 text-base sm:text-lg leading-7 text-muted-foreground max-w-2xl mx-auto", "{s}" }
          }
      }
  }
}

/// Resolve the active episode from user selection, route deep-link slug, or first item.
fn resolve_active_episode<'a>(
  episodes: &'a [Episode],
  selected_id: Option<i32>,
  initial_slug: Option<&str>,
) -> Option<&'a Episode> {
  selected_id
    .and_then(|id| episodes.iter().find(|e| e.id == id))
    .or_else(|| initial_slug.and_then(|slug| episodes.iter().find(|e| e.slug == slug)))
    .or_else(|| episodes.first())
}

/// Main podcast page. Episodes are pre-fetched on the server via `use_server_future`
/// so SSR HTML includes the active episode metadata and listing immediately.
/// `initial_slug` supports `/podcast/:slug` deep links; `footer` is injected by the host app.
#[component]
pub fn PodcastPage(#[props(default)] initial_slug: Option<String>, footer: Element) -> Element {
  let lang = use_language_ctx();
  rsx! {
      section { class: "py-12 bg-[var(--color-bg)] transition-colors duration-300",
          LocalContainer {
              LocalSectionTitle {
                  title: t(lang, "podcast.title"),
                  subtitle: Some(t(lang, "podcast.subtitle")),
              }
              SuspenseBoundary {
                  fallback: |_| rsx! {
                      div { class: "flex items-center justify-center py-20",
                          Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                      }
                  },
                  PodcastBody { initial_slug }
              }
              div { class: "mx-auto max-w-2xl", {footer} }
          }
      }
  }
}

/// Top filter bar + theme-adaptive player card + episode list.
#[component]
fn PodcastBody(#[props(default)] initial_slug: Option<String>) -> Element {
  let lang = use_language_ctx();
  let episodes_res =
    use_server_future(|| async move { list_episodes().await.unwrap_or_default() })?;
  let episodes: Vec<Episode> = episodes_res().unwrap_or_default();
  // Scope manual selection to the active route slug so SPA navigation to another `/podcast/:slug` resets cleanly.
  let mut selected = use_signal::<Option<(Option<String>, i32)>>(|| None);
  let mut is_playing = use_signal(|| false);
  let mut active_category = use_signal::<Option<String>>(|| None);
  let mut active_tag = use_signal::<Option<String>>(|| None);
  let mut all_tags_open = use_signal(|| false);
  let mut current_page = use_signal::<Option<usize>>(|| None);

  let selected_id = selected().and_then(|(slug_ctx, id)| (slug_ctx == initial_slug).then_some(id));
  let matched_initial =
    initial_slug.as_deref().and_then(|slug| episodes.iter().find(|e| e.slug == slug));
  let current_episode: Option<Episode> =
    resolve_active_episode(&episodes, selected_id, initial_slug.as_deref()).cloned();

  let (meta_title, meta_desc, meta_path) = match matched_initial {
    Some(ep) => (
      format!("{} · {}", ep.title, t(lang, "podcast.title")),
      if ep.description.is_empty() { t(lang, "podcast.subtitle") } else { ep.description.clone() },
      format!("/podcast/{}", ep.slug),
    ),
    None => (t(lang, "podcast.title"), t(lang, "podcast.subtitle"), "/podcast".to_string()),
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
      widgets::PageMeta {
          title: meta_title,
          description: meta_desc,
          path: meta_path,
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

                              h2 { class: "text-2xl md:text-3xl font-bold tracking-tight text-foreground leading-snug",
                                  "{active.title}"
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

                  // ── Right column: Episode list with category badges and topic previews ──
                  div { class: card_class("lg:sticky lg:top-20 rounded-2xl shadow-none flex flex-col"),
                      div { class: "flex items-center justify-between px-5 pt-5 pb-3",
                          h3 { class: "text-sm font-semibold text-foreground",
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
                                  let ep_id = episode.id;
                                  let click_slug = initial_slug.clone();
                                  let is_active_ep = active.id == episode.id;
                                  let indicator_class = if is_active_ep && is_playing() {
                                      "bg-primary animate-pulse"
                                  } else if is_active_ep {
                                      "bg-primary"
                                  } else {
                                      "bg-muted-foreground/35"
                                  };
                                  rsx! {
                                      button {
                                          key: "{episode.id}",
                                          r#type: "button",
                                          onclick: move |_| {
                                              if active.id != ep_id {
                                                  is_playing.set(false);
                                              }
                                              selected.set(Some((click_slug.clone(), ep_id)));
                                          },
                                          class: format_args!(
                                              "w-full text-left px-5 py-4 transition-colors cursor-pointer {}",
                                              if is_active_ep {
                                                  "bg-primary/10"
                                              } else {
                                                  "hover:bg-muted/60"
                                              }
                                          ),
                                          div { class: "flex items-start gap-3",
                                              div { class: "mt-1.5 shrink-0 w-2 h-2 rounded-full {indicator_class}" }
                                              div { class: "flex-auto min-w-0",
                                                  h4 { class: format_args!(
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
    }
  }

  #[test]
  fn resolves_episode_by_selection_then_deeplink_then_first() {
    let eps = vec![ep(3, "ep-3", None, &[]), ep(2, "ep-2", None, &[]), ep(1, "ep-1", None, &[])];
    assert_eq!(resolve_active_episode(&eps, None, None).map(|e| e.slug.as_str()), Some("ep-3"));
    assert_eq!(
      resolve_active_episode(&eps, None, Some("ep-2")).map(|e| e.slug.as_str()),
      Some("ep-2")
    );
    assert_eq!(
      resolve_active_episode(&eps, Some(1), Some("ep-2")).map(|e| e.slug.as_str()),
      Some("ep-1")
    );
    assert_eq!(
      resolve_active_episode(&eps, None, Some("missing")).map(|e| e.slug.as_str()),
      Some("ep-3")
    );
    assert!(resolve_active_episode(&[], None, Some("ep-1")).is_none());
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
