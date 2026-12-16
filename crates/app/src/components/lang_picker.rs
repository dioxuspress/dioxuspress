//! 单击直切语言按钮（LangPicker）。
//!
//! 当前站点为中英双语（`Language::Zh` / `Language::En`），点击一次直接切换到
//! 另一种语言，按钮显示目标语言短标（中文下显示 `EN`，英文下显示 `中文`），
//! 并同步更新 `site_lang` cookie、`<html lang>` 以及地址栏中已有的 `?lang=` 参数。

use dioxus::prelude::*;

use crate::i18n::{use_i18n, Language, LANG_COOKIE as LANG_COOKIE_NAME};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SwitchTarget {
  lang: Language,
  cookie_code: &'static str,
  html_lang: &'static str,
  label: &'static str,
  aria_label: &'static str,
}

fn switch_target(current: Language) -> SwitchTarget {
  match current {
    Language::Zh => SwitchTarget {
      lang: Language::En,
      cookie_code: "en",
      html_lang: "en",
      label: "EN",
      aria_label: "Switch to English",
    },
    Language::En => SwitchTarget {
      lang: Language::Zh,
      cookie_code: "zh",
      html_lang: "zh-CN",
      label: "中文",
      aria_label: "切换到中文",
    },
  }
}

/// 单击语言切换按钮：展示目标语言短标，点一下立即切换。
#[component]
pub fn LangPicker() -> Element {
  let mut lang = use_i18n();
  let target = switch_target(lang());

  rsx! {
    button {
      r#type: "button",
      class: "inline-flex items-center gap-1 px-2 py-1.5 rounded-md hover:bg-accent text-muted-foreground hover:text-foreground transition-colors text-xs font-semibold whitespace-nowrap shrink-0 cursor-pointer",
      title: "{target.aria_label}",
      "aria-label": "{target.aria_label}",
      onclick: move |_| {
        let next = switch_target(lang());
        let default_code =
          app_core::settings::SiteConfig::active().default_language_enum().pick("zh", "en");
        lang.set(next.lang);
        widgets::browser::set_cookie(LANG_COOKIE_NAME, next.cookie_code, 31_536_000);
        widgets::browser::set_document_lang(next.html_lang);
        widgets::browser::sync_lang_query_param(next.cookie_code, default_code);
      },
      svg {
        class: "w-4 h-4 shrink-0",
        fill: "none",
        stroke: "currentColor",
        view_box: "0 0 24 24",
        "aria-hidden": "true",
        path {
          stroke_linecap: "round",
          stroke_linejoin: "round",
          stroke_width: "2",
          d: "M3 5h12M9 3v2m1.048 9.5A18.022 18.022 0 016.412 9m6.088 9h7M11 21l5-10 5 10M12.751 5C11.783 10.77 8.07 15.61 3 18.129"
        }
      }
      span { "{target.label}" }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn single_click_target_toggles_between_zh_and_en() {
    let to_en = switch_target(Language::Zh);
    assert_eq!(to_en.lang, Language::En);
    assert_eq!(to_en.cookie_code, "en");
    assert_eq!(to_en.html_lang, "en");
    assert_eq!(to_en.label, "EN");

    let to_zh = switch_target(Language::En);
    assert_eq!(to_zh.lang, Language::Zh);
    assert_eq!(to_zh.cookie_code, "zh");
    assert_eq!(to_zh.html_lang, "zh-CN");
    assert_eq!(to_zh.label, "中文");
  }
}
