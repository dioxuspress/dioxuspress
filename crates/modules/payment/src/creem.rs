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

    let mut payload = serde_json::json!({
      "product_id": product_id,
      "request_id": req.out_trade_no,
      "units": 1,
      "success_url": format!("{}/me/orders", self.cfg.return_base),
      "metadata": {
        "out_trade_no": req.out_trade_no,
      },
    });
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
    assert_eq!(body["success_url"], "https://example.com/me/orders");
    assert_eq!(body["metadata"]["out_trade_no"], "RIE1");
    assert!(body.get("custom_price").is_none(), "dedicated product should not force custom_price");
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
}
