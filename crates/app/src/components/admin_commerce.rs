//! `/admin` 商业化与权益摘要面板（`course` feature 门控）。
//!
//! 放在 app 组合根而非 `module-admin`：避免 admin 模块反向依赖 `module-course`。
//! 无论 `payments` feature 开/关均可安全渲染（未开支付时只显示 Pro 会员与手动权益统计）。

use dioxus::prelude::*;
use dioxus::router::Link;
use dioxus_shadcn::{Spinner, SpinnerSize};
use module_course::pricing::Price;
use module_course::server::{admin_commerce_overview, CurrencyRevenue, DailyOrderPoint};

fn format_revenue_list(items: &[CurrencyRevenue]) -> String {
  let parts: Vec<String> = items
    .iter()
    .filter(|r| r.paid_cents > 0)
    .map(|r| Price { amount: r.paid_cents, currency: r.currency.clone() }.label())
    .collect();
  if parts.is_empty() {
    "¥0".to_string()
  } else {
    parts.join(" + ")
  }
}

fn format_refund_list(items: &[CurrencyRevenue]) -> Option<String> {
  let parts: Vec<String> = items
    .iter()
    .filter(|r| r.refunded_cents > 0)
    .map(|r| Price { amount: r.refunded_cents, currency: r.currency.clone() }.label())
    .collect();
  (!parts.is_empty()).then(|| parts.join(" + "))
}

fn format_day_tooltip(d: &DailyOrderPoint) -> String {
  let mut money = Vec::new();
  if d.cny_cents > 0 {
    money.push(Price { amount: d.cny_cents, currency: "CNY".to_string() }.label());
  }
  if d.usd_cents > 0 {
    money.push(Price { amount: d.usd_cents, currency: "USD".to_string() }.label());
  }
  if money.is_empty() {
    format!("{}：{} 笔已支付", d.day, d.paid_count)
  } else {
    format!("{}：{} 笔（{}）", d.day, d.paid_count, money.join(" + "))
  }
}

#[component]
pub fn AdminCommercePanel() -> Element {
  let res = use_resource(|| async move { admin_commerce_overview().await.ok() });
  let data = res.read().as_ref().cloned().flatten();

  rsx! {
      div { class: "mb-8 rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900/40 p-5",
          div { class: "flex items-center justify-between gap-4 mb-4 flex-wrap",
              div {
                  h2 { class: "text-base font-bold text-slate-900 dark:text-white", "付费与会员" }
                  p { class: "text-xs text-slate-500 dark:text-slate-400 mt-0.5",
                      "Pro 会员、课程权益与在线支付实收汇总"
                  }
              }
              Link {
                  to: "/admin/entitlements",
                  class: "text-xs font-semibold text-primary hover:underline",
                  "管理权益与订单 →"
              }
          }

          match data {
              None => rsx! {
                  div { class: "flex items-center justify-center py-8",
                      Spinner { size: SpinnerSize::Md, class: "border-t-primary" }
                  }
              },
              Some(c) => {
                  let total_rev = format_revenue_list(&c.revenue_by_currency);
                  let rev_30d = format_revenue_list(&c.revenue_30d_by_currency);
                  let refund_total = format_refund_list(&c.revenue_by_currency);
                  let max_daily = c.recent_daily.iter().map(|d| d.paid_count).max().unwrap_or(0);
                  rsx! {
                      div { class: "grid grid-cols-2 lg:grid-cols-4 gap-3.5",
                          div { class: "rounded-lg border border-slate-100 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/40 p-4",
                              div { class: "text-xs text-slate-500 dark:text-slate-400 mb-1", "有效 Pro 会员" }
                              div { class: "text-2xl font-extrabold tabular-nums text-slate-900 dark:text-white", "{c.active_pro_members}" }
                              div { class: "text-xs text-slate-400 mt-1", "累计 {c.total_pro_members} 条记录" }
                          }
                          div { class: "rounded-lg border border-slate-100 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/40 p-4",
                              div { class: "text-xs text-slate-500 dark:text-slate-400 mb-1", "课程权益" }
                              div { class: "text-2xl font-extrabold tabular-nums text-slate-900 dark:text-white", "{c.total_entitlements}" }
                              div { class: "text-xs text-slate-400 mt-1", "购课 {c.purchased_entitlements} · 手授 {c.admin_granted_entitlements}" }
                          }
                          if c.payments_enabled {
                              div { class: "rounded-lg border border-slate-100 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/40 p-4",
                                  div { class: "text-xs text-slate-500 dark:text-slate-400 mb-1", "累计实收（不含退款）" }
                                  div { class: "text-2xl font-extrabold tabular-nums text-emerald-700 dark:text-emerald-400 truncate", "{total_rev}" }
                                  div { class: "text-xs text-slate-400 mt-1 truncate", "近 30 日 {rev_30d}" }
                              }
                              div { class: "rounded-lg border border-slate-100 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/40 p-4",
                                  div { class: "text-xs text-slate-500 dark:text-slate-400 mb-1", "已支付订单" }
                                  div { class: "text-2xl font-extrabold tabular-nums text-slate-900 dark:text-white", "{c.paid_order_count}" }
                                  div { class: "text-xs text-slate-400 mt-1",
                                      "课程 {c.course_paid_count} · 会员 {c.membership_paid_count} · 打赏 {c.tip_paid_count} · 待付 {c.pending_order_count} · 退款 {c.refunded_order_count}"
                                      if let Some(ref rf) = refund_total {
                                          "（{rf}）"
                                      }
                                  }
                              }
                          }
                      }

                      if c.payments_enabled && !c.recent_daily.is_empty() {
                          div { class: "mt-5 pt-4 border-t border-slate-100 dark:border-slate-800",
                              div { class: "flex items-center justify-between text-xs text-slate-500 dark:text-slate-400 mb-2",
                                  span { "近 14 日已支付订单趋势（UTC）" }
                                  span { class: "tabular-nums", "单日峰值 {max_daily} 笔" }
                              }
                              div { class: "grid grid-cols-14 gap-1.5 h-20",
                                  for d in c.recent_daily.iter() {
                                      {
                                          let pct = if max_daily > 0 && d.paid_count > 0 {
                                              ((d.paid_count as f64 / max_daily as f64) * 100.0).clamp(16.0, 100.0)
                                          } else {
                                              6.0
                                          };
                                          let bar_cls = if d.paid_count > 0 {
                                              "w-full rounded-t bg-primary/80 hover:bg-primary transition-colors"
                                          } else {
                                              "w-full rounded-t bg-slate-200 dark:bg-slate-800"
                                          };
                                          let tip = format_day_tooltip(d);
                                          let short_day = d.day.get(5..).unwrap_or(&d.day);
                                          rsx! {
                                              div {
                                                  key: "{d.day}",
                                                  class: "flex flex-col items-center h-full gap-1",
                                                  title: "{tip}",
                                                  div { class: "w-full flex-1 flex items-end",
                                                      div { class: "{bar_cls}", style: "height: {pct:.0}%" }
                                                  }
                                                  span { class: "text-[10px] leading-none tabular-nums text-slate-400 hidden sm:inline", "{short_day}" }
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
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn format_revenue_list_handles_empty_and_multi_currency() {
    assert_eq!(format_revenue_list(&[]), "¥0");
    let rows = vec![
      CurrencyRevenue {
        currency: "CNY".into(),
        paid_cents: 10_000,
        refunded_cents: 100,
        paid_count: 2,
        refunded_count: 1,
      },
      CurrencyRevenue {
        currency: "USD".into(),
        paid_cents: 1950,
        refunded_cents: 0,
        paid_count: 1,
        refunded_count: 0,
      },
    ];
    assert_eq!(format_revenue_list(&rows), "¥100 + $19.50");
    assert_eq!(format_refund_list(&rows).as_deref(), Some("¥1"));
  }
}
