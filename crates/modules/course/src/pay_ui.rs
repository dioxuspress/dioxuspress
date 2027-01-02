//! 购买 UI（M5d + M6b）：单课购买、Pro 会员预付/订阅、支付回跳轮询、Creem 客户门户与打赏卡片。
//!
//! 流程：选网关 → `create_order` / `create_membership_order` / `create_tip_order` →
//!   - redirect/h5（支付宝 page/wap、微信 h5、Stripe、Creem）：跳转收银台，回跳 `?checkout_order=` 后由
//!     [`CheckoutReturnBanner`] 自动轮询解锁；
//!   - qrcode（支付宝扫码、微信 native）：渲染二维码并自动每 3 秒轮询，已支付即解锁刷新。
//!
//! 详见 docs/PAYMENT_SPEC.md 第 7、16、17 节。

use dioxus::prelude::*;
use dioxus::router::Link;
use dioxus_shadcn::{
  button_class, card_class, Badge, BadgeStyle, BadgeVariant, Button, ButtonSize, ButtonVariant,
  Dialog, DialogClose, DialogContent, DialogOverlay, DialogTitle, DialogTrigger, Spinner,
  SpinnerSize, Table, TableBody, TableCell, TableHead, TableHeader, TableRow, ToggleGroup,
  ToggleGroupItem, UiDensity,
};

use app_core::i18n::{t, Language};
use app_core::settings::{MembershipPlan, SiteConfig};

use crate::pricing::{
  channel_key, methods_for, methods_for_tip, region_key, set_region, switch_key, use_region, Price,
  Pricing, Region,
};
use crate::product::{tip_pricing, ProductKind, TIP_TIERS};
use crate::server::{
  create_creem_portal_link, create_membership_order, create_order, create_tip_order,
  list_my_orders, my_membership, payment_providers, query_order, MembershipInfo, OrderInfo,
};

/// 由 fast_qr 把支付链接渲染成 SVG 二维码字符串。
fn qr_svg(data: &str) -> String {
  use fast_qr::convert::svg::SvgBuilder;
  use fast_qr::qr::QRBuilder;
  match QRBuilder::new(data).build() {
    Ok(qr) => SvgBuilder::default().to_str(&qr),
    Err(_) => String::new(),
  }
}

fn current_lang() -> Language {
  try_consume_context::<Signal<Language>>().map(|s| s()).unwrap_or_default()
}

/// 清洗 server fn 错误信息（去掉框架前缀）。下单 / 查单的用户错误是 i18n key，
/// 调用方再过一遍 `t()`；其余（网关原文）`t()` 原样返回。
fn clean_err(e: &ServerFnError) -> String {
  let s = e.to_string();
  let s = s.rsplit("error running server function: ").next().unwrap_or(&s);
  s.split(" (details:").next().unwrap_or(s).trim().to_string()
}

fn plan_pricing(plan: &MembershipPlan) -> Pricing {
  Pricing { price: plan.price, currency: plan.currency.clone(), price_usd: plan.price_usd }
}

/// 订阅生命周期状态 → (i18n key, 徽章样式)。
pub fn subscription_status_badge(status: &str) -> (&'static str, BadgeVariant) {
  match status {
    "active" => ("pay.sub.status.active", BadgeVariant::Success),
    "trialing" => ("pay.sub.status.trialing", BadgeVariant::Info),
    "scheduled_cancel" => ("pay.sub.status.scheduled_cancel", BadgeVariant::Warning),
    "past_due" => ("pay.sub.status.past_due", BadgeVariant::Warning),
    "unpaid" => ("pay.sub.status.unpaid", BadgeVariant::Destructive),
    "paused" => ("pay.sub.status.paused", BadgeVariant::Secondary),
    "canceled" => ("pay.sub.status.canceled", BadgeVariant::Secondary),
    "expired" => ("pay.sub.status.expired", BadgeVariant::Secondary),
    _ => ("pay.pro_active", BadgeVariant::Secondary),
  }
}

fn is_valid_order_token(raw: &str) -> bool {
  let s = raw.trim();
  !s.is_empty()
    && s.len() <= 64
    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// 弹窗里买的东西。
#[derive(Debug, Clone, PartialEq)]
enum Item {
  Course {
    slug: String,
    return_path: Option<String>,
  },
  Membership {
    plan_id: String,
    recurring: bool,
    return_path: String,
  },
  /// `tier` 是 [`TIP_TIERS`] 的序号，`source` 是打赏发生的页面。
  Tip {
    source: String,
    tier: u32,
  },
}

/// 托管收银台（Creem / Stripe / 支付宝）回跳确认横幅：
/// 当 URL 含 `?checkout_order=<out_trade_no>` 时每 2 秒轮询 `query_order`（最多 30 秒），
/// 确认已入账后自动清理 URL 参数并刷新解锁页面。
#[component]
pub fn CheckoutReturnBanner(#[props(default)] on_paid: Option<EventHandler<()>>) -> Element {
  let lang = current_lang();
  let mut order_no = use_signal(|| None::<String>);
  // idle | checking | paid | timeout | error
  let mut phase = use_signal(|| "idle".to_string());
  let mut err_msg = use_signal(String::new);
  let mut manual_checking = use_signal(|| false);

  use_effect(move || {
    if order_no.peek().is_some() {
      return;
    }
    let Some(raw) = widgets::browser::query_param("checkout_order") else {
      return;
    };
    let trimmed = raw.trim().to_string();
    if !is_valid_order_token(&trimmed) {
      widgets::browser::strip_query_param("checkout_order");
      return;
    }
    order_no.set(Some(trimmed.clone()));
    phase.set("checking".to_string());

    #[cfg(target_arch = "wasm32")]
    spawn(async move {
      for attempt in 0..15 {
        if attempt > 0 {
          widgets::browser::sleep_ms(2000).await;
        }
        if phase.peek().as_str() != "checking" {
          return;
        }
        match query_order(trimmed.clone()).await {
          Ok(s) if s.paid => {
            phase.set("paid".to_string());
            widgets::browser::strip_query_param("checkout_order");
            if let Some(cb) = on_paid {
              cb.call(());
            } else {
              widgets::browser::sleep_ms(1200).await;
              widgets::browser::reload();
            }
            return;
          }
          Ok(_) => {}
          Err(e) => {
            phase.set("error".to_string());
            err_msg.set(t(lang, &clean_err(&e)));
            return;
          }
        }
      }
      if phase.peek().as_str() == "checking" {
        phase.set("timeout".to_string());
      }
    });
  });

  let current_phase = phase();
  if current_phase == "idle" {
    return VNode::empty();
  }

  let dismiss = move |_| {
    widgets::browser::strip_query_param("checkout_order");
    phase.set("idle".to_string());
  };

  let retry_check = move |_| {
    let Some(otn) = order_no() else {
      return;
    };
    if manual_checking() {
      return;
    }
    manual_checking.set(true);
    spawn(async move {
      match query_order(otn).await {
        Ok(s) if s.paid => {
          phase.set("paid".to_string());
          widgets::browser::strip_query_param("checkout_order");
          if let Some(cb) = on_paid {
            cb.call(());
          } else {
            widgets::browser::sleep_ms(900).await;
            widgets::browser::reload();
          }
        }
        Ok(_) => {
          phase.set("timeout".to_string());
        }
        Err(e) => {
          phase.set("error".to_string());
          err_msg.set(t(lang, &clean_err(&e)));
        }
      }
      manual_checking.set(false);
    });
  };

  match current_phase.as_str() {
    "checking" => rsx! {
        div {
            role: "status",
            "aria-live": "polite",
            class: "mb-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-primary/30 bg-primary/5 px-4 py-3 text-sm text-foreground",
            div { class: "flex items-center gap-3",
                Spinner { size: SpinnerSize::Sm, class: "border-t-primary" }
                span { "{t(lang, \"pay.return.checking\")}" }
            }
            Button { variant: ButtonVariant::Ghost, size: ButtonSize::Sm, onclick: dismiss, "{t(lang, \"pay.close\")}" }
        }
    },
    "paid" => rsx! {
        div {
            role: "status",
            "aria-live": "polite",
            class: "mb-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-3 text-sm font-medium text-emerald-800 dark:text-emerald-200",
            div { class: "flex items-center gap-2",
                span { "aria-hidden": "true", "✓" }
                span { "{t(lang, \"pay.return.paid\")}" }
            }
            Button { variant: ButtonVariant::Ghost, size: ButtonSize::Sm, onclick: dismiss, "{t(lang, \"pay.close\")}" }
        }
    },
    "timeout" => rsx! {
        div {
            role: "status",
            "aria-live": "polite",
            class: "mb-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/30 bg-amber-500/10 px-4 py-3 text-sm text-amber-900 dark:text-amber-200",
            p { class: "flex-1 min-w-0", "{t(lang, \"pay.return.pending\")}" }
            div { class: "flex flex-wrap items-center gap-2 shrink-0",
                Button { size: ButtonSize::Sm, loading: manual_checking(), onclick: retry_check, "{t(lang, \"pay.i_paid\")}" }
                Link {
                    to: "/me/orders",
                    class: button_class(ButtonVariant::Outline, ButtonSize::Sm, UiDensity::Comfortable, ""),
                    "{t(lang, \"pay.orders.title\")}"
                }
                Button { variant: ButtonVariant::Ghost, size: ButtonSize::Sm, onclick: dismiss, "{t(lang, \"pay.close\")}" }
            }
        }
    },
    "error" => rsx! {
        div {
            role: "alert",
            class: "mb-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-destructive/30 bg-destructive/10 px-4 py-3 text-sm text-destructive",
            p { class: "flex-1 min-w-0", "{err_msg}" }
            Button { variant: ButtonVariant::Ghost, size: ButtonSize::Sm, onclick: dismiss, "{t(lang, \"pay.close\")}" }
        }
    },
    _ => VNode::empty(),
  }
}

/// 购买按钮：点击弹出购买弹窗。放在 Paywall / 课程详情。按钮上的价格随地区变化。
#[component]
pub fn PurchaseButton(
  course_slug: String,
  pricing: Pricing,
  #[props(default)] return_path: Option<String>,
) -> Element {
  let lang = current_lang();
  let mut open = use_signal(|| false);
  let price = pricing.list_price(use_region()).label();
  rsx! {
      Dialog { open: open(), on_open_change: move |v| open.set(v),
          DialogTrigger {
              class: button_class(ButtonVariant::Primary, ButtonSize::Md, UiDensity::Comfortable, "px-6 font-semibold"),
              "{t(lang, \"pay.buy\")} {price}"
          }
          DialogOverlay { class: "z-[60]" }
          DialogContent { class: "z-[60] max-w-sm gap-0 rounded-2xl",
              DialogTitle { class: "mb-4 pr-8", "{t(lang, \"pay.dialog_title\")}" }
              DialogClose { class: "text-xl leading-none text-muted-foreground",
                  span { "aria-hidden": "true", "×" }
                  span { class: "sr-only", "{t(lang, \"pay.close\")}" }
              }
              // 内容只在打开时挂载：每次重新打开都从选择支付方式开始。
              if open() {
                  PurchaseForm {
                      item: Item::Course { slug: course_slug.clone(), return_path: return_path.clone() },
                      pricing: pricing.clone(),
                  }
              }
          }
      }
  }
}

/// Pro 会员套餐自助购买/订阅按钮（复用统一支付弹窗）。
#[component]
pub fn MembershipPurchaseButton(
  plan: MembershipPlan,
  return_path: String,
  #[props(default)] full_width: bool,
  #[props(default)] already_subscribed: bool,
  #[props(default)] signed_in: Option<bool>,
  #[props(default)] on_sign_in: Option<EventHandler<()>>,
) -> Element {
  let lang = current_lang();
  let mut open = use_signal(|| false);
  let pricing = plan_pricing(&plan);
  let region = use_region();
  let recurring = plan.is_recurring();
  let price = if recurring {
    pricing.quote("creem", region).unwrap_or_else(|_| pricing.list_price(region)).label()
  } else {
    pricing.list_price(region).label()
  };
  let plan_name = plan.name_for(lang).to_string();
  let cta_text = if recurring {
    format!("{} · {price}", t(lang, "pay.membership.subscribe"))
  } else {
    format!("{} · {price}", t(lang, "pay.membership.buy"))
  };
  let extra_cls = if full_width { "w-full font-semibold" } else { "px-6 font-semibold" };
  let trigger_variant =
    if plan.highlight { ButtonVariant::Primary } else { ButtonVariant::Outline };

  if already_subscribed && recurring {
    return rsx! {
        div { class: "w-full space-y-2 text-center",
            Button {
                variant: ButtonVariant::Secondary,
                class: extra_cls,
                disabled: true,
                "{t(lang, \"pay.membership.current_sub\")}"
            }
            p { class: "text-xs text-muted-foreground", "{t(lang, \"pay.membership.manage_in_portal_hint\")}" }
        }
    };
  }

  if signed_in == Some(false) {
    if let Some(cb) = on_sign_in {
      return rsx! {
          Button {
              variant: trigger_variant,
              class: extra_cls,
              onclick: move |_| cb.call(()),
              "{cta_text}"
              span { class: "sr-only", " — {plan_name}" }
          }
      };
    }
  }

  rsx! {
      Dialog { open: open(), on_open_change: move |v| open.set(v),
          DialogTrigger {
              class: button_class(trigger_variant, ButtonSize::Md, UiDensity::Comfortable, extra_cls),
              "{cta_text}"
              span { class: "sr-only", " — {plan_name}" }
          }
          DialogOverlay { class: "z-[60]" }
          DialogContent { class: "z-[60] max-w-sm gap-0 rounded-2xl",
              DialogTitle { class: "mb-4 pr-8", "{plan_name}" }
              DialogClose { class: "text-xl leading-none text-muted-foreground",
                  span { "aria-hidden": "true", "×" }
                  span { class: "sr-only", "{t(lang, \"pay.close\")}" }
              }
              if open() {
                  PurchaseForm {
                      item: Item::Membership {
                          plan_id: plan.id.clone(),
                          recurring,
                          return_path: return_path.clone(),
                      },
                      pricing,
                  }
              }
          }
      }
  }
}

/// Creem Customer Billing Portal 自助跳转按钮（仅在后端确认当前用户绑定了 Creem `customer_id` 时渲染）。
#[component]
pub fn BillingPortalButton(#[props(default)] compact: bool) -> Element {
  let lang = current_lang();
  let mut loading = use_signal(|| false);
  let mut err = use_signal(String::new);

  let open_portal = move |_| {
    if loading() {
      return;
    }
    loading.set(true);
    err.set(String::new());
    spawn(async move {
      match create_creem_portal_link().await {
        Ok(url) => widgets::browser::navigate(&url),
        Err(e) => err.set(t(lang, &clean_err(&e))),
      }
      loading.set(false);
    });
  };

  let size = if compact { ButtonSize::Sm } else { ButtonSize::Md };
  rsx! {
      div { class: "inline-flex flex-col items-end gap-1",
          Button {
              variant: ButtonVariant::Outline,
              size,
              loading: loading(),
              onclick: open_portal,
              "{t(lang, \"pay.portal.button\")}"
          }
          if !err().is_empty() {
              p { role: "alert", class: "text-xs text-destructive", "{err}" }
          }
      }
  }
}

/// `/pricing` 交互式 Pro 会员套餐区块（仅在 `site.json::membership.enabled == true` 且存在有效套餐时渲染）。
#[component]
pub fn MembershipPlansSection(
  #[props(default = "/pricing".to_string())] return_path: String,
  #[props(default)] signed_in: Option<bool>,
  #[props(default)] on_sign_in: Option<EventHandler<()>>,
) -> Element {
  let lang = current_lang();
  let region = use_region();
  let site_cfg = SiteConfig::active();
  let plans: Vec<MembershipPlan> = site_cfg.membership.valid_plans().into_iter().cloned().collect();
  if plans.is_empty() {
    return VNode::empty();
  }

  let mem_res = use_resource(|| async move { my_membership().await.ok().flatten() });
  let membership: Option<MembershipInfo> = mem_res.read().clone().flatten();
  let already_subscribed = membership.as_ref().is_some_and(|m| {
    m.active
      && m.source == "creem_subscription"
      && matches!(m.subscription_status.as_deref(), Some("active" | "trialing" | "past_due"))
  });
  let other_region = match region {
    Region::Mainland => Region::Overseas,
    Region::Overseas => Region::Mainland,
  };
  let grid_cls = match plans.len() {
    1 => "grid grid-cols-1 max-w-md mx-auto gap-6",
    2 => "grid grid-cols-1 md:grid-cols-2 gap-6",
    _ => "grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6",
  };

  rsx! {
      section { class: "mt-12 pt-10 border-t border-border",
          CheckoutReturnBanner {}

          div { class: "flex flex-col sm:flex-row sm:items-end justify-between gap-4 mb-6",
              div {
                  h2 { class: "text-2xl font-extrabold tracking-tight text-foreground",
                      "{t(lang, \"pay.membership.section_title\")}"
                  }
                  p { class: "mt-1.5 text-sm text-muted-foreground",
                      "{t(lang, \"pay.membership.section_subtitle\")}"
                  }
              }
              p { class: "text-xs text-muted-foreground shrink-0",
                  span { "aria-hidden": "true", "🌐 " }
                  span { "{t(lang, region_key(region))} · " }
                  button {
                      r#type: "button",
                      class: "font-medium text-primary hover:underline",
                      onclick: move |_| set_region(other_region),
                      "{t(lang, switch_key(other_region))}"
                  }
              }
          }

          if let Some(ref m) = membership {
              if m.active {
                  {
                      let date = m.expires_at.split('T').next().unwrap_or(&m.expires_at).to_string();
                      rsx! {
                          div { class: "mb-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-primary/30 bg-primary/5 px-5 py-4",
                              div { class: "flex flex-wrap items-center gap-2 text-sm",
                                  span { class: "font-bold text-primary", "{t(lang, \"pay.pro\")}" }
                                  span { class: "text-muted-foreground", "{t(lang, \"pay.pro_until\")} {date}" }
                                  if let Some(ref st) = m.subscription_status {
                                      {
                                          let (lbl, var) = subscription_status_badge(st);
                                          rsx! { Badge { variant: var, style: BadgeStyle::Soft, "{t(lang, lbl)}" } }
                                      }
                                  }
                              }
                              if m.has_billing_portal {
                                  BillingPortalButton { compact: true }
                              }
                          }
                      }
                  }
              }
          }

          div { class: grid_cls,
              for plan in plans.into_iter() {
                  {
                      let pricing = plan_pricing(&plan);
                      let price_label = if plan.is_recurring() {
                          pricing.quote("creem", region).unwrap_or_else(|_| pricing.list_price(region)).label()
                      } else {
                          pricing.list_price(region).label()
                      };
                      let name = plan.name_for(lang).to_string();
                      let desc = plan.description_for(lang).to_string();
                      let badge = plan.badge_for(lang).map(str::to_string);
                      let features = plan.features_for(lang).to_vec();
                      let mode_label = if plan.is_recurring() {
                          t(lang, "pay.membership.mode_recurring")
                      } else {
                          format!("{} · {} {}", t(lang, "pay.membership.mode_one_time"), plan.duration_days, t(lang, "pay.membership.days_unit"))
                      };
                      let card_cls = if plan.highlight {
                          card_class("flex flex-col justify-between rounded-2xl border-primary/60 p-6 shadow-sm")
                      } else {
                          card_class("flex flex-col justify-between rounded-2xl p-6")
                      };
                      rsx! {
                          article { key: "{plan.id}", class: card_cls,
                              div {
                                  div { class: "flex items-start justify-between gap-2",
                                      h3 { class: "text-lg font-bold text-foreground", "{name}" }
                                      if let Some(ref b) = badge {
                                          Badge { variant: BadgeVariant::Default, style: BadgeStyle::Soft, "{b}" }
                                      }
                                  }
                                  p { class: "mt-1 text-xs font-medium text-muted-foreground", "{mode_label}" }
                                  div { class: "mt-4 text-3xl font-extrabold tracking-tight text-primary tabular-nums", "{price_label}" }
                                  if !desc.is_empty() {
                                      p { class: "mt-3 text-sm text-muted-foreground leading-relaxed", "{desc}" }
                                  }
                                  if !features.is_empty() {
                                      ul { class: "mt-5 space-y-2 border-t border-border pt-4 text-sm text-foreground",
                                          for feat in features.iter() {
                                              li { class: "flex items-start gap-2",
                                                  span { "aria-hidden": "true", class: "mt-0.5 text-primary shrink-0", "✓" }
                                                  span { "{feat}" }
                                              }
                                          }
                                      }
                                  }
                              }
                              div { class: "mt-6 pt-2",
                                  MembershipPurchaseButton {
                                      plan,
                                      return_path: return_path.clone(),
                                      full_width: true,
                                      already_subscribed,
                                      signed_in,
                                      on_sign_in,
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

#[component]
fn PurchaseForm(item: Item, pricing: Pricing) -> Element {
  let lang = current_lang();
  let region = use_region();
  // 课程与会员付款后刷新页面解锁；打赏没有要解锁的，停在感谢页。
  let is_tip = matches!(item, Item::Tip { .. });
  let is_recurring_membership = matches!(item, Item::Membership { recurring: true, .. });
  // 服务端已配置的网关；与地区及商品类型/币种取交集（DI4 / §16 / §17）。
  let configured = use_resource(|| async move { payment_providers().await.unwrap_or_default() });
  let configured_list = configured.read().clone().unwrap_or_default();
  let methods: Vec<String> = if is_tip {
    methods_for_tip(region, &configured_list)
  } else if is_recurring_membership {
    methods_for(region, &configured_list)
      .into_iter()
      .filter(|m| m == "creem" && pricing.quote(m, region).is_ok())
      .collect()
  } else {
    methods_for(region, &configured_list)
      .into_iter()
      .filter(|m| pricing.quote(m, region).is_ok())
      .collect()
  };
  let mut chosen = use_signal(|| None::<String>);
  // 用户选过且仍在本地区列表里就用它，否则用列表第一个（切换地区后自动换）。
  let provider = chosen().filter(|p| methods.contains(p)).or_else(|| methods.first().cloned());
  let price = provider
    .as_deref()
    .and_then(|p| pricing.quote(p, region).ok())
    .unwrap_or_else(|| pricing.list_price(region))
    .label();
  let mut status = use_signal(|| "idle".to_string()); // idle | loading | qr | paid | error
  let mut checking = use_signal(|| false);
  let mut message = use_signal(String::new);
  let mut qr = use_signal(String::new);
  let mut out_trade_no = use_signal(String::new);
  let mut qr_provider = use_signal(String::new);

  // 扫码后自动轮询订单状态（每 3s 查一次，最多 100 次 ≈ 5 分钟；
  // 弹窗关闭导致组件卸载时，Dioxus 自动取消绑定的异步任务）。
  use_effect(move || {
    let cur_status = status();
    let otn = out_trade_no();
    if cur_status == "qr" && !otn.is_empty() {
      #[cfg(target_arch = "wasm32")]
      spawn(async move {
        for _ in 0..100 {
          widgets::browser::sleep_ms(3000).await;
          if status.peek().as_str() != "qr" || out_trade_no.peek().as_str() != otn {
            break;
          }
          if *checking.peek() {
            continue;
          }
          if let Ok(s) = query_order(otn.clone()).await {
            if s.paid {
              status.set("paid".to_string());
              if !is_tip {
                widgets::browser::sleep_ms(800).await;
                widgets::browser::reload();
              }
              break;
            }
          }
        }
      });
    }
  });

  let pay_with = provider.clone();
  let start_pay = move |_| {
    let Some(prov) = pay_with.clone() else {
      return;
    };
    let item = item.clone();
    // PC 默认：支付宝跳转收银台(page)、微信 Native 扫码；Stripe/Creem 跳转托管收银台。
    let scene = if prov == "wechat" { "native" } else { "page" }.to_string();
    let region = region.as_str().to_string();
    status.set("loading".to_string());
    message.set(String::new());
    spawn(async move {
      let created = match item {
        Item::Course { slug, return_path } => {
          create_order(slug, prov, scene, region, return_path).await
        }
        Item::Membership { plan_id, return_path, .. } => {
          create_membership_order(plan_id, prov, scene, region, return_path).await
        }
        Item::Tip { source, tier } => create_tip_order(tier, source, prov, scene, region).await,
      };
      match created {
        Ok(init) => match init.kind.as_str() {
          "redirect" | "h5" => {
            widgets::browser::navigate(&init.payload);
          }
          "qrcode" => {
            qr_provider.set(init.provider.clone());
            out_trade_no.set(init.out_trade_no.clone());
            qr.set(qr_svg(&init.payload));
            status.set("qr".to_string());
          }
          _ => {
            status.set("error".to_string());
            message.set(t(lang, "pay.bad_credential"));
          }
        },
        Err(e) => {
          status.set("error".to_string());
          message.set(t(lang, &clean_err(&e)));
        }
      }
    });
  };

  let check_status = move |_| {
    let otn = out_trade_no();
    if otn.is_empty() || checking() {
      return;
    }
    checking.set(true);
    spawn(async move {
      match query_order(otn).await {
        Ok(s) if s.paid => {
          status.set("paid".to_string());
          if !is_tip {
            widgets::browser::sleep_ms(800).await;
            widgets::browser::reload();
          }
        }
        Ok(_) => message.set(t(lang, "pay.not_yet")),
        Err(e) => message.set(t(lang, &clean_err(&e))),
      }
      checking.set(false);
    });
  };

  let provider_label = provider.as_deref().map(|p| t(lang, channel_key(p))).unwrap_or_default();
  let selected = provider.clone();
  let option_class = move |val: &str| {
    if selected.as_deref() == Some(val) {
      "flex-1 border border-primary bg-primary/5 text-primary hover:bg-primary/10"
    } else {
      "flex-1 border border-input"
    }
  };
  let other_region = match region {
    Region::Mainland => Region::Overseas,
    Region::Overseas => Region::Mainland,
  };

  rsx! {
      match status().as_str() {
          "qr" => rsx! {
              p { class: "text-sm text-slate-600 dark:text-slate-400 mb-3", "{t(lang, \"pay.scan\")} · {provider_label} · {price}" }
              div {
                  class: "mx-auto w-48 [&>svg]:w-48 [&>svg]:h-48",
                  dangerous_inner_html: "{qr}"
              }
              if qr_provider() == "wechat" {
                  p { class: "mt-2 text-center text-xs text-slate-500 dark:text-slate-400", "{t(lang, \"pay.scan_wechat_hint\")}" }
              }
              Button {
                  class: "mt-4 w-full font-semibold",
                  loading: checking(),
                  onclick: check_status,
                  "{t(lang, \"pay.i_paid\")}"
              }
              if !message().is_empty() {
                  p { role: "status", class: "mt-2 text-xs text-amber-600", "{message}" }
              }
          },
          "paid" => rsx! {
              div { role: "status", class: "py-8 text-center",
                  div { "aria-hidden": "true", class: "text-4xl mb-3", "✅" }
                  p { class: "font-semibold text-slate-900 dark:text-white",
                      if is_tip { "{t(lang, \"pay.tip.thanks\")}" } else { "{t(lang, \"pay.success\")}" }
                  }
              }
          },
          _ => rsx! {
              p { class: "text-sm text-slate-600 dark:text-slate-400 mb-3", "{t(lang, \"pay.choose\")} {price}" }
              if is_recurring_membership {
                  p { class: "mb-3 text-xs text-muted-foreground", "{t(lang, \"pay.membership.recurring_note\")}" }
              }
              if configured.read().is_none() {
                  div { class: "flex justify-center py-4", Spinner { size: SpinnerSize::Md } }
              } else if methods.is_empty() {
                  p { class: "mb-4 text-sm text-amber-600", "{t(lang, \"pay.no_methods\")}" }
              } else {
                  // 受控单选：再点已选项时 ToggleGroup 会报空值，忽略它，保证总有一个网关被选中。
                  ToggleGroup {
                      class: "flex w-full gap-3 mb-4",
                      "aria-label": t(lang, "pay.methods"),
                      value: provider.clone().unwrap_or_default(),
                      on_value_change: move |v: String| if !v.is_empty() { chosen.set(Some(v)) },
                      for m in methods.iter() {
                          ToggleGroupItem { key: "{m}", value: "{m}", class: option_class(m), "{t(lang, channel_key(m))}" }
                      }
                  }
                  Button {
                      class: "w-full font-semibold",
                      loading: status() == "loading",
                      onclick: start_pay,
                      "{t(lang, \"pay.pay_now\")} {price}"
                  }
              }
              if status() == "error" && !message().is_empty() {
                  p { role: "alert", class: "mt-3 text-sm text-rose-600", "{message}" }
              }
              // 地区按时区判断，可能不准（如出差、改过系统时区）：允许手动切换。
              if !is_recurring_membership {
                  p { class: "mt-4 text-center text-xs text-slate-500 dark:text-slate-400",
                      span { "aria-hidden": "true", "🌐 " }
                      span { "{t(lang, region_key(region))} · " }
                      button {
                          r#type: "button",
                          class: "font-medium text-primary hover:underline",
                          onclick: move |_| set_region(other_region),
                          "{t(lang, switch_key(other_region))}"
                      }
                  }
              }
          },
      }
  }
}

/// 打赏卡片（博客文章末尾、播客页底部）。服务端没配网关时不显示（DT4）。
/// 登录状态与登录弹窗在 app 层，由调用方传入：未登录点按钮打开登录弹窗。
#[component]
pub fn TipJar(source: String, signed_in: bool, on_sign_in: EventHandler<()>) -> Element {
  let lang = current_lang();
  let mut open = use_signal(|| false);
  let configured = use_resource(|| async move { payment_providers().await.unwrap_or_default() });
  let configured_list: Vec<String> = configured
    .read()
    .clone()
    .unwrap_or_default()
    .into_iter()
    .filter(|p| ProductKind::Tip.allows_provider(p))
    .collect();
  if configured_list.is_empty() {
    return rsx! {};
  }
  rsx! {
      div { class: "mt-12 flex flex-col items-center gap-3 rounded-2xl border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/50 px-6 py-8 text-center",
          p { class: "font-semibold text-slate-900 dark:text-white", "{t(lang, \"pay.tip.title\")}" }
          p { class: "text-sm text-slate-500 dark:text-slate-400", "{t(lang, \"pay.tip.body\")}" }
          if signed_in {
              Dialog { open: open(), on_open_change: move |v| open.set(v),
                  DialogTrigger {
                      class: button_class(ButtonVariant::Primary, ButtonSize::Md, UiDensity::Comfortable, "mt-2 px-6 font-semibold"),
                      "{t(lang, \"pay.tip.button\")}"
                  }
                  DialogOverlay { class: "z-[60]" }
                  DialogContent { class: "z-[60] max-w-sm gap-0 rounded-2xl",
                      DialogTitle { class: "mb-4 pr-8", "{t(lang, \"pay.tip.dialog_title\")}" }
                      DialogClose { class: "text-xl leading-none text-muted-foreground",
                          span { "aria-hidden": "true", "×" }
                          span { class: "sr-only", "{t(lang, \"pay.close\")}" }
                      }
                      if open() {
                          TipForm { source: source.clone(), configured: configured_list.clone() }
                      }
                  }
              }
          } else {
              Button {
                  class: "mt-2 px-6 font-semibold",
                  onclick: move |_| on_sign_in.call(()),
                  "{t(lang, \"pay.tip.button\")}"
              }
              p { class: "text-xs text-slate-400", "{t(lang, \"pay.tip.sign_in\")}" }
          }
      }
  }
}

/// 档位选择 + 购买表单。换档位时表单重新挂载（`key`），从选支付方式开始。
#[component]
fn TipForm(source: String, configured: Vec<String>) -> Element {
  let lang = current_lang();
  let region = use_region();
  let methods = methods_for_tip(region, &configured);
  let first_provider = methods.first().cloned();
  // 默认选中第二档（¥5 / $2），兼顾低门槛与常见打赏金额。
  let mut tier = use_signal(|| 1u32);
  let item_class = move |i: u32| {
    if tier() == i {
      "flex-1 min-w-0 px-2 whitespace-nowrap border border-primary bg-primary/5 text-primary hover:bg-primary/10"
    } else {
      "flex-1 min-w-0 px-2 whitespace-nowrap border border-input"
    }
  };
  // 档位在常量表内，取不到只可能是表被改空了；那样就不渲染表单。
  let Some(pricing) = tip_pricing(tier() as usize) else {
    return rsx! {};
  };
  rsx! {
      p { class: "text-sm text-slate-600 dark:text-slate-400 mb-3", "{t(lang, \"pay.tip.amount\")}" }
      ToggleGroup {
          class: "flex w-full gap-1.5 sm:gap-2 mb-5",
          "aria-label": t(lang, "pay.tip.amount"),
          value: tier().to_string(),
          on_value_change: move |v: String| if let Ok(i) = v.parse() { tier.set(i) },
          for i in 0..TIP_TIERS.len() as u32 {
              {
                  let label = tip_pricing(i as usize)
                    .map(|p| {
                      first_provider
                        .as_deref()
                        .and_then(|prov| p.quote(prov, region).ok())
                        .unwrap_or_else(|| p.list_price(region))
                        .label()
                    })
                    .unwrap_or_default();
                  rsx! { ToggleGroupItem { key: "{i}", value: "{i}", class: item_class(i), "{label}" } }
              }
          }
      }
      {
          let tier = tier();
          rsx! { PurchaseForm { key: "{tier}", item: Item::Tip { source: source.clone(), tier }, pricing } }
      }
  }
}

/// 订单状态 → (i18n key, 徽章样式)。
fn status_badge(status: &str) -> (&'static str, BadgeVariant) {
  match status {
    "paid" => ("pay.status.paid", BadgeVariant::Success),
    "pending" => ("pay.status.pending", BadgeVariant::Warning),
    "closed" => ("pay.status.closed", BadgeVariant::Secondary),
    "refunded" => ("pay.status.refunded", BadgeVariant::Info),
    _ => ("pay.status.failed", BadgeVariant::Destructive),
  }
}

/// 个人中心「我的订单」页（`/me/orders`）。
#[component]
pub fn MyOrdersPage() -> Element {
  let lang = current_lang();
  let site_cfg = SiteConfig::active();
  let has_membership_plans = !site_cfg.membership.valid_plans().is_empty();
  let mut res = use_resource(|| async move { list_my_orders().await.unwrap_or_default() });
  let orders: Vec<OrderInfo> = res.read().clone().unwrap_or_default();
  let loaded = res.read().is_some();
  // Pro 会员状态
  let mut mem_res = use_resource(|| async move { my_membership().await.ok().flatten() });
  let membership = mem_res.read().clone().flatten();

  rsx! {
      document::Meta { name: "robots", content: "noindex, nofollow" }
      section { class: "py-12 bg-white dark:bg-slate-950 min-h-[60vh]",
          div { class: "mx-auto max-w-4xl px-4 sm:px-6 lg:px-8",
              h1 { class: "text-2xl font-extrabold text-slate-900 dark:text-white mb-6", "{t(lang, \"pay.orders.title\")}" }

              CheckoutReturnBanner {
                  on_paid: move |_| {
                      res.restart();
                      mem_res.restart();
                  },
              }

              // Pro 会员横幅（含订阅生命周期徽章、账单门户入口与续费 CTA）
              if let Some(m) = membership {
                  {
                      let date = m.expires_at.split('T').next().unwrap_or(&m.expires_at).to_string();
                      let plan_name = m
                        .plan_id
                        .as_deref()
                        .and_then(|id| site_cfg.membership.find_plan_any(id))
                        .map(|p| p.name_for(lang).to_string());
                      let sub_status = m.subscription_status.clone();
                      let show_past_due_hint = matches!(sub_status.as_deref(), Some("past_due" | "unpaid"));
                      let show_scheduled_cancel_hint = sub_status.as_deref() == Some("scheduled_cancel");
                      let box_cls = if m.active {
                          "mb-6 rounded-xl border border-primary/30 bg-primary/5 px-5 py-4 space-y-3"
                      } else {
                          "mb-6 rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/50 px-5 py-4 space-y-3"
                      };
                      rsx! {
                          div { class: box_cls,
                              div { class: "flex flex-wrap items-center justify-between gap-4",
                                  div { class: "space-y-1",
                                      div { class: "flex flex-wrap items-center gap-2",
                                          span { class: "font-bold text-primary",
                                              if let Some(ref pn) = plan_name {
                                                  "{t(lang, \"pay.pro\")} · {pn}"
                                              } else {
                                                  "{t(lang, \"pay.pro\")}"
                                              }
                                          }
                                          if let Some(ref st) = sub_status {
                                              {
                                                  let (lbl, var) = subscription_status_badge(st);
                                                  rsx! { Badge { variant: var, style: BadgeStyle::Soft, "{t(lang, lbl)}" } }
                                              }
                                          } else if m.active {
                                              Badge { variant: BadgeVariant::Success, style: BadgeStyle::Soft, "{t(lang, \"pay.pro_active\")}" }
                                          } else {
                                              Badge { variant: BadgeVariant::Secondary, style: BadgeStyle::Soft, "{t(lang, \"pay.sub.status.expired\")}" }
                                          }
                                      }
                                      p { class: "text-sm text-slate-500 dark:text-slate-400",
                                          if m.active {
                                              "{t(lang, \"pay.pro_until\")} {date}"
                                          } else {
                                              "{t(lang, \"pay.pro_expired\")} {date}"
                                          }
                                      }
                                  }
                                  div { class: "flex flex-wrap items-center gap-2",
                                      if m.has_billing_portal {
                                          BillingPortalButton { compact: true }
                                      }
                                      if has_membership_plans && (!m.active || m.source != "creem_subscription") {
                                          Link {
                                              to: "/pricing",
                                              class: button_class(ButtonVariant::Primary, ButtonSize::Sm, UiDensity::Comfortable, ""),
                                              "{t(lang, \"pay.membership.renew_cta\")}"
                                          }
                                      }
                                  }
                              }
                              if show_past_due_hint {
                                  p { role: "alert", class: "text-xs text-amber-700 dark:text-amber-300",
                                      "{t(lang, \"pay.sub.past_due_hint\")}"
                                  }
                              }
                              if show_scheduled_cancel_hint {
                                  p { class: "text-xs text-muted-foreground",
                                      "{t(lang, \"pay.sub.scheduled_cancel_hint\")} {date}"
                                  }
                              }
                          }
                      }
                  }
              } else if has_membership_plans {
                  div { class: "mb-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border bg-muted/40 px-5 py-4 text-sm",
                      span { class: "text-muted-foreground", "{t(lang, \"pay.membership.upsell_hint\")}" }
                      Link {
                          to: "/pricing",
                          class: button_class(ButtonVariant::Outline, ButtonSize::Sm, UiDensity::Comfortable, ""),
                          "{t(lang, \"pay.membership.view_plans\")}"
                      }
                  }
              }

              if !loaded {
                  div { class: "flex items-center justify-center py-16",
                      Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                  }
              } else if orders.is_empty() {
                  div { class: "rounded-2xl border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/50 p-12 text-center",
                      p { class: "text-slate-400", "{t(lang, \"pay.orders.empty\")}" }
                      Link { to: "/course", class: "inline-block mt-4 text-sm font-medium text-primary hover:underline", "{t(lang, \"pay.orders.browse\")}" }
                  }
              } else {
                  div { class: "rounded-xl border border-slate-200 dark:border-slate-800 overflow-hidden",
                      Table { striped: true, sticky_header: true,
                          TableHeader { class: "bg-muted",
                              TableRow {
                                  TableHead { class: "h-10 px-4", "{t(lang, \"pay.orders.item\")}" }
                                  TableHead { class: "h-10 px-4", "{t(lang, \"pay.orders.amount\")}" }
                                  TableHead { class: "h-10 px-4", "{t(lang, \"pay.orders.channel\")}" }
                                  TableHead { class: "h-10 px-4", "{t(lang, \"pay.orders.status\")}" }
                                  TableHead { class: "h-10 px-4", "{t(lang, \"pay.orders.created\")}" }
                              }
                          }
                          TableBody {
                              for o in orders.into_iter() {
                                  {
                                      let (label, badge) = status_badge(&o.status);
                                      let amount = Price { amount: o.amount, currency: o.currency.clone() }.label();
                                      let chan = t(lang, channel_key(&o.provider));
                                      let date = o.created_at.split('T').next().unwrap_or(&o.created_at).to_string();
                                      let membership_label = site_cfg
                                        .membership
                                        .find_plan_any(&o.product_ref)
                                        .map(|p| p.name_for(lang).to_string())
                                        .unwrap_or_else(|| format!("{} · {}", t(lang, "pay.pro"), o.product_ref));
                                      rsx! {
                                          TableRow { key: "{o.out_trade_no}",
                                              TableCell { class: "px-4 py-2",
                                                  match o.product_kind {
                                                      ProductKind::Course => rsx! {
                                                          Link { to: format!("/course/{}", o.product_ref), class: "hover:text-primary", "{o.product_ref}" }
                                                      },
                                                      ProductKind::Membership => rsx! {
                                                          Link { to: "/pricing", class: "hover:text-primary", "{membership_label}" }
                                                      },
                                                      ProductKind::Tip => rsx! {
                                                          span { "{t(lang, \"pay.orders.tip\")} · " }
                                                          Link { to: o.product_ref.clone(), class: "text-slate-400 hover:text-primary", "{o.product_ref}" }
                                                      },
                                                  }
                                              }
                                              TableCell { class: "px-4 py-2 font-medium", "{amount}" }
                                              TableCell { class: "px-4 py-2 text-slate-400", "{chan}" }
                                              TableCell { class: "px-4 py-2",
                                                  Badge { variant: badge, style: BadgeStyle::Soft, "{t(lang, label)}" }
                                              }
                                              TableCell { class: "px-4 py-2 text-slate-400 text-xs", "{date}" }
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
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn order_token_validation_accepts_normal_ids_and_rejects_injection() {
    assert!(is_valid_order_token("RIE17600000001abcdef01"));
    assert!(is_valid_order_token("CREEM_SUB_tran-123"));
    for bad in ["", "   ", "a/b", "a?b=1", "a&b=2", "<script>", &"x".repeat(65)] {
      assert!(!is_valid_order_token(bad), "{bad}");
    }
  }

  #[test]
  fn subscription_status_badges_cover_all_lifecycle_states() {
    for status in [
      "active",
      "trialing",
      "scheduled_cancel",
      "past_due",
      "unpaid",
      "paused",
      "canceled",
      "expired",
    ] {
      let (key, _) = subscription_status_badge(status);
      assert!(key.starts_with("pay.sub.status."), "{status} -> {key}");
    }
  }
}
