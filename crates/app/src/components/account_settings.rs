//! User account settings page (`/me/account`):
//! - Display nickname management (updates DB and refreshes JWT session cookie)
//! - Linked sign-in identities & passwordless email binding for existing OAuth accounts
//! - Revoke all active sessions across all devices (`bump_token_version`)

use app_core::session::SessionLoadState;
use dioxus::prelude::*;
use dioxus_shadcn::{
  Badge, BadgeStyle, BadgeVariant, Button, ButtonSize, ButtonVariant, Input, Spinner, SpinnerSize,
};

use crate::components::auth_modal::{format_server_error, start_resend_countdown};
use crate::i18n::{t, use_i18n};
use crate::server::{
  get_my_account, revoke_all_my_sessions, send_bind_email_otp, update_my_nickname,
  verify_bind_email_otp, MyAccountInfo,
};

#[component]
pub fn AccountSettingsPage() -> Element {
  let lang = use_i18n();
  let mut session_user = crate::use_session_user();
  let mut show_auth_modal = crate::use_auth_modal();
  let load_state = try_use_context::<Signal<SessionLoadState>>()
    .map(|s| *s.read())
    .unwrap_or(SessionLoadState::Ready);

  let mut reload_tick = use_signal(|| 0u64);
  let mut account = use_signal::<Option<Result<MyAccountInfo, String>>>(|| None);
  let mut nickname_draft = use_signal(String::new);
  let mut saving_nickname = use_signal(|| false);
  let mut profile_notice = use_signal::<Option<String>>(|| None);
  let mut profile_error = use_signal::<Option<String>>(|| None);

  // Email binding flow state
  let mut bind_email_draft = use_signal(String::new);
  let mut bind_sent_email = use_signal(String::new);
  let mut bind_code_draft = use_signal(String::new);
  let mut bind_code_sent = use_signal(|| false);
  let mut bind_sending = use_signal(|| false);
  let mut bind_verifying = use_signal(|| false);
  let mut bind_notice = use_signal::<Option<String>>(|| None);
  let mut bind_error = use_signal::<Option<String>>(|| None);
  let mut bind_cooldown = use_signal(|| 0u64);
  let mut bind_cooldown_gen = use_signal(|| 0u64);

  // Session revocation state
  let mut revoking = use_signal(|| false);
  let mut security_notice = use_signal::<Option<String>>(|| None);
  let mut security_error = use_signal::<Option<String>>(|| None);

  let signed_in_uid = session_user().map(|u| u.id);
  use_effect(move || {
    let _tick = reload_tick();
    let Some(_uid) = session_user().map(|u| u.id) else {
      account.set(None);
      return;
    };
    spawn(async move {
      match get_my_account().await {
        Ok(info) => {
          nickname_draft.set(info.nickname.clone());
          account.set(Some(Ok(info)));
        }
        Err(err) => {
          account.set(Some(Err(format_server_error(&err))));
        }
      }
    });
  });

  let mut save_nickname = move || {
    let draft = nickname_draft().trim().to_string();
    if draft.is_empty() || saving_nickname() {
      return;
    }
    let lang_code = lang().pick("zh", "en").to_string();
    profile_notice.set(None);
    profile_error.set(None);
    saving_nickname.set(true);
    spawn(async move {
      match update_my_nickname(draft, Some(lang_code)).await {
        Ok(updated) => {
          session_user.set(Some(updated));
          profile_notice.set(Some(t(lang(), "account.nickname_saved")));
          reload_tick.with_mut(|n| *n = n.wrapping_add(1));
        }
        Err(err) => {
          profile_error.set(Some(format_server_error(&err)));
        }
      }
      saving_nickname.set(false);
    });
  };

  let mut send_bind_code = move || {
    let target = bind_email_draft().trim().to_string();
    if target.is_empty() || bind_sending() {
      return;
    }
    let lang_code = lang().pick("zh", "en").to_string();
    bind_notice.set(None);
    bind_error.set(None);
    bind_sending.set(true);
    spawn(async move {
      match send_bind_email_otp(target.clone(), Some(lang_code)).await {
        Ok(res) => {
          bind_sent_email.set(target);
          bind_code_draft.set(String::new());
          bind_code_sent.set(true);
          start_resend_countdown(bind_cooldown, bind_cooldown_gen, res.cooldown_secs);
        }
        Err(err) => {
          bind_error.set(Some(format_server_error(&err)));
        }
      }
      bind_sending.set(false);
    });
  };

  let resend_bind_code = move |_| {
    let target = bind_sent_email().trim().to_string();
    if target.is_empty() || bind_sending() || bind_cooldown() > 0 {
      return;
    }
    let lang_code = lang().pick("zh", "en").to_string();
    bind_error.set(None);
    bind_sending.set(true);
    spawn(async move {
      match send_bind_email_otp(target, Some(lang_code)).await {
        Ok(res) => {
          bind_code_draft.set(String::new());
          start_resend_countdown(bind_cooldown, bind_cooldown_gen, res.cooldown_secs);
        }
        Err(err) => {
          bind_error.set(Some(format_server_error(&err)));
        }
      }
      bind_sending.set(false);
    });
  };

  let mut confirm_bind_code = move || {
    let target = bind_sent_email().trim().to_string();
    let code = bind_code_draft().trim().to_string();
    if target.is_empty() || code.len() < 6 || bind_verifying() {
      return;
    }
    let lang_code = lang().pick("zh", "en").to_string();
    bind_notice.set(None);
    bind_error.set(None);
    bind_verifying.set(true);
    spawn(async move {
      match verify_bind_email_otp(target, code, Some(lang_code)).await {
        Ok(_bound) => {
          bind_email_draft.set(String::new());
          bind_sent_email.set(String::new());
          bind_code_draft.set(String::new());
          bind_code_sent.set(false);
          bind_cooldown_gen.with_mut(|g| *g = g.wrapping_add(1));
          bind_cooldown.set(0);
          bind_notice.set(Some(t(lang(), "account.bind_email_success")));
          reload_tick.with_mut(|n| *n = n.wrapping_add(1));
        }
        Err(err) => {
          bind_error.set(Some(format_server_error(&err)));
        }
      }
      bind_verifying.set(false);
    });
  };

  let revoke_all = move |_| {
    if revoking() {
      return;
    }
    security_notice.set(None);
    security_error.set(None);
    revoking.set(true);
    spawn(async move {
      match revoke_all_my_sessions().await {
        Ok(()) => {
          session_user.set(None);
          account.set(None);
          security_notice.set(Some(t(lang(), "account.revoked_success")));
        }
        Err(err) => {
          security_error.set(Some(format_server_error(&err)));
        }
      }
      revoking.set(false);
    });
  };

  let page_title = format!("{} - {}", t(lang(), "account.title"), widgets::site_name());

  rsx! {
      document::Meta { name: "robots", content: "noindex, nofollow" }
      widgets::browser::PageTitle { title: page_title }

      section { class: "py-10 sm:py-12 min-h-[70vh] bg-background",
          div { class: "mx-auto max-w-2xl px-4 sm:px-6",
              div { class: "mb-8",
                  h1 { class: "text-2xl sm:text-3xl font-bold tracking-tight text-foreground",
                      "{t(lang(), \"account.title\")}"
                  }
                  p { class: "mt-1.5 text-sm text-muted-foreground",
                      "{t(lang(), \"account.subtitle\")}"
                  }
              }

              if let Some(ref msg) = security_notice() {
                  div { class: "mb-6 rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-700 dark:text-emerald-300",
                      "{msg}"
                  }
              }

              if signed_in_uid.is_none() {
                  if load_state == SessionLoadState::Loading {
                      div { class: "flex justify-center py-16",
                          Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                      }
                  } else {
                      div { class: "rounded-2xl border border-border bg-card p-8 text-center shadow-xs",
                          h2 { class: "text-lg font-semibold text-foreground mb-2",
                              "{t(lang(), \"account.sign_in_required\")}"
                          }
                          p { class: "text-sm text-muted-foreground mb-6",
                              "{t(lang(), \"account.sign_in_prompt\")}"
                          }
                          Button {
                              r#type: "button",
                              onclick: move |_| show_auth_modal.set(true),
                              "{t(lang(), \"auth.sign_in\")}"
                          }
                      }
                  }
              } else {
                  match account() {
                      None => rsx! {
                          div { class: "flex justify-center py-16",
                              Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                          }
                      },
                      Some(Err(err)) => rsx! {
                          div { class: "rounded-xl border border-destructive/30 bg-destructive/10 p-4 text-sm text-destructive",
                              "{err}"
                          }
                      },
                      Some(Ok(info)) => {
                          let initial = info.nickname.chars().next().unwrap_or('U');
                          rsx! {
                              div { class: "space-y-6",
                                  // ── Card 1: Profile & Nickname ──
                                  div { class: "rounded-2xl border border-border bg-card p-6 shadow-xs",
                                      h2 { class: "text-base font-semibold text-foreground mb-4",
                                          "{t(lang(), \"account.profile_title\")}"
                                      }
                                      div { class: "flex items-center gap-4 mb-6",
                                          if let Some(ref avatar) = info.avatar_url {
                                              img {
                                                  src: "{avatar}",
                                                  class: "w-14 h-14 rounded-full object-cover border border-border",
                                                  alt: "{info.nickname}",
                                              }
                                          } else {
                                              div { class: "w-14 h-14 rounded-full bg-primary text-primary-foreground flex items-center justify-center text-xl font-bold",
                                                  "{initial}"
                                              }
                                          }
                                          div { class: "min-w-0",
                                              div { class: "flex items-center gap-2 flex-wrap",
                                                  span { class: "font-semibold text-foreground truncate", "{info.nickname}" }
                                                  span { class: "text-xs font-mono text-muted-foreground", "#{info.id}" }
                                                  Badge { variant: BadgeVariant::Secondary, class: "uppercase", "{info.role}" }
                                              }
                                              p { class: "text-xs text-muted-foreground mt-1",
                                                  "{t(lang(), \"account.joined_at\")} {info.created_at}"
                                              }
                                          }
                                      }

                                      if let Some(ref msg) = profile_notice() {
                                          div { class: "mb-4 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2 text-xs text-emerald-700 dark:text-emerald-300",
                                              "{msg}"
                                          }
                                      }
                                      if let Some(ref err) = profile_error() {
                                          div { role: "alert", class: "mb-4 rounded-lg border border-destructive/30 bg-destructive/10 px-3.5 py-2 text-xs text-destructive",
                                              "{err}"
                                          }
                                      }

                                      form {
                                          class: "space-y-2",
                                          onsubmit: move |e| {
                                              e.prevent_default();
                                              save_nickname();
                                          },
                                          label { r#for: "account-nickname", class: "block text-xs font-medium text-muted-foreground",
                                              "{t(lang(), \"account.nickname_label\")}"
                                          }
                                          div { class: "flex flex-col sm:flex-row gap-2.5",
                                              Input {
                                                  id: "account-nickname",
                                                  class: "flex-1",
                                                  maxlength: "32",
                                                  placeholder: t(lang(), "account.nickname_placeholder"),
                                                  value: nickname_draft(),
                                                  disabled: saving_nickname(),
                                                  on_value_change: move |v: String| nickname_draft.set(v),
                                              }
                                              Button {
                                                  r#type: "submit",
                                                  loading: saving_nickname(),
                                                  disabled: saving_nickname()
                                                      || nickname_draft().trim().is_empty()
                                                      || nickname_draft().trim() == info.nickname,
                                                  "{t(lang(), \"account.save_nickname\")}"
                                              }
                                          }
                                      }
                                  }

                                  // ── Card 2: Sign-in Methods & Email Binding ──
                                  div { class: "rounded-2xl border border-border bg-card p-6 shadow-xs",
                                      h2 { class: "text-base font-semibold text-foreground mb-1",
                                          "{t(lang(), \"account.methods_title\")}"
                                      }
                                      p { class: "text-xs text-muted-foreground mb-4",
                                          "{t(lang(), \"account.methods_desc\")}"
                                      }

                                      div { class: "divide-y divide-border rounded-xl border border-border overflow-hidden mb-5",
                                          for ident in info.identities.iter() {
                                              div {
                                                  key: "{ident.provider}-{ident.created_at}",
                                                  class: "flex items-center justify-between gap-3 px-4 py-3 text-sm bg-background/50",
                                                  div { class: "flex items-center gap-2.5 min-w-0",
                                                      Badge { variant: BadgeVariant::Secondary, class: "uppercase shrink-0",
                                                          "{ident.display_label}"
                                                      }
                                                      if let Some(ref detail) = ident.detail {
                                                          span { class: "truncate text-foreground font-medium", "{detail}" }
                                                      }
                                                  }
                                                  div { class: "flex items-center gap-2 shrink-0",
                                                      span { class: "text-xs text-muted-foreground hidden sm:inline", "{ident.created_at}" }
                                                      Badge { variant: BadgeVariant::Success, style: BadgeStyle::Soft,
                                                          "{t(lang(), \"account.linked_badge\")}"
                                                      }
                                                  }
                                              }
                                          }
                                      }

                                      if let Some(ref msg) = bind_notice() {
                                          div { class: "mb-4 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2 text-xs text-emerald-700 dark:text-emerald-300",
                                              "{msg}"
                                          }
                                      }
                                      if let Some(ref err) = bind_error() {
                                          div { role: "alert", class: "mb-4 rounded-lg border border-destructive/30 bg-destructive/10 px-3.5 py-2 text-xs text-destructive",
                                              "{err}"
                                          }
                                      }

                                      if info.bound_email.is_none() {
                                          if info.email_enabled {
                                              div { class: "rounded-xl border border-border/80 bg-muted/30 p-4 space-y-3",
                                                  div {
                                                      h3 { class: "text-sm font-semibold text-foreground",
                                                          "{t(lang(), \"account.bind_email_title\")}"
                                                      }
                                                      p { class: "text-xs text-muted-foreground mt-0.5",
                                                          "{t(lang(), \"account.bind_email_desc\")}"
                                                      }
                                                  }

                                                  if !bind_code_sent() {
                                                      form {
                                                          class: "flex flex-col sm:flex-row gap-2.5",
                                                          onsubmit: move |e| {
                                                              e.prevent_default();
                                                              send_bind_code();
                                                          },
                                                          Input {
                                                              r#type: "email",
                                                              autocomplete: "email",
                                                              class: "flex-1",
                                                              placeholder: t(lang(), "auth.email_placeholder"),
                                                              value: bind_email_draft(),
                                                              disabled: bind_sending(),
                                                              on_value_change: move |v: String| {
                                                                  bind_email_draft.set(v);
                                                                  if bind_error().is_some() {
                                                                      bind_error.set(None);
                                                                  }
                                                              },
                                                          }
                                                          Button {
                                                              r#type: "submit",
                                                              loading: bind_sending(),
                                                              disabled: bind_sending() || bind_email_draft().trim().is_empty(),
                                                              "{t(lang(), \"auth.email_send_code\")}"
                                                          }
                                                      }
                                                  } else {
                                                      div { class: "flex items-center justify-between gap-2 text-xs text-muted-foreground",
                                                          span { class: "truncate",
                                                              "{t(lang(), \"auth.email_sent_to\")} "
                                                              strong { class: "text-foreground font-medium", "{bind_sent_email()}" }
                                                          }
                                                          button {
                                                              r#type: "button",
                                                              class: "shrink-0 font-medium text-primary hover:underline cursor-pointer",
                                                              onclick: move |_| {
                                                                  bind_code_sent.set(false);
                                                                  bind_code_draft.set(String::new());
                                                                  bind_error.set(None);
                                                              },
                                                              "{t(lang(), \"auth.email_change\")}"
                                                          }
                                                      }
                                                      form {
                                                          class: "flex flex-col sm:flex-row gap-2.5",
                                                          onsubmit: move |e| {
                                                              e.prevent_default();
                                                              confirm_bind_code();
                                                          },
                                                          Input {
                                                              r#type: "text",
                                                              inputmode: "numeric",
                                                              autocomplete: "one-time-code",
                                                              maxlength: "6",
                                                              class: "flex-1 font-mono tracking-[0.25em] text-center",
                                                              placeholder: t(lang(), "auth.email_code_placeholder"),
                                                              value: bind_code_draft(),
                                                              disabled: bind_verifying(),
                                                              on_value_change: move |v: String| {
                                                                  let digits: String = v.chars().filter(|c| c.is_ascii_digit()).take(6).collect();
                                                                  bind_code_draft.set(digits);
                                                                  if bind_error().is_some() {
                                                                      bind_error.set(None);
                                                                  }
                                                              },
                                                          }
                                                          Button {
                                                              r#type: "submit",
                                                              loading: bind_verifying(),
                                                              disabled: bind_verifying() || bind_code_draft().len() < 6,
                                                              "{t(lang(), \"account.bind_email_action\")}"
                                                          }
                                                      }
                                                      div { class: "flex justify-end",
                                                          if bind_cooldown() > 0 {
                                                              span { class: "text-xs text-muted-foreground tabular-nums",
                                                                  "{bind_cooldown()}s · {t(lang(), \"auth.email_resend_in\")}"
                                                              }
                                                          } else {
                                                              Button {
                                                                  r#type: "button",
                                                                  variant: ButtonVariant::Ghost,
                                                                  size: ButtonSize::Sm,
                                                                  loading: bind_sending(),
                                                                  onclick: resend_bind_code,
                                                                  "{t(lang(), \"auth.email_resend\")}"
                                                              }
                                                          }
                                                      }
                                                  }
                                              }
                                          } else {
                                              p { class: "text-xs text-muted-foreground",
                                                  "{t(lang(), \"account.bind_email_disabled\")}"
                                              }
                                          }
                                      }
                                  }

                                  // ── Card 3: Sessions & Security ──
                                  div { class: "rounded-2xl border border-border bg-card p-6 shadow-xs",
                                      h2 { class: "text-base font-semibold text-foreground mb-1",
                                          "{t(lang(), \"account.security_title\")}"
                                      }
                                      p { class: "text-xs text-muted-foreground mb-4",
                                          "{t(lang(), \"account.security_desc\")}"
                                      }
                                      if let Some(ref err) = security_error() {
                                          div { role: "alert", class: "mb-4 rounded-lg border border-destructive/30 bg-destructive/10 px-3.5 py-2 text-xs text-destructive",
                                              "{err}"
                                          }
                                      }
                                      Button {
                                          r#type: "button",
                                          variant: ButtonVariant::Destructive,
                                          size: ButtonSize::Sm,
                                          loading: revoking(),
                                          onclick: revoke_all,
                                          "{t(lang(), \"account.revoke_all_sessions\")}"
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
