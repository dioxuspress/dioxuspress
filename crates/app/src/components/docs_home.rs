//! 文档站首页：站点配置驱动介绍和命令，真实文档目录提供章节直达入口。

use dioxus::prelude::*;
use dioxus::router::Link;
use module_docs::docs::render_volume_card;
use module_docs::server::list_doc_volumes;

use crate::components::home_sections::CommunityFeed;
use crate::components::view::Container;
use crate::i18n::{t, use_i18n};

fn is_external_href(href: &str) -> bool {
  href.starts_with("http://") || href.starts_with("https://") || href.starts_with("mailto:")
}

fn feature_icon(name: &str) -> Element {
  match name.trim() {
    "bolt" => rsx! {
      svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
        path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M13 10V3L4 14h7v7l9-11h-7z" }
      }
    },
    "book" => rsx! {
      svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
        path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M12 6.253v13m0-13C10.832 5.477 9.246 5 7.5 5S4.168 5.477 3 6.253v13C4.168 18.477 5.754 18 7.5 18s3.332.477 4.5 1.253m0-13C13.168 5.477 14.754 5 16.5 5c1.747 0 3.332.477 4.5 1.253v13C19.832 18.477 18.247 18 16.5 18c-1.746 0-3.332.477-4.5 1.253" }
      }
    },
    "layers" => rsx! {
      svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
        path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10" }
      }
    },
    "search" => rsx! {
      svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
        path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z" }
      }
    },
    "shield" => rsx! {
      svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
        path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M9 12l2 2 4-4m5.618-4.016A11.955 11.955 0 0112 2.944a11.955 11.955 0 01-8.618 3.04A12.02 12.02 0 003 9c0 5.591 3.824 10.29 9 11.622 5.176-1.332 9-6.03 9-11.622 0-1.042-.133-2.052-.382-3.016z" }
      }
    },
    "palette" => rsx! {
      svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
        path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M7 21a4 4 0 01-4-4V5a2 2 0 012-2h4a2 2 0 012 2v12a4 4 0 01-4 4zm0 0h12a2 2 0 002-2v-4a2 2 0 00-2-2h-2.343M11 7.343l1.657-1.657a2 2 0 012.828 0l2.829 2.829a2 2 0 010 2.828l-8.486 8.485M7 17h.01" }
      }
    },
    other if !other.is_empty() => rsx! { span { class: "text-base font-bold", "{other}" } },
    _ => rsx! {
      svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
        path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M5 13l4 4L19 7" }
      }
    },
  }
}

#[component]
fn DocsVolumePreview() -> Element {
  let lang = use_i18n();
  let lang_code = match lang() {
    app_core::i18n::Language::En => Some("en".to_string()),
    app_core::i18n::Language::Zh => Some("zh".to_string()),
  };
  let vols_res = use_server_future(use_reactive!(|lang_code| async move {
    list_doc_volumes(lang_code).await.unwrap_or_default()
  }))?;
  let Some(vols) = vols_res() else {
    return rsx! {};
  };
  if vols.is_empty() {
    return rsx! {};
  }

  rsx! {
    section { class: "border-y border-border bg-muted/60 py-9 sm:py-12",
      Container {
        div { class: "mb-6 flex flex-wrap items-baseline justify-between gap-x-4 gap-y-2",
          h2 { class: "text-2xl font-bold tracking-tight text-foreground",
            "{t(lang(), \"home.docs_volumes.title\")}"
          }
          Link {
            to: "/docs",
            class: "text-sm font-semibold text-[var(--color-primary)] hover:underline shrink-0",
            "{t(lang(), \"home.docs_volumes.all\")} →"
          }
        }

        div { class: "grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4",
          for vol in vols.iter().take(8) {
            {render_volume_card(vol, lang())}
          }
        }
      }
    }
  }
}

#[component]
fn InstallCommand(command: String) -> Element {
  let lang = use_i18n();
  let mut copied = use_signal(|| None::<bool>);

  rsx! {
    div { class: "min-w-0 rounded-2xl border border-white/10 bg-[#121d2c] text-slate-100 shadow-xl shadow-slate-950/10",
      div { class: "flex items-center justify-between gap-2 border-b border-white/10 py-1.5 pl-4 pr-2 sm:pl-6",
        span { class: "inline-flex items-center gap-2 text-sm font-medium",
          svg { "aria-hidden": "true", class: "size-5 text-cyan-300", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2",
            path { stroke_linecap: "round", stroke_linejoin: "round", d: "m4 6 6 6-6 6m9 0h7" }
          }
          "{t(lang(), \"hero.terminal\")}"
        }
        button {
          r#type: "button",
          class: "inline-flex min-h-10 items-center gap-2 rounded-lg px-3 text-sm text-slate-200 hover:bg-white/10 focus-visible:outline-2 focus-visible:outline-cyan-300",
          onclick: {
            let text = command.clone();
            move |_| {
              let text = text.clone();
              spawn(async move {
                let success = widgets::browser::copy_text(&text).await;
                copied.set(Some(success));
                if success {
                  widgets::browser::sleep_ms(2000).await;
                  if copied() == Some(true) {
                    copied.set(None);
                  }
                }
              });
            }
          },
          svg { "aria-hidden": "true", class: "size-4", fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
            path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z" }
          }
          span { "aria-live": "polite",
            if copied() == Some(true) {
              span { class: "text-emerald-300", "{t(lang(), \"hero.copied\")}" }
            } else {
              "{t(lang(), \"hero.copy_cmd\")}"
            }
          }
        }
      }
      pre { class: "select-all whitespace-pre-wrap px-3 py-5 font-mono text-xs leading-6 [overflow-wrap:anywhere] min-[365px]:px-5 min-[365px]:text-sm sm:px-7 sm:py-6 sm:text-base sm:leading-8",
        code { "{command}" }
      }
      div { role: "status",
        if copied() == Some(false) {
          p { class: "px-4 pb-4 text-sm text-amber-200", "{t(lang(), \"hero.copy_failed\")}" }
        }
      }
    }
  }
}

#[component]
pub fn DocsLanding(enabled: Vec<String>) -> Element {
  let lang = use_i18n();
  let site_cfg = app_core::settings::SiteConfig::active();

  let on = |id: &str| enabled.iter().any(|e| e == id);
  let on_docs = on("docs");
  let on_blog = on("blog");
  let on_forum = on("forum");

  let primary_cta: Option<(String, String)> =
    site_cfg.hero_primary_cta(lang()).map(|(txt, url)| (txt.to_string(), url.to_string())).or_else(
      || {
        if on_docs {
          Some((t(lang(), "hero.btn.docs"), "/docs".to_string()))
        } else {
          None
        }
      },
    );

  let secondary_cta: Option<(String, String)> = site_cfg
    .hero_secondary_cta(lang())
    .map(|(txt, url)| (txt.to_string(), url.to_string()))
    .or_else(|| site_cfg.github_repo_url().map(|u| ("GitHub".to_string(), u.to_string())));

  let install_cmd = site_cfg.hero_install_command();
  let layout = if install_cmd.is_some() {
    "grid items-center gap-8 lg:grid-cols-[1.1fr_1fr] lg:gap-14 xl:gap-20"
  } else {
    "max-w-3xl"
  };

  rsx! {
    section { class: "bg-background py-10 text-foreground sm:py-14 lg:py-20",
      Container {
        div { class: layout,
          div { class: "min-w-0 [overflow-wrap:anywhere]",
            if let Some(badge) = site_cfg.hero_badge(lang()) {
              p { class: "mb-4 flex items-center gap-2 text-sm font-semibold text-primary",
                span { "aria-hidden": "true", class: "h-0.5 w-6 bg-current" }
                "{badge}"
              }
            }
            h1 { class: "text-balance text-3xl min-[360px]:text-4xl font-extrabold leading-[1.15] tracking-tight sm:text-5xl xl:text-6xl",
              "{site_cfg.hero_title(lang())}"
            }
            p { class: "mt-5 max-w-xl text-pretty text-base leading-relaxed text-muted-foreground sm:text-lg sm:leading-relaxed",
              "{site_cfg.hero_subtitle(lang())}"
            }
            if primary_cta.is_some() || secondary_cta.is_some() {
              div { class: "mt-7 flex flex-wrap gap-3",
                for (action, style) in [
                  (primary_cta, "bg-primary text-primary-foreground hover:bg-primary/90"),
                  (secondary_cta, "border border-border bg-card text-card-foreground hover:bg-accent"),
                ] {
                  if let Some((txt, url)) = action {
                    if is_external_href(&url) {
                      a {
                        href: "{url}", target: "_blank", rel: "noopener noreferrer",
                        class: "inline-flex min-h-11 items-center justify-center rounded-lg px-5 py-2 text-sm font-semibold {style}",
                        "{txt}"
                      }
                    } else {
                      Link {
                        to: url,
                        class: "inline-flex min-h-11 items-center justify-center rounded-lg px-5 py-2 text-sm font-semibold {style}",
                        "{txt}"
                      }
                    }
                  }
                }
              }
            }
          }
          if let Some(cmd) = install_cmd {
            InstallCommand { command: cmd.to_string() }
          }
        }
      }
    }

    if on_docs {
      SuspenseBoundary { fallback: |_| VNode::empty(),
        DocsVolumePreview {}
      }
    }

    if !site_cfg.features.is_empty() {
      section { class: "bg-background py-10 sm:py-14",
        Container {
          h2 { class: "mb-7 text-2xl font-bold tracking-tight text-foreground", "{t(lang(), \"home.features.title\")}" }
          div { class: "grid grid-cols-1 gap-x-10 gap-y-8 md:grid-cols-2 lg:grid-cols-3",
            for (idx, item) in site_cfg.features.iter().enumerate() {
              if let Some(href) = item.href_or_none() {
                if is_external_href(href) {
                  a {
                    key: "feat-{idx}",
                    href: "{href}",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    class: "group block rounded-sm",
                    {render_feature_body(item, lang())}
                  }
                } else {
                  Link {
                    key: "feat-{idx}",
                    to: href.to_string(),
                    class: "group block rounded-sm",
                    {render_feature_body(item, lang())}
                  }
                }
              } else {
                div {
                  key: "feat-{idx}",
                  {render_feature_body(item, lang())}
                }
              }
            }
          }
        }
      }
    }

    if on_blog || on_forum {
      CommunityFeed { blog: on_blog, forum: on_forum }
    }
  }
}

fn render_feature_body(
  item: &app_core::settings::FeatureItem,
  lang: app_core::i18n::Language,
) -> Element {
  rsx! {
    h3 { class: "flex items-center gap-2 text-lg font-semibold text-foreground group-hover:text-primary",
      span { class: "shrink-0 text-primary", "aria-hidden": "true", {feature_icon(&item.icon)} }
      "{item.title_for(lang)}"
    }
    p { class: "mt-2 text-sm text-muted-foreground leading-relaxed",
      "{item.description_for(lang)}"
    }
  }
}
