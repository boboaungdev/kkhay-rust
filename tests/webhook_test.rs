use hmac::{Hmac, Mac};
use sha2::Sha256;

use kkhay::{
    parse_webhook_event, verify_webhook_signature, Invoice, InvoiceStatus, KkhayClient,
    KkhayError, ListInvoicesQuery, EVENT_PAYMENT_PAID,
};

type HmacSha256 = Hmac<Sha256>;

#[test]
fn test_webhook_verification() {
    let secret = "whsec_test_secret_123";
    let payload = br#"{"event":"payment.paid","invoice_id":"inv_123","gateway_id":"gw_456","order_id":"ORD-1"}"#;

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(payload);
    let valid_sig = hex::encode(mac.finalize().into_bytes());

    assert!(verify_webhook_signature(payload, &valid_sig, secret));
    assert!(verify_webhook_signature(
        payload,
        &format!("  {}  \n", valid_sig),
        secret
    ));
    assert!(verify_webhook_signature(
        payload,
        &valid_sig.to_uppercase(),
        secret
    ));
    assert!(!verify_webhook_signature(
        br#"{"tampered":true}"#,
        &valid_sig,
        secret
    ));
    assert!(!verify_webhook_signature(payload, &valid_sig, "wrong_secret"));
    assert!(!verify_webhook_signature(payload, "", secret));
    assert!(!verify_webhook_signature(payload, "   ", secret));
    assert!(!verify_webhook_signature(payload, &valid_sig, ""));
    assert!(!verify_webhook_signature(payload, &valid_sig, "   "));
}

#[test]
fn test_parse_webhook() {
    let secret = "whsec_test_secret";
    let payload = br#"{
        "event": "payment.paid",
        "invoice_id": "inv_abc",
        "gateway_id": "gw_123",
        "order_id": "ORD-55",
        "price_amount": 50.0,
        "price_currency": "USD",
        "pay_amount": "50.00",
        "pay_token": "USDC",
        "pay_network": "base",
        "deposit_address": "0x123",
        "tx_hash": "0xabc",
        "status": "PAID",
        "timestamp": "2026-10-26T00:00:00Z"
    }"#;

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(payload);
    let valid_sig = hex::encode(mac.finalize().into_bytes());

    let event = parse_webhook_event(payload, &valid_sig, secret).unwrap();
    assert_eq!(event.event, EVENT_PAYMENT_PAID);
    assert_eq!(event.invoice_id, "inv_abc");
    assert_eq!(event.gateway_id.as_deref(), Some("gw_123"));
    assert_eq!(event.order_id.as_deref(), Some("ORD-55"));
    assert_eq!(event.price_amount, Some(50.0));
    assert_eq!(event.price_currency.as_deref(), Some("USD"));
    assert_eq!(event.pay_amount.as_deref(), Some("50.00"));
    assert_eq!(event.pay_token.as_deref(), Some("USDC"));
    assert_eq!(event.pay_network.as_deref(), Some("base"));
    assert_eq!(event.deposit_address.as_deref(), Some("0x123"));
    assert_eq!(event.tx_hash.as_deref(), Some("0xabc"));
    assert_eq!(event.status, "PAID");
}

#[test]
fn test_parse_webhook_camel_case() {
    let secret = "whsec_test_secret";
    let payload = br#"{
        "event": "payment.paid",
        "invoiceId": "inv_xyz",
        "gatewayId": "gw_789",
        "orderId": "ORD-99",
        "priceAmount": 100.0,
        "priceCurrency": "USD",
        "payAmount": "100.00",
        "payToken": "USDC",
        "payNetwork": "base",
        "depositAddress": "0x742d35Cc6634C0532925a3b844Bc454e4438f44e",
        "txHash": "0xtx_hash_456",
        "status": "PAID"
    }"#;

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(payload);
    let valid_sig = hex::encode(mac.finalize().into_bytes());

    let event = parse_webhook_event(payload, &valid_sig, secret).unwrap();
    assert_eq!(event.event, EVENT_PAYMENT_PAID);
    assert_eq!(event.invoice_id, "inv_xyz");
    assert_eq!(event.gateway_id.as_deref(), Some("gw_789"));
    assert_eq!(event.order_id.as_deref(), Some("ORD-99"));
    assert_eq!(event.price_amount, Some(100.0));
    assert_eq!(event.price_currency.as_deref(), Some("USD"));
    assert_eq!(event.pay_amount.as_deref(), Some("100.00"));
    assert_eq!(event.pay_token.as_deref(), Some("USDC"));
    assert_eq!(event.pay_network.as_deref(), Some("base"));
    assert_eq!(
        event.deposit_address.as_deref(),
        Some("0x742d35Cc6634C0532925a3b844Bc454e4438f44e")
    );
    assert_eq!(event.tx_hash.as_deref(), Some("0xtx_hash_456"));
    assert_eq!(event.status, "PAID");
}

#[test]
fn test_invoice_status_serialization() {
    assert_eq!(
        serde_json::to_string(&InvoiceStatus::Waiting).unwrap(),
        "\"WAITING\""
    );
    assert_eq!(
        serde_json::to_string(&InvoiceStatus::Paid).unwrap(),
        "\"PAID\""
    );
    assert_eq!(
        serde_json::to_string(&InvoiceStatus::Expired).unwrap(),
        "\"EXPIRED\""
    );
    assert_eq!(
        serde_json::to_string(&InvoiceStatus::Canceled).unwrap(),
        "\"CANCELED\""
    );

    let parsed: InvoiceStatus = serde_json::from_str("\"WAITING\"").unwrap();
    assert_eq!(parsed, InvoiceStatus::Waiting);

    let parsed_unknown: InvoiceStatus = serde_json::from_str("\"SOMETHING_ELSE\"").unwrap();
    assert_eq!(parsed_unknown, InvoiceStatus::Unknown);
}

#[test]
fn test_invoice_deserialization_gateway_id_alias() {
    let json_data = r#"{
        "id": "inv_999",
        "gatewayId": "gw_456",
        "priceAmount": 25.5,
        "priceCurrency": "USD",
        "status": "WAITING",
        "hostedUrl": "https://kkhay.com/gateway/invoice/inv_999",
        "createdAt": "2026-10-26T00:00:00Z"
    }"#;

    let inv: Invoice = serde_json::from_str(json_data).unwrap();
    assert_eq!(inv.id, "inv_999");
    assert_eq!(inv.gateway_id.as_deref(), Some("gw_456"));
    assert_eq!(inv.price_amount, 25.5);
    assert_eq!(inv.price_currency, "USD");
    assert_eq!(inv.status, "WAITING");
    assert_eq!(inv.hosted_url, "https://kkhay.com/gateway/invoice/inv_999");
}

#[test]
fn test_client_url_resolution() {
    assert_eq!(KkhayClient::VERSION, "1.0.5");

    let client = KkhayClient::new("test_pk_key").unwrap();
    assert_eq!(client.base_url(), "https://api.kkhay.com");
    assert_eq!(
        client.get_url("/v1/gateway/invoices"),
        "https://api.kkhay.com/v1/gateway/invoices"
    );
    assert_eq!(
        client.get_url("/health"),
        "https://api.kkhay.com/health"
    );

    let custom_client = KkhayClient::with_options(
        "test_pk_key",
        "https://custom-host.com/api/",
        std::time::Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(
        custom_client.get_url("/v1/gateway/invoices"),
        "https://custom-host.com/api/v1/gateway/invoices"
    );
}

#[test]
fn test_list_query_and_api_error_retry_after() {
    let query = ListInvoicesQuery::default();
    assert!(query.page.is_none());
    assert!(query.invoice_type.is_none());
    assert!(query.search.is_none());

    let err = KkhayError::Api {
        status: 429,
        message: "Rate limited".to_string(),
        code: Some("RATE_LIMITED".to_string()),
        retry_after: Some(60),
    };
    match err {
        KkhayError::Api {
            status,
            retry_after,
            ..
        } => {
            assert_eq!(status, 429);
            assert_eq!(retry_after, Some(60));
        }
        _ => panic!("expected KkhayError::Api"),
    }
}
