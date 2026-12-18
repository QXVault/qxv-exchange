//! QXV Exchange (CEX) — centralised exchange for fiat pairs, KYC, custody, deposits, withdrawals, orders.
//!
//! Stage 0: axum HTTP service with in-memory store + validation + tests.
//! Stage 2: PostgreSQL, Sumsub KYC, MoonPay/Transak fiat, matching engine, on-chain custody via SDK.

use axum::{
    extract::{Path, State},
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sha3::{Digest, Sha3_256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Shared application state.
#[derive(Clone, Default)]
pub struct AppState {
    pub inner: Arc<Mutex<ExchangeState>>,
}

#[derive(Default)]
pub struct ExchangeState {
    pub users: HashMap<String, User>,
    pub balances: HashMap<String, HashMap<String, u128>>, // user -> asset -> amount
    pub orders: HashMap<String, Order>,
    pub next_order_id: u64,
}

#[derive(Clone, Serialize)]
pub struct User {
    pub email: String,
    pub kyc_status: String, // "none" | "pending" | "approved" | "rejected"
}

#[derive(Clone, Serialize)]
pub struct Order {
    pub id: String,
    pub user: String,
    pub pair: String,
    pub side: String,   // "buy" | "sell"
    pub price: String,  // decimal string
    pub amount: String, // decimal string
    pub status: String, // "open" | "filled" | "cancelled"
}

const ASSETS: [&str; 6] = ["QXV", "wQXV", "QC20", "BTC", "ETH", "USDT"];
const PAIRS: [&str; 7] = [
    "QXV/USD", "QXV/EUR", "QXV/RUB", "QXV/KZT", "QXV/AED", "QXV/BTC", "QXV/ETH",
];

/// Build the Axum router.
pub fn app() -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/users/register", post(register))
        .route("/users/kyc", post(start_kyc))
        .route("/balances/{user}", get(get_balances))
        .route("/deposits", post(post_deposit))
        .route("/withdrawals", post(post_withdrawal))
        .route("/orders", post(post_order))
        .route("/orderbook/{*pair}", get(get_orderbook))
        .route("/orders/{id}", delete(delete_order))
        .with_state(AppState::default())
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

// ---------- Users ----------

#[derive(Deserialize)]
struct RegisterRequest {
    email: String,
    password_hash: String,
}

#[derive(Serialize)]
struct RegisterResponse {
    status: &'static str,
    user: Option<String>,
    reason: Option<String>,
}

async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> Json<RegisterResponse> {
    // Validate email
    if !req.email.contains('@') || req.email.len() < 5 {
        return Json(RegisterResponse {
            status: "rejected",
            user: None,
            reason: Some("invalid_email".to_string()),
        });
    }
    // Validate password_hash (must be non-empty hex >= 32 chars)
    let hex_part = req
        .password_hash
        .strip_prefix("0x")
        .unwrap_or(&req.password_hash);
    if hex_part.len() < 32 || !hex_part.chars().all(|c| c.is_ascii_hexdigit()) {
        return Json(RegisterResponse {
            status: "rejected",
            user: None,
            reason: Some("invalid_password_hash".to_string()),
        });
    }

    let mut st = state.inner.lock().unwrap();
    if st.users.contains_key(&req.email) {
        return Json(RegisterResponse {
            status: "duplicate",
            user: Some(req.email),
            reason: Some("already_registered".to_string()),
        });
    }
    st.users.insert(
        req.email.clone(),
        User {
            email: req.email.clone(),
            kyc_status: "none".to_string(),
        },
    );
    Json(RegisterResponse {
        status: "ok",
        user: Some(req.email),
        reason: None,
    })
}

#[derive(Deserialize)]
struct KycRequest {
    email: String,
}

#[derive(Serialize)]
struct KycResponse {
    status: &'static str,
    kyc_status: Option<String>,
    reason: Option<String>,
}

async fn start_kyc(
    State(state): State<AppState>,
    Json(req): Json<KycRequest>,
) -> Json<KycResponse> {
    let mut st = state.inner.lock().unwrap();
    let user = match st.users.get_mut(&req.email) {
        Some(u) => u,
        None => {
            return Json(KycResponse {
                status: "not_found",
                kyc_status: None,
                reason: Some("user_not_found".to_string()),
            });
        }
    };
    // Stage 0: set to "pending". Stage 2: call Sumsub/Onfido.
    user.kyc_status = "pending".to_string();
    Json(KycResponse {
        status: "ok",
        kyc_status: Some(user.kyc_status.clone()),
        reason: None,
    })
}

// ---------- Balances ----------

#[derive(Serialize)]
struct BalancesResponse {
    status: &'static str,
    user: String,
    balances: HashMap<String, String>,
}

async fn get_balances(
    State(state): State<AppState>,
    Path(user): Path<String>,
) -> Json<BalancesResponse> {
    let st = state.inner.lock().unwrap();
    let mut out: HashMap<String, String> = HashMap::new();
    if let Some(assets) = st.balances.get(&user) {
        for (asset, amount) in assets {
            out.insert(asset.clone(), amount.to_string());
        }
    }
    Json(BalancesResponse {
        status: "ok",
        user,
        balances: out,
    })
}

// ---------- Deposits / withdrawals ----------

#[derive(Deserialize)]
struct DepositRequest {
    email: String,
    asset: String,
    amount: String,
    provider: String,
}

#[derive(Serialize)]
struct DepositResponse {
    status: &'static str,
    tx_id: Option<String>,
    reason: Option<String>,
}

async fn post_deposit(
    State(state): State<AppState>,
    Json(req): Json<DepositRequest>,
) -> Json<DepositResponse> {
    if !ASSETS.contains(&req.asset.as_str()) {
        return Json(DepositResponse {
            status: "rejected",
            tx_id: None,
            reason: Some("unsupported_asset".to_string()),
        });
    }
    let amount_ok = req.amount.parse::<u128>().is_ok_and(|v| v > 0);
    if !amount_ok {
        return Json(DepositResponse {
            status: "rejected",
            tx_id: None,
            reason: Some("invalid_amount".to_string()),
        });
    }
    if req.provider.is_empty() {
        return Json(DepositResponse {
            status: "rejected",
            tx_id: None,
            reason: Some("missing_provider".to_string()),
        });
    }

    let mut st = state.inner.lock().unwrap();
    if !st.users.contains_key(&req.email) {
        return Json(DepositResponse {
            status: "rejected",
            tx_id: None,
            reason: Some("user_not_found".to_string()),
        });
    }
    let amount: u128 = req.amount.parse().unwrap();
    let entry = st.balances.entry(req.email.clone()).or_default();
    let cur = entry.entry(req.asset.clone()).or_insert(0);
    *cur = cur.saturating_add(amount);

    let tx_id = sha3_256_hex(&format!(
        "deposit:{}:{}:{}:{}",
        req.email, req.asset, req.amount, req.provider
    ));
    Json(DepositResponse {
        status: "pending",
        tx_id: Some(tx_id),
        reason: None,
    })
}

#[derive(Deserialize)]
struct WithdrawalRequest {
    email: String,
    asset: String,
    amount: String,
    destination_type: String,
    destination_token: String,
}

#[derive(Serialize)]
struct WithdrawalResponse {
    status: &'static str,
    request_id: Option<String>,
    reason: Option<String>,
}

async fn post_withdrawal(
    State(state): State<AppState>,
    Json(req): Json<WithdrawalRequest>,
) -> Json<WithdrawalResponse> {
    if !ASSETS.contains(&req.asset.as_str()) {
        return Json(WithdrawalResponse {
            status: "rejected",
            request_id: None,
            reason: Some("unsupported_asset".to_string()),
        });
    }
    let amount_ok = req.amount.parse::<u128>().is_ok_and(|v| v > 0);
    if !amount_ok {
        return Json(WithdrawalResponse {
            status: "rejected",
            request_id: None,
            reason: Some("invalid_amount".to_string()),
        });
    }
    if req.destination_type != "card" && req.destination_type != "bank_account" {
        return Json(WithdrawalResponse {
            status: "rejected",
            request_id: None,
            reason: Some("invalid_destination_type".to_string()),
        });
    }
    if req.destination_token.is_empty() {
        return Json(WithdrawalResponse {
            status: "rejected",
            request_id: None,
            reason: Some("missing_destination_token".to_string()),
        });
    }

    let mut st = state.inner.lock().unwrap();
    let amount: u128 = req.amount.parse().unwrap();
    let entry = st.balances.entry(req.email.clone()).or_default();
    let cur = entry.entry(req.asset.clone()).or_insert(0);
    if *cur < amount {
        return Json(WithdrawalResponse {
            status: "rejected",
            request_id: None,
            reason: Some("insufficient_balance".to_string()),
        });
    }
    *cur -= amount;

    let request_id = sha3_256_hex(&format!(
        "withdrawal:{}:{}:{}:{}",
        req.email, req.asset, req.amount, req.destination_token
    ));
    Json(WithdrawalResponse {
        status: "pending",
        request_id: Some(request_id),
        reason: None,
    })
}

// ---------- Orders ----------

#[derive(Deserialize)]
struct OrderRequest {
    email: String,
    pair: String,
    side: String,
    price: String,
    amount: String,
}

#[derive(Serialize)]
struct OrderResponse {
    status: &'static str,
    order_id: Option<String>,
    reason: Option<String>,
}

async fn post_order(
    State(state): State<AppState>,
    Json(req): Json<OrderRequest>,
) -> Json<OrderResponse> {
    if !PAIRS.contains(&req.pair.as_str()) {
        return Json(OrderResponse {
            status: "rejected",
            order_id: None,
            reason: Some("unsupported_pair".to_string()),
        });
    }
    if req.side != "buy" && req.side != "sell" {
        return Json(OrderResponse {
            status: "rejected",
            order_id: None,
            reason: Some("invalid_side".to_string()),
        });
    }
    if req.price.parse::<f64>().map(|v| v <= 0.0).unwrap_or(true) {
        return Json(OrderResponse {
            status: "rejected",
            order_id: None,
            reason: Some("invalid_price".to_string()),
        });
    }
    if req.amount.parse::<f64>().map(|v| v <= 0.0).unwrap_or(true) {
        return Json(OrderResponse {
            status: "rejected",
            order_id: None,
            reason: Some("invalid_amount".to_string()),
        });
    }

    let mut st = state.inner.lock().unwrap();
    if !st.users.contains_key(&req.email) {
        return Json(OrderResponse {
            status: "rejected",
            order_id: None,
            reason: Some("user_not_found".to_string()),
        });
    }
    st.next_order_id += 1;
    let id = format!("ord-{}", st.next_order_id);
    st.orders.insert(
        id.clone(),
        Order {
            id: id.clone(),
            user: req.email,
            pair: req.pair,
            side: req.side,
            price: req.price,
            amount: req.amount,
            status: "open".to_string(),
        },
    );
    Json(OrderResponse {
        status: "ok",
        order_id: Some(id),
        reason: None,
    })
}

#[derive(Serialize)]
struct OrderbookResponse {
    status: &'static str,
    pair: String,
    orders: Vec<Order>,
}

async fn get_orderbook(
    State(state): State<AppState>,
    Path(pair): Path<String>,
) -> Json<OrderbookResponse> {
    if !PAIRS.contains(&pair.as_str()) {
        return Json(OrderbookResponse {
            status: "unsupported_pair",
            pair,
            orders: vec![],
        });
    }
    let st = state.inner.lock().unwrap();
    let orders: Vec<Order> = st
        .orders
        .values()
        .filter(|o| o.pair == pair && o.status == "open")
        .cloned()
        .collect();
    Json(OrderbookResponse {
        status: "ok",
        pair,
        orders,
    })
}

#[derive(Serialize)]
struct DeleteOrderResponse {
    status: &'static str,
    order_id: String,
    reason: Option<String>,
}

async fn delete_order(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<DeleteOrderResponse> {
    let mut st = state.inner.lock().unwrap();
    let order = match st.orders.get_mut(&id) {
        Some(o) => o,
        None => {
            return Json(DeleteOrderResponse {
                status: "not_found",
                order_id: id,
                reason: Some("order_not_found".to_string()),
            });
        }
    };
    if order.status != "open" {
        return Json(DeleteOrderResponse {
            status: "rejected",
            order_id: id,
            reason: Some("not_open".to_string()),
        });
    }
    order.status = "cancelled".to_string();
    Json(DeleteOrderResponse {
        status: "ok",
        order_id: id,
        reason: None,
    })
}

fn sha3_256_hex(input: &str) -> String {
    let mut hasher = Sha3_256::new();
    hasher.update(input.as_bytes());
    format!("0x{}", hex::encode(hasher.finalize()))
}
