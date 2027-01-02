//! Creem Merchant of Record 集成（server-only，feature = "creem"；docs/PAYMENT_SPEC.md §16）。
//!
//! 走 Creem 托管收银台（`POST /v1/checkouts` → 跳转 `checkout_url`），本站不接触卡号，
//! 零第三方前端脚本，严格保持无 `'unsafe-eval'` CSP：
//! - 下单：`POST {api_base}/v1/checkouts`，`x-api-key` 鉴权；`creem_test_*` 密钥自动路由至
//!   `https://test-api.creem.io`，亦可通过 `CREEM_API_BASE` 显式覆盖。
//! - 回调：`creem-signature` 头为原始 body 字节的 `HMAC-SHA256` 十六进制摘要，由宿主侧
//!   [`verify_notify`] 常数时间验签后交 [`CreemProvider::parse_notify`] 中立化。
//! - 税费与币种：Creem 作为 MoR 在 `tax_mode=exclusive` 下会在 `order.amount_paid` 叠加
//!   VAT/销售税，而 `order.amount` 与 `order.currency` 对应商品原始标价；回调核验以
//!   `order.amount` + `order.currency` 为准，`txn_id` 存储 `object.order.id`（`ord_...`）
//!   以供 `refund.created` / `dispute.created` 反查订单并撤销权益。
//! - 查单 / 管理台主动退款：当前版本保持 trait 默认 `PayError::Unsupported`（对账循环安全
//!   跳过，退款在 Creem 后台操作后由 `refund.created` webhook 回推自动撤权）。

use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::crypto::env_nonempty;
use crate::{
  NotifyPayload, OrderCall, OrderRequest, PayAction, PayError, PayRequest, PaymentEvent,
  PaymentProvider, EVENT_STATUS_SUCCESS,
};

const LIVE_API_BASE: &str = "https://api.creem.io";
const TEST_API_BASE: &str = "https://test-api.creem.io";
/// Creem `custom_price` 允许的最小/最大单位值（分，100 = $1.00）。
const MIN_CUSTOM_PRICE_CENTS: i64 = 100;
const MAX_CUSTOM_PRICE_CENTS: i64 = 99_999_999;

pub struct CreemConfig {
  api_key: String,
  webhook_secret: String,
  pub api_base: String,
  pub default_product_id: Option<String>,
  /// 站点公网根地址（`PAY_NOTIFY_BASE`），拼 `success_url`。
  pub return_base: String,
}

impl CreemConfig {
  /// 构造配置（按 `api_key` 前缀自动路由 `test-api.creem.io` / `api.creem.io`）。
  pub fn new(
    api_key: impl Into<String>,
    webhook_secret: impl Into<String>,
    return_base: impl Into<String>,
  ) -> Self {
    let api_key = api_key.into();
    let api_base = default_api_base(&api_key).to_string();
    Self {
      api_key,
      webhook_secret: webhook_secret.into(),
      api_base,
      default_product_id: None,
      return_base: return_base.into().trim_end_matches('/').to_string(),
    }
  }
}

/// [`config`] 必读的变量，启动自检用（`CREEM_API_BASE`、`CREEM_DEFAULT_PRODUCT_ID` 可选）。
pub(crate) const REQUIRED_ENV: &[&str] =
  &["CREEM_API_KEY", "CREEM_WEBHOOK_SECRET", "PAY_NOTIFY_BASE"];

fn default_api_base(api_key: &str) -> &'static str {
  if api_key.starts_with("creem_test_") {
    TEST_API_BASE
  } else {
    LIVE_API_BASE
  }
}

/// 加载配置；任一必填项缺失 → None（Creem 下单将报「未配置」）。
pub fn config() -> Option<CreemConfig> {
  let api_key = env_nonempty("CREEM_API_KEY")?;
  let webhook_secret = env_nonempty("CREEM_WEBHOOK_SECRET")?;
  let return_base = env_nonempty("PAY_NOTIFY_BASE")?.trim_end_matches('/').to_string();
  let api_base = env_nonempty("CREEM_API_BASE")
    .unwrap_or_else(|| default_api_base(&api_key).to_string())
    .trim_end_matches('/')
    .to_string();
  let default_product_id = env_nonempty("CREEM_DEFAULT_PRODUCT_ID");
  Some(CreemConfig { api_key, webhook_secret, api_base, default_product_id, return_base })
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
  let trimmed = s.trim();
  if trimmed.is_empty() || !trimmed.len().is_multiple_of(2) {
    return None;
  }
  (0..trimmed.len())
    .step_by(2)
    .map(|i| u8::from_str_radix(trimmed.get(i..i + 2)?, 16).ok())
    .collect()
}

/// 校验 `creem-signature` 头：对原始请求体做 `HMAC-SHA256(body, webhook_secret)` 并常数时间比较。
pub fn verify_signature(webhook_secret: &str, header: &str, body: &str) -> bool {
  if webhook_secret.is_empty() {
    return false;
  }
  let Some(sig) = hex_decode(header) else {
    return false;
  };
  let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(webhook_secret.as_bytes()) else {
    return false;
  };
  mac.update(body.as_bytes());
  mac.verify_slice(&sig).is_ok()
}

/// 用配置里的 webhook secret 校验回调（与 alipay / wechat / stripe 的 `verify_notify` 同形）。
pub fn verify_notify(cfg: &CreemConfig, header: &str, body: &str) -> bool {
  verify_signature(&cfg.webhook_secret, header, body)
}

fn str_field(v: &serde_json::Value) -> Option<String> {
  v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(ToString::to_string)
}

/// 兼容 Creem 在不同事件中对 `customer` / `product` / `subscription` 采用纯字符串 ID 或 `{ "id": "..." }` 嵌套对象的双形态。
fn id_field(v: &serde_json::Value) -> Option<String> {
  str_field(v).or_else(|| str_field(&v["id"]))
}

fn parse_rfc3339(v: &serde_json::Value) -> Option<chrono::DateTime<chrono::FixedOffset>> {
  let raw = str_field(v)?;
  chrono::DateTime::parse_from_rfc3339(&raw).ok()
}

fn parse_millis(v: &serde_json::Value) -> Option<chrono::DateTime<chrono::FixedOffset>> {
  let ms = v.as_i64()?;
  chrono::DateTime::from_timestamp_millis(ms).map(|dt| dt.fixed_offset())
}

fn parse_meta_i32(v: &serde_json::Value) -> Option<i32> {
  if let Some(n) = v.as_i64() {
    return i32::try_from(n).ok().filter(|&id| id > 0);
  }
  str_field(v)?.parse::<i32>().ok().filter(|&id| id > 0)
}

fn is_valid_https_url(raw: &str) -> bool {
  if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
    return false;
  }
  let Ok(parsed) = url::Url::parse(raw) else {
    return false;
  };
  parsed.scheme() == "https"
    && parsed.host_str().is_some_and(|h| !h.is_empty() && h.contains('.'))
    && parsed.username().is_empty()
    && parsed.password().is_none()
}

/// `checkout.completed` 携带的客户与订阅上下文（供一次性/周期会员发货落库绑定）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CreemCheckoutContext {
  pub customer_id: Option<String>,
  pub subscription_id: Option<String>,
  pub subscription_status: Option<String>,
  pub product_id: Option<String>,
  pub current_period_end: Option<chrono::DateTime<chrono::FixedOffset>>,
  pub is_recurring: bool,
}

/// 从已验签的 `checkout.completed` webhook 提取客户与订阅上下文。
pub fn checkout_context(event: &serde_json::Value) -> CreemCheckoutContext {
  let obj = &event["object"];
  let sub = &obj["subscription"];
  let customer_id = id_field(&obj["customer"])
    .or_else(|| id_field(&sub["customer"]))
    .or_else(|| id_field(&obj["order"]["customer"]));
  let subscription_id = id_field(sub);
  let subscription_status = str_field(&sub["status"]);
  let product_id = id_field(&obj["product"])
    .or_else(|| id_field(&sub["product"]))
    .or_else(|| id_field(&obj["order"]["product"]));
  let current_period_end = parse_rfc3339(&sub["current_period_end_date"]);
  let is_recurring = obj["order"]["type"].as_str() == Some("recurring")
    || obj["product"]["billing_type"].as_str() == Some("recurring")
    || subscription_id.is_some();
  CreemCheckoutContext {
    customer_id,
    subscription_id,
    subscription_status,
    product_id,
    current_period_end,
    is_recurring,
  }
}

/// Creem 官方 `subscription.*` 生命周期事件类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreemSubscriptionEventKind {
  Paid,
  Active,
  Trialing,
  Update,
  ScheduledCancel,
  PastDue,
  Unpaid,
  Paused,
  Canceled,
  Expired,
}

impl CreemSubscriptionEventKind {
  /// 依据事件类型与报文 `object.status` 规范化订阅状态。
  /// 注：Creem `subscription.expired` 报文中 `object.status` 可能仍为 `"active"`，须以事件语义归一化为 `"expired"`。
  pub fn effective_status(self, raw_status: Option<&str>) -> &'static str {
    match self {
      Self::Paid | Self::Active => "active",
      Self::Trialing => "trialing",
      Self::ScheduledCancel => "scheduled_cancel",
      Self::PastDue => "past_due",
      Self::Unpaid => "unpaid",
      Self::Paused => "paused",
      Self::Canceled => "canceled",
      Self::Expired => "expired",
      Self::Update => match raw_status.unwrap_or("") {
        "trialing" => "trialing",
        "scheduled_cancel" => "scheduled_cancel",
        "past_due" => "past_due",
        "unpaid" => "unpaid",
        "paused" => "paused",
        "canceled" => "canceled",
        "expired" => "expired",
        _ => "active",
      },
    }
  }
}

/// `subscription.paid` 等事件携带的最新一期交易快照（`last_transaction`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreemSubscriptionTransaction {
  pub id: String,
  pub order_id: Option<String>,
  pub amount_cents: i64,
  pub currency: String,
  pub status: String,
}

/// 已验签的 Creem `subscription.*` 生命周期事件（规范化中立结构）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreemSubscriptionEvent {
  pub kind: CreemSubscriptionEventKind,
  pub subscription_id: String,
  pub customer_id: Option<String>,
  pub product_id: Option<String>,
  pub status: String,
  pub current_period_start: Option<chrono::DateTime<chrono::FixedOffset>>,
  pub current_period_end: Option<chrono::DateTime<chrono::FixedOffset>>,
  pub metadata_user_id: Option<i32>,
  pub metadata_out_trade_no: Option<String>,
  pub metadata_plan_id: Option<String>,
  pub last_transaction: Option<CreemSubscriptionTransaction>,
}

/// 解析已验签的 Creem `subscription.*` webhook 事件。
/// - 非 `subscription.*` 或未来未知子事件返回 `Ok(None)`；
/// - 已知 `subscription.*` 缺少关键 `object.id` 时返回 `Err(PayError::Parse)`（fail-closed 返回 400）。
pub fn parse_subscription_event(
  event: &serde_json::Value,
) -> Result<Option<CreemSubscriptionEvent>, PayError> {
  let Some(event_type) = event["eventType"].as_str() else {
    return Ok(None);
  };
  let kind = match event_type {
    "subscription.paid" => CreemSubscriptionEventKind::Paid,
    "subscription.active" => CreemSubscriptionEventKind::Active,
    "subscription.trialing" => CreemSubscriptionEventKind::Trialing,
    "subscription.update" => CreemSubscriptionEventKind::Update,
    "subscription.scheduled_cancel" => CreemSubscriptionEventKind::ScheduledCancel,
    "subscription.past_due" => CreemSubscriptionEventKind::PastDue,
    "subscription.unpaid" => CreemSubscriptionEventKind::Unpaid,
    "subscription.paused" => CreemSubscriptionEventKind::Paused,
    "subscription.canceled" => CreemSubscriptionEventKind::Canceled,
    "subscription.expired" => CreemSubscriptionEventKind::Expired,
    _ => return Ok(None),
  };

  let obj = &event["object"];
  let subscription_id =
    id_field(obj).ok_or_else(|| PayError::Parse(format!("Creem {event_type} 回调缺 object.id")))?;
  let customer_id = id_field(&obj["customer"]);
  let product_id = id_field(&obj["product"]);
  let raw_status = str_field(&obj["status"]);
  let status = kind.effective_status(raw_status.as_deref()).to_string();

  let tx_val = &obj["last_transaction"];
  let last_transaction = str_field(&tx_val["id"]).map(|id| CreemSubscriptionTransaction {
    id,
    order_id: str_field(&tx_val["order"]),
    amount_cents: tx_val["amount"].as_i64().unwrap_or(0),
    currency: str_field(&tx_val["currency"])
      .map(|c| c.to_ascii_uppercase())
      .unwrap_or_else(|| "USD".to_string()),
    status: str_field(&tx_val["status"]).unwrap_or_default(),
  });

  let current_period_start = parse_rfc3339(&obj["current_period_start_date"])
    .or_else(|| parse_millis(&tx_val["period_start"]));
  let current_period_end =
    parse_rfc3339(&obj["current_period_end_date"]).or_else(|| parse_millis(&tx_val["period_end"]));

  let meta = &obj["metadata"];
  let metadata_user_id = parse_meta_i32(&meta["user_id"]);
  let metadata_out_trade_no = str_field(&meta["out_trade_no"]);
  let metadata_plan_id = str_field(&meta["plan_id"]);

  Ok(Some(CreemSubscriptionEvent {
    kind,
    subscription_id,
    customer_id,
    product_id,
    status,
    current_period_start,
    current_period_end,
    metadata_user_id,
    metadata_out_trade_no,
    metadata_plan_id,
    last_transaction,
  }))
}

/// 从已验签的 Creem `checkout.*` webhook 中提取我方订单号（`out_trade_no`）。
/// 返回 `None` 表示该结账不带本站订单引用（例如 Creem Dashboard 托管的静态直购链接）。
pub fn checkout_out_trade_no(event: &serde_json::Value) -> Option<String> {
  let obj = &event["object"];
  str_field(&obj["request_id"])
    .or_else(|| str_field(&obj["order"]["request_id"]))
    .or_else(|| str_field(&obj["metadata"]["out_trade_no"]))
}

/// 已验签的 Creem webhook 若表示资金已全额退回或发生拒付，返回对应的 Creem `order.id`
/// （即订单表 `orders.provider_txn`）：
/// - `dispute.created`：资金冻结/拒付，直接撤权；
/// - `refund.created`：仅全额退款时撤权（按 Creem 文档以同币种 `refund_amount >= transaction.amount_paid`
///   判定；若缺少 `transaction.amount_paid`，回退检查 `order.status == "refunded"` 或
///   `refund_amount >= order.amount_paid`）；部分退款不撤权。
pub fn reversed_order_id(event: &serde_json::Value) -> Option<String> {
  let obj = &event["object"];
  let reversed = match event["eventType"].as_str()? {
    "dispute.created" => true,
    "refund.created" => {
      let refund_amount = obj["refund_amount"].as_i64();
      let tx_paid = obj["transaction"]["amount_paid"].as_i64();
      let order_paid = obj["order"]["amount_paid"].as_i64();
      match (refund_amount, tx_paid) {
        (Some(ref_amt), Some(paid)) if paid > 0 => ref_amt >= paid,
        (Some(ref_amt), _) if order_paid.is_some_and(|p| p > 0) => {
          order_paid.is_some_and(|paid| ref_amt >= paid)
        }
        _ => obj["order"]["status"].as_str() == Some("refunded"),
      }
    }
    _ => false,
  };
  if reversed {
    str_field(&obj["order"]["id"]).or_else(|| str_field(&obj["transaction"]["order"]))
  } else {
    None
  }
}

pub struct CreemProvider {
  cfg: CreemConfig,
}

impl CreemProvider {
  pub fn new(cfg: CreemConfig) -> Self {
    Self { cfg }
  }

  /// 从环境变量加载；未配置 → `PayError::Unconfigured`。
  pub fn from_env() -> Result<Self, PayError> {
    config().map(Self::new).ok_or_else(|| PayError::Unconfigured("缺 CREEM_* 环境变量".to_string()))
  }

  pub fn config(&self) -> &CreemConfig {
    &self.cfg
  }

  /// 构造 Creem Customer Billing Portal 链接请求（`POST /v1/customers/billing`）。
  pub fn build_portal_request(&self, customer_id: &str) -> Result<PayRequest, PayError> {
    let cid = customer_id.trim();
    if cid.is_empty() || cid.chars().any(|c| c.is_whitespace() || c.is_control()) {
      return Err(PayError::Gateway("无效的 Creem customer_id".to_string()));
    }
    let body = serde_json::json!({ "customer_id": cid }).to_string();
    Ok(PayRequest {
      url: format!("{}/v1/customers/billing", self.cfg.api_base),
      method: "POST".to_string(),
      headers: vec![
        ("x-api-key".to_string(), self.cfg.api_key.clone()),
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "application/json".to_string()),
      ],
      body,
      body_is_form: false,
      form: vec![],
      sign_payload: None,
    })
  }

  /// 解析 Customer Billing Portal 响应并强制校验 `https://` 跳转链接安全。
  pub fn parse_portal_response(&self, body: &str) -> Result<String, PayError> {
    let json: serde_json::Value = serde_json::from_str(body)
      .map_err(|e| PayError::Parse(format!("解析 Creem 账单门户响应失败: {e}")))?;
    if let Some(link) = str_field(&json["customer_portal_link"]) {
      if is_valid_https_url(&link) {
        return Ok(link);
      }
      return Err(PayError::Parse("Creem 账单门户返回了非法的跳转链接".to_string()));
    }
    let detail =
      extract_error_message(&json).unwrap_or_else(|| "Creem 未返回 customer_portal_link".into());
    Err(PayError::Gateway(format!("获取 Creem 账单门户失败: {detail}")))
  }
}

fn extract_error_message(json: &serde_json::Value) -> Option<String> {
  if let Some(msg) = str_field(&json["message"]) {
    return Some(msg);
  }
  if let Some(arr) = json["message"].as_array() {
    let joined: Vec<&str> = arr.iter().filter_map(|v| v.as_str()).collect();
    if !joined.is_empty() {
      return Some(joined.join("; "));
    }
  }
  str_field(&json["error"])
}

impl PaymentProvider for CreemProvider {
  fn name(&self) -> &'static str {
    "creem"
  }

  fn build_order(&self, req: &OrderRequest) -> Result<OrderCall, PayError> {
    let dedicated_product =
      req.provider_product_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let (product_id, use_custom_price) = match dedicated_product {
      Some(id) => (id, false),
      None => match self.cfg.default_product_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
      {
        Some(id) => (id, true),
        None => {
          return Err(PayError::Gateway(
            "Creem 下单缺少 product_id（请在课程 course.yaml 设置 creem_product_id 或配置 CREEM_DEFAULT_PRODUCT_ID）"
              .to_string(),
          ));
        }
      },
    };

    let clean_return_path = crate::sanitize_return_path(&req.return_path).unwrap_or("/me/orders");
    let success_url =
      format!("{}{clean_return_path}?checkout_order={}", self.cfg.return_base, req.out_trade_no);
    let mut metadata = serde_json::Map::new();
    for (k, v) in &req.metadata {
      if !k.trim().is_empty() && !v.trim().is_empty() {
        metadata.insert(k.clone(), serde_json::Value::String(v.clone()));
      }
    }
    metadata
      .insert("out_trade_no".to_string(), serde_json::Value::String(req.out_trade_no.clone()));

    let mut payload = serde_json::json!({
      "product_id": product_id,
      "request_id": req.out_trade_no,
      "units": 1,
      "success_url": success_url,
      "metadata": metadata,
    });
    if let Some(email) = req.customer_email.as_deref().map(str::trim).filter(|e| {
      !e.is_empty() && e.contains('@') && !e.chars().any(|c| c.is_whitespace() || c.is_control())
    }) {
      if let Some(obj) = payload.as_object_mut() {
        obj.insert("customer".to_string(), serde_json::json!({ "email": email }));
      }
    }
    if use_custom_price {
      if !(MIN_CUSTOM_PRICE_CENTS..=MAX_CUSTOM_PRICE_CENTS).contains(&req.amount_cents) {
        return Err(PayError::Gateway(format!(
          "Creem custom_price 必须在 {MIN_CUSTOM_PRICE_CENTS}..={MAX_CUSTOM_PRICE_CENTS} 分之间"
        )));
      }
      if let Some(obj) = payload.as_object_mut() {
        obj.insert("custom_price".to_string(), serde_json::json!(req.amount_cents));
      }
    }

    Ok(OrderCall::Http(PayRequest {
      url: format!("{}/v1/checkouts", self.cfg.api_base),
      method: "POST".to_string(),
      headers: vec![
        ("x-api-key".to_string(), self.cfg.api_key.clone()),
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "application/json".to_string()),
      ],
      body: payload.to_string(),
      body_is_form: false,
      form: vec![],
      sign_payload: None,
    }))
  }

  fn parse_order_response(&self, _req: &OrderRequest, body: &str) -> Result<PayAction, PayError> {
    let json: serde_json::Value = serde_json::from_str(body)
      .map_err(|e| PayError::Parse(format!("解析 Creem 响应失败: {e}")))?;
    if let Some(url) = str_field(&json["checkout_url"]) {
      return Ok(PayAction::PayUrl(url));
    }
    let detail = extract_error_message(&json).unwrap_or_else(|| "Creem 未返回 checkout_url".into());
    Err(PayError::Gateway(format!("Creem 下单失败: {detail}")))
  }

  /// 已验签的 Creem webhook 事件 → 中立支付事件。
  /// 仅 `eventType == "checkout.completed"` 且 `object.order.status == "paid"`
  ///（以及 `object.status` 为空或 `"completed"`）视作支付成功；要求 `order.currency` 非空。
  fn parse_notify(&self, payload: &NotifyPayload) -> Result<PaymentEvent, PayError> {
    let NotifyPayload::Json(event) = payload else {
      return Err(PayError::Parse("creem 回调应为 JSON".to_string()));
    };
    let kind = event["eventType"].as_str().unwrap_or("");
    let obj = &event["object"];
    let out_trade_no = checkout_out_trade_no(event)
      .ok_or_else(|| PayError::Parse("Creem 回调缺 request_id / metadata.out_trade_no".into()))?;
    let order = &obj["order"];
    let order_status = order["status"].as_str().unwrap_or("");
    let checkout_status = obj["status"].as_str().unwrap_or("");
    let paid = kind == "checkout.completed"
      && order_status == "paid"
      && (checkout_status.is_empty() || checkout_status == "completed");
    let currency = str_field(&order["currency"]).map(|c| c.to_ascii_uppercase());
    if paid && currency.is_none() {
      return Err(PayError::Parse("Creem 回调缺 order.currency".to_string()));
    }
    Ok(PaymentEvent {
      provider: "creem".to_string(),
      out_trade_no,
      amount_cents: order["amount"].as_i64().unwrap_or(-1),
      currency,
      status: if paid {
        EVENT_STATUS_SUCCESS.to_string()
      } else {
        format!("{kind}:{order_status}")
      },
      txn_id: str_field(&order["id"]).or_else(|| str_field(&obj["id"])),
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const SECRET: &str = "whsec_creem_test_secret";
  const BODY: &str = r#"{"id":"evt_creem_1","eventType":"checkout.completed"}"#;
  /// Python 独立算出：`hmac.new(b"whsec_creem_test_secret", BODY, hashlib.sha256).hexdigest()`。
  const SIG: &str = "9d2912ddfdb9a21a03143e56114d4bf2c3641ab70d5a471fa87709710d69267f";

  fn provider(default_product_id: Option<&str>, api_key: &str) -> CreemProvider {
    CreemProvider::new(CreemConfig {
      api_key: api_key.into(),
      webhook_secret: SECRET.into(),
      api_base: default_api_base(api_key).into(),
      default_product_id: default_product_id.map(ToString::to_string),
      return_base: "https://example.com".into(),
    })
  }

  fn header_get<'a>(pr: &'a PayRequest, key: &str) -> Option<&'a str> {
    pr.headers.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
  }

  fn sample_req(product_id: Option<&str>, amount_cents: i64) -> OrderRequest {
    OrderRequest {
      out_trade_no: "RIE1".into(),
      subject: "Rust Systems".into(),
      amount_cents,
      currency: "USD".into(),
      scene: "page".into(),
      client_ip: None,
      return_path: "/course/rust-systems".into(),
      provider_product_id: product_id.map(ToString::to_string),
      metadata: Default::default(),
      customer_email: None,
    }
  }

  #[test]
  fn signature_accepts_valid_and_rejects_tampered_or_malformed() {
    assert!(verify_signature(SECRET, SIG, BODY));
    assert!(verify_signature(SECRET, &SIG.to_uppercase(), BODY));
    // Red negative controls: tampered body, wrong secret, bad hex, truncated, empty
    assert!(!verify_signature(SECRET, SIG, &BODY.replace("evt_creem_1", "evt_creem_2")));
    assert!(!verify_signature("whsec_wrong", SIG, BODY));
    assert!(!verify_signature(SECRET, "zzzz", BODY));
    assert!(!verify_signature(SECRET, &SIG[..62], BODY));
    assert!(!verify_signature(SECRET, "", BODY));
    assert!(!verify_signature("", SIG, BODY));
  }

  #[test]
  fn build_order_uses_dedicated_product_without_custom_price_and_auto_routes_test_api() {
    let p = provider(Some("prod_default"), "creem_test_abc123");
    let OrderCall::Http(pr) = p.build_order(&sample_req(Some("prod_course_1"), 1900)).unwrap()
    else {
      panic!("Creem checkout requires HTTP");
    };
    assert_eq!(pr.url, "https://test-api.creem.io/v1/checkouts");
    assert_eq!(pr.method, "POST");
    assert!(!pr.body_is_form);
    assert_eq!(header_get(&pr, "x-api-key"), Some("creem_test_abc123"));
    assert_eq!(header_get(&pr, "Content-Type"), Some("application/json"));
    let body: serde_json::Value = serde_json::from_str(&pr.body).unwrap();
    assert_eq!(body["product_id"], "prod_course_1");
    assert_eq!(body["request_id"], "RIE1");
    assert_eq!(body["units"], 1);
    assert_eq!(body["success_url"], "https://example.com/course/rust-systems?checkout_order=RIE1");
    assert_eq!(body["metadata"]["out_trade_no"], "RIE1");
    assert!(body.get("customer").is_none());
    assert!(body.get("custom_price").is_none(), "dedicated product should not force custom_price");

    // Unsafe return_path falls back to /me/orders; metadata & valid customer_email are forwarded
    let mut sub_req = sample_req(Some("prod_pro_monthly"), 900);
    sub_req.return_path = "https://evil.example/phish".into();
    sub_req.customer_email = Some("buyer@example.com".into());
    sub_req.metadata.insert("user_id".into(), "42".into());
    sub_req.metadata.insert("plan_id".into(), "pro-monthly".into());
    let OrderCall::Http(sub_pr) = p.build_order(&sub_req).unwrap() else {
      panic!("Creem checkout requires HTTP");
    };
    let sub_body: serde_json::Value = serde_json::from_str(&sub_pr.body).unwrap();
    assert_eq!(sub_body["success_url"], "https://example.com/me/orders?checkout_order=RIE1");
    assert_eq!(sub_body["customer"]["email"], "buyer@example.com");
    assert_eq!(sub_body["metadata"]["user_id"], "42");
    assert_eq!(sub_body["metadata"]["plan_id"], "pro-monthly");
    assert_eq!(sub_body["metadata"]["out_trade_no"], "RIE1");
    assert!(sub_body.get("custom_price").is_none());
  }

  #[test]
  fn build_order_falls_back_to_default_product_with_custom_price_and_live_api() {
    let p = provider(Some("prod_default"), "creem_live_xyz");
    let OrderCall::Http(pr) = p.build_order(&sample_req(None, 2900)).unwrap() else {
      panic!("Creem checkout requires HTTP");
    };
    assert_eq!(pr.url, "https://api.creem.io/v1/checkouts");
    let body: serde_json::Value = serde_json::from_str(&pr.body).unwrap();
    assert_eq!(body["product_id"], "prod_default");
    assert_eq!(body["custom_price"], 2900);

    // Below minimum custom_price ($1.00) must fail fast
    let err = p.build_order(&sample_req(None, 50));
    assert!(matches!(err, Err(PayError::Gateway(_))));

    // Missing both dedicated and default product_id must fail fast
    let no_prod = provider(None, "creem_live_xyz");
    assert!(matches!(no_prod.build_order(&sample_req(None, 1900)), Err(PayError::Gateway(_))));
  }

  #[test]
  fn parse_order_response_extracts_checkout_url_or_gateway_error() {
    let p = provider(Some("prod_default"), "creem_test_1");
    let req = sample_req(Some("prod_1"), 1900);
    assert_eq!(
      p.parse_order_response(
        &req,
        r#"{"id":"chk_1","status":"pending","checkout_url":"https://creem.io/checkout/prod_1/chk_1"}"#
      ),
      Ok(PayAction::PayUrl("https://creem.io/checkout/prod_1/chk_1".into()))
    );
    let arr_err =
      p.parse_order_response(&req, r#"{"statusCode":400,"message":["product_id must be valid"]}"#);
    assert!(matches!(arr_err, Err(PayError::Gateway(m)) if m.contains("product_id must be valid")));
    let str_err = p.parse_order_response(&req, r#"{"error":"Unauthorized"}"#);
    assert!(matches!(str_err, Err(PayError::Gateway(m)) if m.contains("Unauthorized")));
  }

  fn checkout_event(
    event_type: &str,
    order_status: &str,
    amount: i64,
    amount_paid: i64,
    currency: &str,
  ) -> NotifyPayload {
    NotifyPayload::Json(serde_json::json!({
      "id": "evt_1",
      "eventType": event_type,
      "created_at": 1735689600000i64,
      "object": {
        "id": "ch_1",
        "object": "checkout",
        "status": "completed",
        "request_id": "RIE1",
        "product": "prod_1",
        "units": 1,
        "order": {
          "id": "ord_1",
          "status": order_status,
          "amount": amount,
          "sub_total": amount,
          "tax_amount": amount_paid - amount,
          "amount_paid": amount_paid,
          "currency": currency,
        },
        "metadata": { "out_trade_no": "RIE1" }
      }
    }))
  }

  #[test]
  fn parse_notify_handles_vat_exclusive_amount_currency_and_rejects_unpaid() {
    let p = provider(Some("prod_1"), "creem_test_1");
    // EU VAT-exclusive purchase: product price $19.00 (1900), customer paid $22.99 (2299) with 21% VAT.
    let ev =
      p.parse_notify(&checkout_event("checkout.completed", "paid", 1900, 2299, "usd")).unwrap();
    assert!(ev.is_success());
    assert_eq!(ev.provider, "creem");
    assert_eq!(ev.out_trade_no, "RIE1");
    assert_eq!(ev.amount_cents, 1900);
    assert_eq!(ev.currency.as_deref(), Some("USD"));
    assert_eq!(ev.txn_id.as_deref(), Some("ord_1"));

    // Unpaid / non-completed event must not mark success
    assert!(!p
      .parse_notify(&checkout_event("checkout.completed", "pending", 1900, 1900, "USD"))
      .unwrap()
      .is_success());
    assert!(!p
      .parse_notify(&checkout_event("subscription.active", "paid", 1900, 1900, "USD"))
      .unwrap()
      .is_success());

    // Missing currency on paid checkout must fail parse
    let missing_cur = checkout_event("checkout.completed", "paid", 1900, 1900, "");
    assert!(matches!(p.parse_notify(&missing_cur), Err(PayError::Parse(_))));
  }

  #[test]
  fn reversal_events_extract_order_id_for_full_refund_and_dispute_only() {
    let full_refund = serde_json::json!({
      "id": "evt_ref_1",
      "eventType": "refund.created",
      "object": {
        "id": "ref_1",
        "status": "succeeded",
        "refund_amount": 2299,
        "refund_currency": "USD",
        "transaction": { "id": "tran_1", "amount_paid": 2299, "order": "ord_1" },
        "order": { "id": "ord_1", "status": "refunded", "amount_paid": 2299 }
      }
    });
    assert_eq!(reversed_order_id(&full_refund).as_deref(), Some("ord_1"));

    // Partial refund must NOT revoke entitlement
    let partial_refund = serde_json::json!({
      "id": "evt_ref_2",
      "eventType": "refund.created",
      "object": {
        "id": "ref_2",
        "status": "succeeded",
        "refund_amount": 500,
        "refund_currency": "USD",
        "transaction": { "id": "tran_1", "amount_paid": 2299, "order": "ord_1" },
        "order": { "id": "ord_1", "status": "paid", "amount_paid": 2299 }
      }
    });
    assert_eq!(reversed_order_id(&partial_refund), None);

    let dispute = serde_json::json!({
      "id": "evt_disp_1",
      "eventType": "dispute.created",
      "object": {
        "id": "disp_1",
        "amount": 1900,
        "currency": "USD",
        "transaction": { "id": "tran_1", "order": "ord_2" },
        "order": { "id": "ord_2", "status": "paid" }
      }
    });
    assert_eq!(reversed_order_id(&dispute).as_deref(), Some("ord_2"));

    // Checkout event is not a reversal
    let NotifyPayload::Json(chk) = checkout_event("checkout.completed", "paid", 1900, 1900, "USD")
    else {
      unreachable!("checkout_event returns Json");
    };
    assert_eq!(reversed_order_id(&chk), None);
  }

  #[test]
  fn checkout_out_trade_no_handles_request_id_fallbacks_and_static_links() {
    let from_top = serde_json::json!({
      "eventType": "checkout.completed",
      "object": { "request_id": "RIE_TOP", "order": { "request_id": "RIE_ORD" } }
    });
    assert_eq!(checkout_out_trade_no(&from_top).as_deref(), Some("RIE_TOP"));

    let from_order = serde_json::json!({
      "eventType": "checkout.completed",
      "object": { "order": { "request_id": "RIE_ORD" } }
    });
    assert_eq!(checkout_out_trade_no(&from_order).as_deref(), Some("RIE_ORD"));

    let from_meta = serde_json::json!({
      "eventType": "checkout.completed",
      "object": { "metadata": { "out_trade_no": "RIE_META" } }
    });
    assert_eq!(checkout_out_trade_no(&from_meta).as_deref(), Some("RIE_META"));

    // Static Payment Link checkout carries neither request_id nor metadata.out_trade_no
    let static_link = serde_json::json!({
      "eventType": "checkout.completed",
      "object": {
        "id": "ch_static_1",
        "status": "completed",
        "request_id": "   ",
        "order": { "id": "ord_static_1", "status": "paid", "amount": 2900, "currency": "USD" },
        "metadata": {}
      }
    });
    assert_eq!(checkout_out_trade_no(&static_link), None);
  }

  #[test]
  fn checkout_context_handles_string_and_object_shapes() {
    // Official Creem checkout.completed recurring payload: customer is object, subscription.customer is string
    let recurring = serde_json::json!({
      "eventType": "checkout.completed",
      "object": {
        "id": "ch_rec_1",
        "order": { "id": "ord_rec_1", "type": "recurring", "customer": "cust_1", "product": "prod_1" },
        "product": { "id": "prod_1", "billing_type": "recurring" },
        "customer": { "id": "cust_1", "email": "a@example.com" },
        "subscription": {
          "id": "sub_1",
          "product": "prod_1",
          "customer": "cust_1",
          "status": "active",
          "current_period_start_date": "2027-01-02T00:00:00.000Z",
          "current_period_end_date": "2027-02-02T00:00:00.000Z"
        }
      }
    });
    let ctx = checkout_context(&recurring);
    assert!(ctx.is_recurring);
    assert_eq!(ctx.customer_id.as_deref(), Some("cust_1"));
    assert_eq!(ctx.subscription_id.as_deref(), Some("sub_1"));
    assert_eq!(ctx.subscription_status.as_deref(), Some("active"));
    assert_eq!(ctx.product_id.as_deref(), Some("prod_1"));
    assert_eq!(
      ctx.current_period_end.map(|t| t.to_rfc3339()),
      Some("2027-02-02T00:00:00+00:00".to_string())
    );

    // One-time checkout with string product & customer IDs
    let onetime = serde_json::json!({
      "eventType": "checkout.completed",
      "object": {
        "id": "ch_one_1",
        "order": { "id": "ord_one_1", "type": "onetime", "customer": "cust_2" },
        "product": "prod_pass_1"
      }
    });
    let ctx_one = checkout_context(&onetime);
    assert!(!ctx_one.is_recurring);
    assert_eq!(ctx_one.customer_id.as_deref(), Some("cust_2"));
    assert_eq!(ctx_one.subscription_id, None);
    assert_eq!(ctx_one.product_id.as_deref(), Some("prod_pass_1"));
  }

  #[test]
  fn parse_subscription_event_covers_all_lifecycle_events_and_dual_shapes() {
    // Official subscription.paid with nested customer/product objects and last_transaction
    let paid = serde_json::json!({
      "id": "evt_paid_1",
      "eventType": "subscription.paid",
      "object": {
        "id": "sub_1",
        "product": { "id": "prod_monthly" },
        "customer": { "id": "cust_1", "email": "u@example.com" },
        "status": "active",
        "current_period_start_date": "2027-01-02T00:00:00.000Z",
        "current_period_end_date": "2027-02-02T00:00:00.000Z",
        "last_transaction": {
          "id": "tran_1",
          "order": "ord_1",
          "amount": 900,
          "amount_paid": 1089,
          "currency": "usd",
          "status": "paid",
          "customer": null
        },
        "metadata": {
          "user_id": "42",
          "out_trade_no": "RIE42",
          "plan_id": "pro-monthly"
        }
      }
    });
    let ev = parse_subscription_event(&paid).unwrap().unwrap();
    assert_eq!(ev.kind, CreemSubscriptionEventKind::Paid);
    assert_eq!(ev.subscription_id, "sub_1");
    assert_eq!(ev.customer_id.as_deref(), Some("cust_1"));
    assert_eq!(ev.product_id.as_deref(), Some("prod_monthly"));
    assert_eq!(ev.status, "active");
    assert_eq!(ev.metadata_user_id, Some(42));
    assert_eq!(ev.metadata_out_trade_no.as_deref(), Some("RIE42"));
    assert_eq!(ev.metadata_plan_id.as_deref(), Some("pro-monthly"));
    let tx = ev.last_transaction.unwrap();
    assert_eq!(tx.id, "tran_1");
    assert_eq!(tx.order_id.as_deref(), Some("ord_1"));
    assert_eq!(tx.amount_cents, 900);
    assert_eq!(tx.currency, "USD");
    assert_eq!(tx.status, "paid");

    // Official Creem quirk: subscription.expired can still report object.status = "active"
    let expired = serde_json::json!({
      "eventType": "subscription.expired",
      "object": {
        "id": "sub_1",
        "product": "prod_monthly",
        "customer": "cust_1",
        "status": "active",
        "current_period_end_date": "2027-02-02T00:00:00.000Z"
      }
    });
    let ev_exp = parse_subscription_event(&expired).unwrap().unwrap();
    assert_eq!(ev_exp.kind, CreemSubscriptionEventKind::Expired);
    assert_eq!(ev_exp.status, "expired");
    assert_eq!(ev_exp.customer_id.as_deref(), Some("cust_1"));
    assert_eq!(ev_exp.product_id.as_deref(), Some("prod_monthly"));

    // Non-subscription events return Ok(None)
    let credits =
      serde_json::json!({ "eventType": "credits.granted", "object": { "id": "cct_1" } });
    assert_eq!(parse_subscription_event(&credits).unwrap(), None);

    // Red control: known subscription.* missing object.id must fail closed
    let broken = serde_json::json!({ "eventType": "subscription.canceled", "object": {} });
    assert!(matches!(parse_subscription_event(&broken), Err(PayError::Parse(_))));
  }

  #[test]
  fn portal_request_and_response_enforce_valid_customer_and_https_link() {
    let p = provider(None, "creem_test_portal");
    let pr = p.build_portal_request("cust_abc123").unwrap();
    assert_eq!(pr.url, "https://test-api.creem.io/v1/customers/billing");
    assert_eq!(pr.method, "POST");
    assert_eq!(header_get(&pr, "x-api-key"), Some("creem_test_portal"));
    let body: serde_json::Value = serde_json::from_str(&pr.body).unwrap();
    assert_eq!(body["customer_id"], "cust_abc123");

    // Red controls for customer_id
    assert!(matches!(p.build_portal_request(""), Err(PayError::Gateway(_))));
    assert!(matches!(p.build_portal_request("cust bad"), Err(PayError::Gateway(_))));

    // Green portal link response
    let link = p
      .parse_portal_response(
        r#"{"customer_portal_link":"https://creem.io/my-orders/login/tok123"}"#,
      )
      .unwrap();
    assert_eq!(link, "https://creem.io/my-orders/login/tok123");

    // Red controls: non-https / javascript / gateway error
    assert!(matches!(
      p.parse_portal_response(r#"{"customer_portal_link":"http://creem.io/my-orders/login/tok"}"#),
      Err(PayError::Parse(_))
    ));
    assert!(matches!(
      p.parse_portal_response(r#"{"customer_portal_link":"javascript:alert(1)"}"#),
      Err(PayError::Parse(_))
    ));
    assert!(matches!(
      p.parse_portal_response(r#"{"statusCode":404,"message":"Customer not found"}"#),
      Err(PayError::Gateway(m)) if m.contains("Customer not found")
    ));
  }
}
