//! API tests for QXV Exchange.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use qxv_exchange::app;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn get(path: &str) -> (StatusCode, Value) {
    let response = app()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, json)
}

async fn post_json(path: &str, payload: Value) -> (StatusCode, Value) {
    let response = app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
async fn health_returns_ok() {
    let (status, json) = get("/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], "0.1.0");
}

// ---------- Register ----------

#[tokio::test]
async fn register_valid() {
    let (status, json) = post_json(
        "/users/register",
        json!({
            "email": "alice@example.com",
            "password_hash": format!("0x{}", "aa".repeat(16))
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["user"], "alice@example.com");
    assert!(json["reason"].is_null());
}

#[tokio::test]
async fn register_invalid_email() {
    let (_, json) = post_json(
        "/users/register",
        json!({
            "email": "not-an-email",
            "password_hash": format!("0x{}", "aa".repeat(16))
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "invalid_email");
}

#[tokio::test]
async fn register_invalid_password_hash() {
    let (_, json) = post_json(
        "/users/register",
        json!({
            "email": "bob@example.com",
            "password_hash": "short"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "invalid_password_hash");
}

// ---------- KYC ----------

#[tokio::test]
async fn kyc_user_not_found() {
    let (_, json) = post_json("/users/kyc", json!({ "email": "ghost@example.com" })).await;
    assert_eq!(json["status"], "not_found");
    assert_eq!(json["reason"], "user_not_found");
}

// ---------- Balances / deposit / withdrawal ----------

#[tokio::test]
async fn balances_empty_for_unknown_user() {
    let (status, json) = get("/balances/unknown@example.com").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["balances"].as_object().unwrap().len(), 0);
}

#[tokio::test]
async fn deposit_unsupported_asset() {
    let (_, json) = post_json(
        "/deposits",
        json!({
            "email": "alice@example.com",
            "asset": "DOGE",
            "amount": "100",
            "provider": "moonpay"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "unsupported_asset");
}

#[tokio::test]
async fn deposit_invalid_amount() {
    let (_, json) = post_json(
        "/deposits",
        json!({
            "email": "alice@example.com",
            "asset": "QXV",
            "amount": "abc",
            "provider": "moonpay"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "invalid_amount");
}

#[tokio::test]
async fn deposit_user_not_found() {
    let (_, json) = post_json(
        "/deposits",
        json!({
            "email": "ghost@example.com",
            "asset": "QXV",
            "amount": "100",
            "provider": "moonpay"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "user_not_found");
}

#[tokio::test]
async fn withdrawal_insufficient_balance() {
    let (_, json) = post_json(
        "/withdrawals",
        json!({
            "email": "alice@example.com",
            "asset": "QXV",
            "amount": "100",
            "destination_type": "card",
            "destination_token": "tok-1"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "insufficient_balance");
}

#[tokio::test]
async fn withdrawal_invalid_destination_type() {
    let (_, json) = post_json(
        "/withdrawals",
        json!({
            "email": "alice@example.com",
            "asset": "QXV",
            "amount": "100",
            "destination_type": "crypto_wallet",
            "destination_token": "tok-1"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "invalid_destination_type");
}

// ---------- Orders ----------

#[tokio::test]
async fn order_unsupported_pair() {
    let (_, json) = post_json(
        "/orders",
        json!({
            "email": "alice@example.com",
            "pair": "DOGE/USD",
            "side": "buy",
            "price": "1.5",
            "amount": "100"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "unsupported_pair");
}

#[tokio::test]
async fn order_invalid_side() {
    let (_, json) = post_json(
        "/orders",
        json!({
            "email": "alice@example.com",
            "pair": "QXV/USD",
            "side": "hodl",
            "price": "1.5",
            "amount": "100"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "invalid_side");
}

#[tokio::test]
async fn order_invalid_price() {
    let (_, json) = post_json(
        "/orders",
        json!({
            "email": "alice@example.com",
            "pair": "QXV/USD",
            "side": "buy",
            "price": "-1",
            "amount": "100"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "invalid_price");
}

#[tokio::test]
async fn order_user_not_found() {
    let (_, json) = post_json(
        "/orders",
        json!({
            "email": "ghost@example.com",
            "pair": "QXV/USD",
            "side": "buy",
            "price": "1.5",
            "amount": "100"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "user_not_found");
}

#[tokio::test]
async fn orderbook_unsupported_pair() {
    let (_, json) = get("/orderbook/DOGE/USD").await;
    assert_eq!(json["status"], "unsupported_pair");
    assert_eq!(json["orders"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn delete_order_not_found() {
    let response = app()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/orders/ord-does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "not_found");
    assert_eq!(json["reason"], "order_not_found");
}

// ---------- Full lifecycle (in one shared state) ----------

#[tokio::test]
async fn full_lifecycle_register_kyc_deposit_order() {
    let router = app();

    // 1. Register
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/users/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "email": "lifecycle@example.com",
                        "password_hash": format!("0x{}", "ab".repeat(16))
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "ok");

    // 2. KYC
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/users/kyc")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "email": "lifecycle@example.com" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "ok");
    assert_eq!(j["kyc_status"], "pending");

    // 3. Deposit
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/deposits")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "email": "lifecycle@example.com",
                        "asset": "QXV",
                        "amount": "1000000",
                        "provider": "moonpay"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "pending");

    // 4. Balance now 1000000 QXV
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/balances/lifecycle@example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["balances"]["QXV"], "1000000");

    // 5. Create order
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/orders")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "email": "lifecycle@example.com",
                        "pair": "QXV/USD",
                        "side": "sell",
                        "price": "1.5",
                        "amount": "100"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "ok");
    let order_id = j["order_id"].as_str().unwrap().to_string();

    // 6. Orderbook shows it
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/orderbook/QXV/USD")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["orders"].as_array().unwrap().len(), 1);
    assert_eq!(j["orders"][0]["id"], order_id.as_str());
    assert_eq!(j["orders"][0]["side"], "sell");
    assert_eq!(j["orders"][0]["status"], "open");

    // 7. Cancel order
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(&format!("/orders/{}", order_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "ok");

    // 8. Orderbook now empty
    let r = router
        .oneshot(
            Request::builder()
                .uri("/orderbook/QXV/USD")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["orders"].as_array().unwrap().len(), 0);
}
