use app_core::AuthProviderDisplay;
use dioxus::prelude::*;
use dioxus_shadcn::{
  Button, ButtonSize, ButtonVariant, Dialog, DialogClose, DialogContent, DialogDescription,
  DialogOverlay, DialogTitle, Input, Spinner,
};

use crate::i18n::{t, use_i18n, Language};
use crate::server::{get_auth_options, send_email_otp, verify_email_otp, AuthOptions};

pub(crate) fn format_server_error(err: &dioxus::fullstack::ServerFnError) -> String {
  let raw = err.to_string();
  raw
    .strip_prefix("error running server function: ")
    .or_else(|| raw.strip_prefix("Server error: "))
    .unwrap_or(&raw)
    .trim()
    .to_string()
}

pub(crate) fn start_resend_countdown(
  mut cooldown: Signal<u64>,
  mut generation: Signal<u64>,
  secs: u64,
) {
  let next_gen = generation.peek().wrapping_add(1);
  generation.set(next_gen);
  cooldown.set(secs);
  #[cfg(target_arch = "wasm32")]
  spawn(async move {
    loop {
      widgets::browser::sleep_ms(1000).await;
      if *generation.peek() != next_gen {
        break;
      }
      let cur = *cooldown.peek();
      if cur <= 1 {
        cooldown.set(0);
        break;
      }
      cooldown.set(cur - 1);
    }
  });
}

#[component]
pub fn AuthModal(show: Signal<bool>) -> Element {
  let lang = use_i18n();
  let mut session_user = crate::use_session_user();

  // Lazy-fetch auth options only after the dialog is opened once, avoiding an unnecessary
  // POST /api/auth/options round-trip on every anonymous page load.
  let mut options = use_signal::<Option<AuthOptions>>(|| None);
  let mut loading = use_signal(|| false);
  use_effect(move || {
    if !show() || options().is_some() || loading() {
      return;
    }
    loading.set(true);
    spawn(async move {
      let opts = get_auth_options()
        .await
        .unwrap_or(AuthOptions { email_enabled: false, oauth_providers: vec![] });
      options.set(Some(opts));
      loading.set(false);
    });
  });

  // Two-step passwordless email OTP state (kept across accidental modal close so users
  // switching to their mailbox don't lose step 2; cleared on sign-in or "Change email").
  let mut email_draft = use_signal(String::new);
  let mut sent_email = use_signal(String::new);
  let mut code_draft = use_signal(String::new);
  let mut code_sent = use_signal(|| false);
  let mut sending = use_signal(|| false);
  let mut verifying = use_signal(|| false);
  let mut error_msg = use_signal::<Option<String>>(|| None);
  let mut cooldown = use_signal(|| 0u64);
  let mut cooldown_gen = use_signal(|| 0u64);

  let loaded = options();
  let is_loading = loading() || loaded.is_none();
  let email_enabled = loaded.as_ref().is_some_and(|o| o.email_enabled);
  let provider_list = loaded.map(|o| o.oauth_providers).unwrap_or_default();
  let has_oauth = !provider_list.is_empty();

  let mut send_code = move || {
    let target = email_draft().trim().to_string();
    if target.is_empty() || sending() {
      return;
    }
    let lang_code = lang().pick("zh", "en").to_string();
    error_msg.set(None);
    sending.set(true);
    spawn(async move {
      match send_email_otp(target.clone(), Some(lang_code)).await {
        Ok(res) => {
          sent_email.set(target);
          code_draft.set(String::new());
          code_sent.set(true);
          start_resend_countdown(cooldown, cooldown_gen, res.cooldown_secs);
        }
        Err(err) => {
          error_msg.set(Some(format_server_error(&err)));
        }
      }
      sending.set(false);
    });
  };

  let resend_code = move |_| {
    let target = sent_email().trim().to_string();
    if target.is_empty() || sending() || cooldown() > 0 {
      return;
    }
    let lang_code = lang().pick("zh", "en").to_string();
    error_msg.set(None);
    sending.set(true);
    spawn(async move {
      match send_email_otp(target, Some(lang_code)).await {
        Ok(res) => {
          code_draft.set(String::new());
          start_resend_countdown(cooldown, cooldown_gen, res.cooldown_secs);
        }
        Err(err) => {
          error_msg.set(Some(format_server_error(&err)));
        }
      }
      sending.set(false);
    });
  };

  let mut verify_code = move || {
    let target = sent_email().trim().to_string();
    let code = code_draft().trim().to_string();
    if target.is_empty() || code.len() < 6 || verifying() {
      return;
    }
    let lang_code = lang().pick("zh", "en").to_string();
    error_msg.set(None);
    verifying.set(true);
    spawn(async move {
      match verify_email_otp(target, code, Some(lang_code)).await {
        Ok(user) => {
          session_user.set(Some(user));
          email_draft.set(String::new());
          sent_email.set(String::new());
          code_draft.set(String::new());
          code_sent.set(false);
          error_msg.set(None);
          cooldown_gen.with_mut(|g| *g = g.wrapping_add(1));
          cooldown.set(0);
          show.set(false);
        }
        Err(err) => {
          error_msg.set(Some(format_server_error(&err)));
        }
      }
      verifying.set(false);
    });
  };

  let subtitle = if email_enabled && !has_oauth {
    t(lang(), "auth.email_only_desc")
  } else {
    t(lang(), "auth.sign_in_desc")
  };

  rsx! {
      Dialog { open: show(), on_open_change: move |v| show.set(v),
          DialogOverlay { class: "z-[100] backdrop-blur-sm" }
          DialogContent { class: "z-[100] max-w-md gap-0 rounded-2xl p-8 shadow-2xl",
              DialogClose { class: "p-1",
                  svg { class: "w-5 h-5", fill: "none", stroke: "currentColor", view_box: "0 0 24 24", "aria-hidden": "true",
                      path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M6 18L18 6M6 6l12 12" }
                  }
                  span { class: "sr-only", "{t(lang(), \"auth.close\")}" }
              }

              div { class: "text-center mb-6",
                  DialogTitle { class: "text-2xl font-bold mb-2", "{t(lang(), \"auth.sign_in\")}" }
                  DialogDescription { "{subtitle}" }
              }

              if is_loading {
                  Spinner { class: "mx-auto my-6 border-t-primary" }
              } else {
                  if email_enabled {
                      div { class: "space-y-3",
                          if let Some(ref err) = error_msg() {
                              div {
                                  role: "alert",
                                  class: "rounded-lg border border-destructive/30 bg-destructive/10 px-3.5 py-2.5 text-xs text-destructive",
                                  "{err}"
                              }
                          }

                          if !code_sent() {
                              form {
                                  class: "space-y-3",
                                  onsubmit: move |e| {
                                      e.prevent_default();
                                      send_code();
                                  },
                                  Input {
                                      r#type: "email",
                                      autocomplete: "email",
                                      placeholder: t(lang(), "auth.email_placeholder"),
                                      value: email_draft(),
                                      disabled: sending(),
                                      on_value_change: move |v: String| {
                                          email_draft.set(v);
                                          if error_msg().is_some() {
                                              error_msg.set(None);
                                          }
                                      },
                                  }
                                  Button {
                                      r#type: "submit",
                                      class: "w-full rounded-xl h-11 font-semibold",
                                      loading: sending(),
                                      disabled: sending() || email_draft().trim().is_empty(),
                                      if sending() {
                                          "{t(lang(), \"auth.email_sending\")}"
                                      } else {
                                          "{t(lang(), \"auth.email_send_code\")}"
                                      }
                                  }
                              }
                              p { class: "text-center text-xs text-muted-foreground",
                                  "{t(lang(), \"auth.email_auto_register\")}"
                              }
                          } else {
                              div { class: "flex items-center justify-between gap-2 rounded-lg bg-muted/60 px-3 py-2 text-xs text-muted-foreground",
                                  span { class: "truncate",
                                      "{t(lang(), \"auth.email_sent_to\")} "
                                      strong { class: "text-foreground font-medium", "{sent_email()}" }
                                  }
                                  button {
                                      r#type: "button",
                                      class: "shrink-0 font-medium text-primary hover:underline cursor-pointer",
                                      onclick: move |_| {
                                          code_sent.set(false);
                                          code_draft.set(String::new());
                                          error_msg.set(None);
                                      },
                                      "{t(lang(), \"auth.email_change\")}"
                                  }
                              }

                              form {
                                  class: "space-y-3",
                                  onsubmit: move |e| {
                                      e.prevent_default();
                                      verify_code();
                                  },
                                  Input {
                                      r#type: "text",
                                      inputmode: "numeric",
                                      autocomplete: "one-time-code",
                                      maxlength: "6",
                                      class: "text-center font-mono text-lg tracking-[0.35em]",
                                      placeholder: t(lang(), "auth.email_code_placeholder"),
                                      value: code_draft(),
                                      disabled: verifying(),
                                      on_value_change: move |v: String| {
                                          let digits: String = v.chars().filter(|c| c.is_ascii_digit()).take(6).collect();
                                          code_draft.set(digits);
                                          if error_msg().is_some() {
                                              error_msg.set(None);
                                          }
                                      },
                                  }
                                  Button {
                                      r#type: "submit",
                                      class: "w-full rounded-xl h-11 font-semibold",
                                      loading: verifying(),
                                      disabled: verifying() || code_draft().len() < 6,
                                      if verifying() {
                                          "{t(lang(), \"auth.email_verifying\")}"
                                      } else {
                                          "{t(lang(), \"auth.email_verify_sign_in\")}"
                                      }
                                  }
                              }

                              div { class: "flex justify-center pt-1",
                                  if cooldown() > 0 {
                                      span { class: "text-xs text-muted-foreground tabular-nums",
                                          "{cooldown()}s · {t(lang(), \"auth.email_resend_in\")}"
                                      }
                                  } else {
                                      Button {
                                          r#type: "button",
                                          variant: ButtonVariant::Ghost,
                                          size: ButtonSize::Sm,
                                          loading: sending(),
                                          onclick: resend_code,
                                          "{t(lang(), \"auth.email_resend\")}"
                                      }
                                  }
                              }
                          }
                      }
                  }

                  if email_enabled && has_oauth {
                      div { class: "relative my-5 flex items-center",
                          div { class: "flex-1 border-t border-border" }
                          span { class: "px-3 text-xs text-muted-foreground",
                              "{t(lang(), \"auth.or_continue_with\")}"
                          }
                          div { class: "flex-1 border-t border-border" }
                      }
                  }

                  if has_oauth {
                      div { class: "flex flex-col gap-3",
                          for provider in provider_list.iter() {
                              {render_provider_button(provider, lang())}
                          }
                      }
                  }

                  if !email_enabled && !has_oauth {
                      p { class: "py-4 text-center text-sm text-muted-foreground",
                          "{t(lang(), \"auth.no_providers\")}"
                      }
                  }
              }

              div { class: "my-6 h-px bg-border" }

              p { class: "text-center text-xs text-muted-foreground",
                  "{t(lang(), \"auth.terms\")}"
              }
          }
      }
  }
}

fn render_provider_button(provider: &AuthProviderDisplay, lang: Language) -> Element {
  let provider_id = provider.provider_id.clone();
  let display_name = provider.display_name.clone();
  let icon_svg = provider.icon_svg.clone();
  let brand_color = provider.brand_color.clone();

  // Determine text color based on brand color brightness
  let text_color = if is_light_color(&brand_color) {
    "rgb(55, 65, 81)" // gray-700
  } else {
    "white"
  };

  let border = if is_light_color(&brand_color) { "border: 1px solid #d1d5db;" } else { "" };

  let btn_style = format!("background-color: {}; color: {}; {}", brand_color, text_color, border);

  let label = if lang == Language::En {
    format!("{} {}", t(lang, "auth.continue_with"), display_name)
  } else {
    format!("{} {}", display_name, t(lang, "auth.continue_with"))
  };

  rsx! {
      button {
          key: "{provider_id}",
          r#type: "button",
          class: "flex items-center justify-center gap-3 w-full px-4 py-3 rounded-xl text-sm font-semibold transition-all duration-150 cursor-pointer hover:opacity-90",
          style: "{btn_style}",
          onclick: move |_| {
              // Phase 7.2：直接跳转到 server 路由，由服务端在重定向响应里下发
              // 加密的 oauth_pkce cookie（state + verifier）。不再走 server fn
              // 取 URL，避免 PKCE 状态丢失的 race。
              widgets::browser::navigate(&format!("/api/auth/login/{}", provider_id));
          },

          svg {
              class: "w-5 h-5 shrink-0",
              fill: "currentColor",
              view_box: "0 0 24 24",
              path { d: "{icon_svg}" }
          }

          span { "{label}" }
      }
  }
}

/// Simple heuristic to determine if a hex color is "light"
fn is_light_color(hex: &str) -> bool {
  // 先确认是 ASCII 十六进制，再按字节切片（防多字节字符让切片 panic）。
  let Some(hex) =
    hex.trim_start_matches('#').get(..6).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
  else {
    return false;
  };
  let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0) as f32;
  let (r, g, b) = (channel(0), channel(2), channel(4));
  // Relative luminance
  (0.299 * r + 0.587 * g + 0.114 * b) > 186.0
}

#[cfg(test)]
mod tests {
  use super::is_light_color;

  #[test]
  fn reads_hex_brightness() {
    assert!(is_light_color("#ffffff"));
    assert!(!is_light_color("#24292f"));
    assert!(!is_light_color("#fff"));
  }

  #[test]
  fn non_hex_brand_color_is_not_light_and_does_not_panic() {
    // 多字节字符曾让字节切片 panic（brand_color 曾来自插件 manifest）。
    assert!(!is_light_color("#aé1234"));
    assert!(!is_light_color("#ééééé"));
    assert!(!is_light_color("red"));
  }
}
