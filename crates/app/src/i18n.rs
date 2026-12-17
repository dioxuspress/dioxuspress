use dioxus::prelude::*;

pub use app_core::i18n::Language;

pub fn use_i18n() -> Signal<Language> {
  use_context::<Signal<Language>>()
}

/// Use the first decoded query value and first matching cookie, as in the browser.
#[cfg(feature = "server")]
pub(crate) fn request_language(uri: &axum::http::Uri, headers: &axum::http::HeaderMap) -> Language {
  let query = uri.query().and_then(|raw| {
    form_urlencoded::parse(raw.as_bytes()).find_map(|(key, val)| (key == "lang").then_some(val))
  });
  let cookie = headers
    .get_all(axum::http::header::COOKIE)
    .iter()
    .filter_map(|value| value.to_str().ok())
    .flat_map(|raw| raw.split(';'))
    .find_map(|part| part.trim().strip_prefix(LANG_COOKIE)?.strip_prefix('='));
  pick_language(query.as_deref(), cookie)
}

/// `?lang=` > `site_lang` cookie > 站点默认语言。SSR 与 hydration 用同一规则，不再先中文后切。
pub fn init_i18n() {
  use_context_provider(|| Signal::new(initial_language()));
}

/// LangPicker 写入的 cookie 名
pub const LANG_COOKIE: &str = "site_lang";

/// 当前请求的 `lang` 查询参数与 `site_lang` cookie：服务端读请求，浏览器读 location / document.cookie。
fn initial_language() -> Language {
  #[cfg(feature = "server")]
  {
    use dioxus::fullstack::FullstackContext;
    let default_lang = app_core::settings::SiteConfig::active().default_language_enum();
    let Some(ctx) = FullstackContext::current() else { return default_lang };
    let parts = ctx.parts_mut();
    parts
      .extensions
      .get::<Language>()
      .copied()
      .unwrap_or_else(|| request_language(&parts.uri, &parts.headers))
  }
  #[cfg(not(feature = "server"))]
  {
    let query = widgets::browser::query_param("lang");
    if let Some(code @ ("en" | "zh")) = query.as_deref() {
      widgets::browser::set_cookie(LANG_COOKIE, code, 31_536_000);
    }
    pick_language(query.as_deref(), widgets::browser::cookie(LANG_COOKIE).as_deref())
  }
}

/// `?lang=` 优先，其次 cookie，最后回退到 `site.json::default_language`；只认 `en` / `zh`。
pub fn pick_language(query: Option<&str>, cookie: Option<&str>) -> Language {
  pick_language_with_default(
    query,
    cookie,
    app_core::settings::SiteConfig::active().default_language_enum(),
  )
}

pub fn pick_language_with_default(
  query: Option<&str>,
  cookie: Option<&str>,
  default_lang: Language,
) -> Language {
  let parse = |v: Option<&str>| match v {
    Some("en") => Some(Language::En),
    Some("zh") => Some(Language::Zh),
    _ => None,
  };
  parse(query).or(parse(cookie)).unwrap_or(default_lang)
}

/// 同步翻译。委托给 `app_core::i18n::t`（字典来自 `assets/i18n/{zh,en}.ftl`，
/// 编译期内嵌）。所有 key 维护在配置文件里，这里只做转发。
pub fn t(lang: Language, key: &str) -> String {
  app_core::i18n::t(lang, key)
}

#[cfg(test)]
mod tests {
  use super::{pick_language, pick_language_with_default, Language};

  #[test]
  fn query_beats_cookie_and_unknown_values_are_ignored() {
    assert_eq!(pick_language(Some("en"), Some("zh")), Language::En);
    assert_eq!(pick_language(Some("zh"), Some("en")), Language::Zh);
    assert_eq!(pick_language(None, Some("en")), Language::En);
    assert_eq!(pick_language(Some("fr"), Some("en")), Language::En);
    assert_eq!(pick_language(None, None), Language::Zh);
    assert_eq!(pick_language_with_default(None, None, Language::En), Language::En);
  }
}
