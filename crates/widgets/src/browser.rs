//! 浏览器操作的 web-sys 实现（B1 / SEC-07）。
//!
//! 站点 CSP 不含 `'unsafe-eval'`。`document::eval` 用 `new Function` 执行脚本，
//! 被拦截后 wasm 运行时直接崩溃；`document::Title` 在客户端同样走 eval。这里用
//! web-sys 直接调用替代，`crates/app/tests/csp_no_eval.rs` 防止它们回到源码里。
//!
//! 非 wasm 目标（SSR、单测）上：读操作返回 `None` / 默认值，写操作什么也不做。
//! 这些函数只应在事件回调、`use_effect` 或 `spawn` 里调用。

use dioxus::prelude::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, JsCast, JsValue};

#[cfg(target_arch = "wasm32")]
fn document() -> Option<web_sys::Document> {
  web_sys::window()?.document()
}

#[cfg(target_arch = "wasm32")]
fn html_document() -> Option<web_sys::HtmlDocument> {
  document()?.dyn_into::<web_sys::HtmlDocument>().ok()
}

#[cfg(target_arch = "wasm32")]
fn local_storage() -> Option<web_sys::Storage> {
  web_sys::window()?.local_storage().ok()?
}

/// 整页跳转到 `url`。
pub fn navigate(url: &str) {
  #[cfg(target_arch = "wasm32")]
  if let Some(w) = web_sys::window() {
    let _ = w.location().set_href(url);
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = url;
}

/// 以 POST 整页提交到 `url`（无表单字段），用于登出这类有副作用、不能用 GET 的跳转。
pub fn post_navigate(url: &str) {
  #[cfg(target_arch = "wasm32")]
  {
    let submit = || -> Option<()> {
      let doc = document()?;
      let form = doc.create_element("form").ok()?.dyn_into::<web_sys::HtmlFormElement>().ok()?;
      form.set_method("post");
      form.set_action(url);
      doc.body()?.append_child(&form).ok()?;
      form.submit().ok()
    };
    let _ = submit();
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = url;
}

/// 重新加载当前页。
pub fn reload() {
  #[cfg(target_arch = "wasm32")]
  if let Some(w) = web_sys::window() {
    let _ = w.location().reload();
  }
}

/// 读取 cookie，值按 `decodeURIComponent` 解码。
pub fn cookie(name: &str) -> Option<String> {
  #[cfg(target_arch = "wasm32")]
  {
    let all = html_document()?.cookie().ok()?;
    let raw = all.split("; ").find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))?;
    js_sys::decode_uri_component(raw).ok().map(String::from)
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = name;
    None
  }
}

/// 写一个 `path=/; samesite=lax` 的 cookie，值经 `encodeURIComponent`；
/// `max_age_secs = 0` 即删除。
pub fn set_cookie(name: &str, value: &str, max_age_secs: u32) {
  #[cfg(target_arch = "wasm32")]
  if let Some(doc) = html_document() {
    let value = String::from(js_sys::encode_uri_component(value));
    let _ =
      doc.set_cookie(&format!("{name}={value}; path=/; max-age={max_age_secs}; samesite=lax"));
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = (name, value, max_age_secs);
}

/// `localStorage.getItem(key)`；存储不可用（隐私模式等）时为 `None`。
pub fn storage_get(key: &str) -> Option<String> {
  #[cfg(target_arch = "wasm32")]
  {
    local_storage()?.get_item(key).ok()?
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = key;
    None
  }
}

/// `localStorage.setItem(key, value)`，失败静默。
pub fn storage_set(key: &str, value: &str) {
  #[cfg(target_arch = "wasm32")]
  if let Some(s) = local_storage() {
    let _ = s.set_item(key, value);
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = (key, value);
}

/// 当前 URL 的查询参数。
pub fn query_param(name: &str) -> Option<String> {
  #[cfg(target_arch = "wasm32")]
  {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(name)
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = name;
    None
  }
}

/// 从 URL 查询串中移除指定参数，保留其余参数顺序；若查询串不含该参数则返回 `None`。
pub fn remove_query_param_from_search(search: &str, name: &str) -> Option<String> {
  let raw = search.strip_prefix('?').unwrap_or(search);
  if raw.is_empty() || name.is_empty() {
    return None;
  }
  let mut removed = false;
  let mut kept: Vec<&str> = Vec::new();
  for pair in raw.split('&') {
    if pair.is_empty() {
      continue;
    }
    let key = pair.split_once('=').map_or(pair, |(k, _)| k);
    if key == name {
      removed = true;
    } else {
      kept.push(pair);
    }
  }
  if !removed {
    return None;
  }
  Some(if kept.is_empty() { String::new() } else { format!("?{}", kept.join("&")) })
}

/// 通过 `history.replaceState` 移除当前地址栏中指定的 query 参数（保留路径、其余 query 与 `#hash`）。
pub fn strip_query_param(name: &str) {
  #[cfg(target_arch = "wasm32")]
  if let Some(w) = web_sys::window() {
    let loc = w.location();
    let Ok(search) = loc.search() else { return };
    let Some(new_search) = remove_query_param_from_search(&search, name) else { return };
    let pathname = loc.pathname().unwrap_or_else(|_| "/".to_string());
    let hash = loc.hash().unwrap_or_default();
    let next_url = format!("{pathname}{new_search}{hash}");
    if let Ok(history) = w.history() {
      let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&next_url));
    }
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = name;
}

/// 当查询串里已包含 `lang=` 参数时，按目标语言同步它：
/// - 切回站点默认语言时移除 `lang` 参数，还原规范无参 URL；
/// - 切到非默认语言时更新为 `lang=<next_code>`；
/// - 原查询串没有 `lang=` 时返回 `None`（不改写 URL，由 cookie 持久化即可）。
///
/// 其余查询参数保持原样与顺序，不重新编码。
pub fn rewrite_lang_search(search: &str, next_code: &str, default_code: &str) -> Option<String> {
  let raw = search.strip_prefix('?').unwrap_or(search);
  if raw.is_empty() {
    return None;
  }
  let mut saw_lang = false;
  let mut kept: Vec<String> = Vec::new();
  let mut replaced = false;
  for pair in raw.split('&') {
    if pair.is_empty() {
      continue;
    }
    let key = pair.split_once('=').map_or(pair, |(k, _)| k);
    if key == "lang" {
      saw_lang = true;
      if next_code != default_code && !replaced {
        kept.push(format!("lang={next_code}"));
        replaced = true;
      }
    } else {
      kept.push(pair.to_string());
    }
  }
  if !saw_lang {
    return None;
  }
  let next_search = if kept.is_empty() { String::new() } else { format!("?{}", kept.join("&")) };
  let normalized_current = format!("?{raw}");
  if next_search == normalized_current {
    None
  } else {
    Some(next_search)
  }
}

/// 更新 `<html lang="...">`，使客户端切换语言后无障碍与字形渲染立即同步。
pub fn set_document_lang(lang_tag: &str) {
  #[cfg(target_arch = "wasm32")]
  if let Some(el) = document().and_then(|d| d.document_element()) {
    let _ = el.set_attribute("lang", lang_tag);
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = lang_tag;
}

/// 若当前地址栏带有 `?lang=` 参数，使用 `history.replaceState` 同步或移除它，
/// 防止切换语言后刷新页面被旧 `?lang=` 覆盖回原语言（保留路径、其余 query 与 `#hash`）。
pub fn sync_lang_query_param(next_code: &str, default_code: &str) {
  #[cfg(target_arch = "wasm32")]
  if let Some(w) = web_sys::window() {
    let loc = w.location();
    let Ok(search) = loc.search() else { return };
    let Some(new_search) = rewrite_lang_search(&search, next_code, default_code) else { return };
    let pathname = loc.pathname().unwrap_or_else(|_| "/".to_string());
    let hash = loc.hash().unwrap_or_default();
    let next_url = format!("{pathname}{new_search}{hash}");
    if let Ok(history) = w.history() {
      let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&next_url));
    }
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = (next_code, default_code);
}

/// 读取 `<meta name="...">` 的 `content` 属性（用于零编译镜像水合阶段读取 SSR 注入的配置快照）。
pub fn meta_content(name: &str) -> Option<String> {
  #[cfg(target_arch = "wasm32")]
  {
    let selector = format!("meta[name='{name}']");
    document()?.query_selector(&selector).ok()??.get_attribute("content")
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = name;
    None
  }
}

/// 设置 `document.title`。页面里用 [`PageTitle`]，它在服务端也能输出 `<title>`。
pub fn set_title(title: &str) {
  #[cfg(target_arch = "wasm32")]
  if let Some(doc) = document() {
    doc.set_title(title);
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = title;
}

/// 给 `<html>`（`root = true`）或 `<body>` 加 / 去一个 class。
pub fn set_class(root: bool, class: &str, on: bool) {
  #[cfg(target_arch = "wasm32")]
  {
    let el =
      document().and_then(|d| if root { d.document_element() } else { d.body().map(Into::into) });
    if let Some(el) = el {
      let list = el.class_list();
      let _ = if on { list.add_1(class) } else { list.remove_1(class) };
    }
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = (root, class, on);
}

/// 浏览器时区（IANA 名，如 `Asia/Shanghai`）；服务端或取不到时为 None。
pub fn time_zone() -> Option<String> {
  #[cfg(target_arch = "wasm32")]
  {
    let format = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &js_sys::Object::new());
    js_sys::Reflect::get(&format.resolved_options(), &"timeZone".into()).ok()?.as_string()
  }
  #[cfg(not(target_arch = "wasm32"))]
  None
}

/// 用户的暗色偏好：`localStorage.theme`，没有则跟随系统。
pub fn dark_mode_preference() -> bool {
  #[cfg(target_arch = "wasm32")]
  {
    match storage_get("theme").as_deref() {
      Some(theme) => theme == "dark",
      None => web_sys::window()
        .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
        .is_some_and(|m| m.matches()),
    }
  }
  #[cfg(not(target_arch = "wasm32"))]
  false
}

/// 切换暗色模式并记住选择（`<html class="dark">` + `localStorage.theme`）。
pub fn set_dark_mode(dark: bool) {
  set_class(true, "dark", dark);
  storage_set("theme", if dark { "dark" } else { "light" });
}

/// 对所有匹配 `selector` 的元素：`apply` 时以 `!important` 写入这些内联样式，
/// 否则移除它们。
pub fn set_inline_styles(selector: &str, styles: &[(&str, &str)], apply: bool) {
  #[cfg(target_arch = "wasm32")]
  {
    let Some(nodes) = document().and_then(|d| d.query_selector_all(selector).ok()) else {
      return;
    };
    for i in 0..nodes.length() {
      let Some(el) = nodes.item(i).and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok()) else {
        continue;
      };
      let style = el.style();
      for (prop, value) in styles {
        let _ = if apply {
          style.set_property_with_priority(prop, value, "important")
        } else {
          style.remove_property(prop).map(|_| ())
        };
      }
    }
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = (selector, styles, apply);
}

/// 调用页面脚本暴露的全局函数 `window[object][method](arg)`；`arg_json` 用
/// `JSON.parse` 解析（不是 eval）。对象或方法不存在、调用抛错时返回 `false`。
pub fn call_global(object: &str, method: &str, arg_json: Option<&str>) -> bool {
  #[cfg(target_arch = "wasm32")]
  {
    let call = || -> Option<()> {
      let window: JsValue = web_sys::window()?.into();
      let obj = js_sys::Reflect::get(&window, &object.into()).ok()?;
      let func =
        js_sys::Reflect::get(&obj, &method.into()).ok()?.dyn_into::<js_sys::Function>().ok()?;
      let arg = match arg_json {
        Some(json) => js_sys::JSON::parse(json).ok()?,
        None => JsValue::UNDEFINED,
      };
      func.call1(&obj, &arg).ok().map(|_| ())
    };
    call().is_some()
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = (object, method, arg_json);
    false
  }
}

/// `window[name] = JSON.parse(json)`，供页面脚本加载后自取。
pub fn set_global_json(name: &str, json: &str) {
  #[cfg(target_arch = "wasm32")]
  if let (Some(w), Ok(value)) = (web_sys::window(), js_sys::JSON::parse(json)) {
    let _ = js_sys::Reflect::set(&w, &name.into(), &value);
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = (name, json);
}

/// 当前页面的 `origin`（如 `https://example.com`）；服务端或取不到时返回 `None`。
pub fn location_origin() -> Option<String> {
  #[cfg(target_arch = "wasm32")]
  {
    web_sys::window()?.location().origin().ok().filter(|s| !s.is_empty() && s != "null")
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    None
  }
}

/// 写入剪贴板；浏览器拒绝（无权限、非安全上下文）时返回 `false`。
pub async fn copy_text(text: &str) -> bool {
  #[cfg(target_arch = "wasm32")]
  {
    let Some(w) = web_sys::window() else { return false };
    // 非安全上下文或内嵌浏览器可能完全不提供 Clipboard API。
    let clipboard = w.navigator().clipboard();
    if clipboard.is_null_or_undefined() {
      return false;
    }
    let promise = clipboard.write_text(text);
    wasm_bindgen_futures::JsFuture::from(promise).await.is_ok()
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = text;
    false
  }
}

/// 基于 `setTimeout` 的异步等待。
pub async fn sleep_ms(ms: i32) {
  #[cfg(target_arch = "wasm32")]
  {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
      if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
      }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
  }
  #[cfg(not(target_arch = "wasm32"))]
  let _ = ms;
}

/// 文档级 `keydown` 监听，被 drop 时移除。
pub struct KeyListener {
  #[cfg(target_arch = "wasm32")]
  closure: Closure<dyn FnMut(web_sys::KeyboardEvent)>,
}

/// 注册文档级 `keydown` 监听。`handler(key, ctrl_or_meta)` 返回 `true` 时
/// 阻止浏览器默认行为。
pub fn on_document_keydown(handler: impl FnMut(&str, bool) -> bool + 'static) -> KeyListener {
  #[cfg(target_arch = "wasm32")]
  {
    let mut handler = handler;
    let closure =
      Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
        if handler(&e.key(), e.ctrl_key() || e.meta_key()) {
          e.prevent_default();
        }
      });
    if let Some(doc) = document() {
      let _ = doc.add_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref());
    }
    KeyListener { closure }
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = handler;
    KeyListener {}
  }
}

impl Drop for KeyListener {
  fn drop(&mut self) {
    #[cfg(target_arch = "wasm32")]
    if let Some(doc) = document() {
      let _ =
        doc.remove_event_listener_with_callback("keydown", self.closure.as_ref().unchecked_ref());
    }
  }
}

/// 窗口 `scroll` 监听，被 drop 时移除。
pub struct ScrollListener {
  #[cfg(target_arch = "wasm32")]
  closure: Closure<dyn FnMut()>,
}

/// 注册窗口 `scroll` 监听。
pub fn on_window_scroll(handler: impl FnMut() + 'static) -> ScrollListener {
  #[cfg(target_arch = "wasm32")]
  {
    let closure = Closure::<dyn FnMut()>::new(handler);
    if let Some(w) = web_sys::window() {
      let _ = w.add_event_listener_with_callback("scroll", closure.as_ref().unchecked_ref());
    }
    ScrollListener { closure }
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = handler;
    ScrollListener {}
  }
}

impl Drop for ScrollListener {
  fn drop(&mut self) {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
      let _ =
        w.remove_event_listener_with_callback("scroll", self.closure.as_ref().unchecked_ref());
    }
  }
}

/// 查询当前浏览器视口是否匹配给定的 CSS 媒体查询（服务端与非 wasm 目标返回 `false`）。
pub fn match_media(query: &str) -> bool {
  #[cfg(target_arch = "wasm32")]
  {
    web_sys::window().and_then(|w| w.match_media(query).ok().flatten()).is_some_and(|m| m.matches())
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = query;
    false
  }
}

/// CSS 媒体查询 `change` 监听，被 drop 时自动移除。
pub struct MediaQueryListener {
  #[cfg(target_arch = "wasm32")]
  mql: Option<web_sys::MediaQueryList>,
  #[cfg(target_arch = "wasm32")]
  closure: Closure<dyn FnMut()>,
}

/// 监听 CSS 媒体查询变更（如浏览器窗口缩放跨过断点时自动折叠或恢复侧栏）。
pub fn on_media_query_change(
  query: &str,
  handler: impl FnMut(bool) + 'static,
) -> MediaQueryListener {
  #[cfg(target_arch = "wasm32")]
  {
    let mut handler = handler;
    let mql = web_sys::window().and_then(|w| w.match_media(query).ok().flatten());
    let mql_cb = mql.clone();
    let closure = Closure::<dyn FnMut()>::new(move || {
      if let Some(ref m) = mql_cb {
        handler(m.matches());
      }
    });
    if let Some(ref m) = mql {
      let _ = m.add_event_listener_with_callback("change", closure.as_ref().unchecked_ref());
    }
    MediaQueryListener { mql, closure }
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = (query, handler);
    MediaQueryListener {}
  }
}

impl Drop for MediaQueryListener {
  fn drop(&mut self) {
    #[cfg(target_arch = "wasm32")]
    if let Some(ref m) = self.mql {
      let _ =
        m.remove_event_listener_with_callback("change", self.closure.as_ref().unchecked_ref());
    }
  }
}

/// `ids` 里最后一个顶边已滚过视口顶部 `offset` 像素的元素；都没滚过时取第一个。
pub fn current_heading(ids: &[String], offset: f64) -> Option<String> {
  #[cfg(target_arch = "wasm32")]
  {
    let doc = document()?;
    let passed = ids.iter().rev().find(|id| {
      doc.get_element_by_id(id).is_some_and(|el| el.get_bounding_client_rect().top() <= offset)
    });
    passed.or(ids.first()).cloned()
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = (ids, offset);
    None
  }
}

/// 读取指定容器内首个 `<svg>` 元素的 `(outer_html, id_attr)`，用于将 Mermaid 已渲染的
/// 矢量图快照到全屏检视层；容器或 `<svg>` 尚未挂载时返回 `None`。
pub fn snapshot_child_svg(container_id: &str) -> Option<(String, Option<String>)> {
  #[cfg(target_arch = "wasm32")]
  {
    let container = document()?.get_element_by_id(container_id)?;
    let svg = container.query_selector("svg").ok()??;
    let id = svg.get_attribute("id").filter(|s| !s.is_empty());
    Some((svg.outer_html(), id))
  }
  #[cfg(not(target_arch = "wasm32"))]
  {
    let _ = container_id;
    None
  }
}

/// 页面标题。替代 `document::Title`：它在客户端经 eval 设置标题，严格 CSP 下会
/// 崩溃。服务端仍交给 Dioxus 文档输出 `<title>`（不经 eval），客户端在
/// effect 里用 web-sys 设置。与 `document::Title` 一样不渲染任何节点。
#[component]
pub fn PageTitle(title: String) -> Element {
  #[cfg(target_arch = "wasm32")]
  use_effect(use_reactive!(|title| set_title(&title)));
  #[cfg(not(target_arch = "wasm32"))]
  {
    let doc = use_hook(dioxus::document::document);
    use_hook(|| doc.set_title(title.clone()));
  }
  VNode::empty()
}

#[cfg(test)]
mod tests {
  use super::{remove_query_param_from_search, rewrite_lang_search};

  #[test]
  fn remove_query_param_strips_target_and_preserves_others() {
    assert_eq!(remove_query_param_from_search("", "checkout_order"), None);
    assert_eq!(remove_query_param_from_search("?lang=en", "checkout_order"), None);
    assert_eq!(
      remove_query_param_from_search("?checkout_order=RIE1", "checkout_order"),
      Some(String::new())
    );
    assert_eq!(
      remove_query_param_from_search("?lang=en&checkout_order=RIE1&tab=2", "checkout_order"),
      Some("?lang=en&tab=2".to_string())
    );
  }

  #[test]
  fn rewrite_lang_search_ignores_urls_without_lang_param() {
    assert_eq!(rewrite_lang_search("", "en", "zh"), None);
    assert_eq!(rewrite_lang_search("?topic=agents&page=2", "en", "zh"), None);
  }

  #[test]
  fn rewrite_lang_search_strips_lang_when_switching_to_default() {
    assert_eq!(rewrite_lang_search("?lang=en", "zh", "zh"), Some(String::new()));
    assert_eq!(
      rewrite_lang_search("?topic=agents&lang=en&page=2", "zh", "zh"),
      Some("?topic=agents&page=2".to_string())
    );
  }

  #[test]
  fn rewrite_lang_search_updates_lang_when_switching_to_non_default() {
    assert_eq!(rewrite_lang_search("?lang=zh", "en", "zh"), Some("?lang=en".to_string()));
    assert_eq!(
      rewrite_lang_search("?topic=agents&lang=zh&page=2", "en", "zh"),
      Some("?topic=agents&lang=en&page=2".to_string())
    );
    assert_eq!(rewrite_lang_search("?lang=en", "en", "zh"), None);
  }

  #[test]
  fn rewrite_lang_search_deduplicates_repeated_lang_params() {
    assert_eq!(rewrite_lang_search("?lang=zh&lang=zh", "en", "zh"), Some("?lang=en".to_string()));
    assert_eq!(rewrite_lang_search("?lang=en&lang=en", "zh", "zh"), Some(String::new()));
  }
}
