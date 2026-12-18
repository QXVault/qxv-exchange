# qxv-exchange

Centralized exchange (CEX) for **QXV — Quantum X Vault**: fiat pairs, KYC, custody, deposits, withdrawals, orders.

> Stage 0: axum HTTP service with in-memory store + validation + tests. Stage 2: PostgreSQL, Sumsub KYC, MoonPay/Transak fiat, matching engine, on-chain custody via SDK.

## Status

🟡 **Stage 0 (Foundation).** Validated endpoints + in-memory store. PostgreSQL persistence, Sumsub KYC, MoonPay/Transak fiat, matching engine, on-chain custody — Stage 2+.

## Endpoints

| Method | Path | Purpose | Status |
|--------|------|---------|--------|
| GET | `/health` | Service health | ✅ |
| POST | `/users/register` | Register user (email + password_hash) | ✅ |
| POST | `/users/kyc` | Start KYC (stub, Sumsub in Stage 2) | ✅ |
| GET | `/balances/{user}` | Balances per asset | ✅ |
| POST | `/deposits` | Deposit (stub, MoonPay/Transak in Stage 2) | ✅ |
| POST | `/withdrawals` | Withdrawal (stub, escrow in Stage 2) | ✅ |
| POST | `/orders` | Create order (limit) | ✅ |
| GET | `/orderbook/{*pair}` | Orderbook by pair | ✅ |
| DELETE | `/orders/{id}` | Cancel order | ✅ |

## Assets & pairs

**Assets:** QXV, wQXV, QC20, BTC, ETH, USDT.

**Pairs:** QXV/USD, QXV/EUR, QXV/RUB, QXV/KZT, QXV/AED, QXV/BTC, QXV/ETH.

## Validation rules

- **register:** email contains `@` and length >= 5; password_hash is hex >= 32 chars (optional `0x` prefix).
- **deposit:** asset in ASSETS; amount positive u128; provider non-empty; user exists.
- **withdrawal:** asset in ASSETS; amount positive u128; destination_type is `card` or `bank_account`; destination_token non-empty; sufficient balance.
- **order:** pair in PAIRS; side is `buy` or `sell`; price positive f64; amount positive f64; user exists.

## Quick start

~~~bash
cargo build
BIND_ADDR=0.0.0.0:8084 cargo run
cargo test
~~~

## Tests

**18 tests passed:**

- `health_returns_ok`
- `register_valid`, `register_invalid_email`, `register_invalid_password_hash`
- `kyc_user_not_found`
- `balances_empty_for_unknown_user`
- `deposit_unsupported_asset`, `deposit_invalid_amount`, `deposit_user_not_found`
- `withdrawal_insufficient_balance`, `withdrawal_invalid_destination_type`
- `order_unsupported_pair`, `order_invalid_side`, `order_invalid_price`, `order_user_not_found`
- `orderbook_unsupported_pair`
- `delete_order_not_found`
- `full_lifecycle_register_kyc_deposit_order` — register -> KYC -> deposit -> balance -> order -> orderbook -> cancel -> orderbook empty

## Architecture

See [qxv-docs/docs/23-cex.md](https://github.com/QXVault/qxv-docs/blob/main/docs/23-cex.md).

**Stage 2+ roadmap:**

- **PostgreSQL** — persistent store (`users`, `balances`, `orders`, `kyc_documents`, `deposits`, `withdrawals`)
- **KYC** — Sumsub / Onfido webhook integration
- **Fiat** — MoonPay / Transak on-ramp, escrow off-ramp
- **Matching engine** — order matching, trade execution, settlement
- **Custody** — on-chain custody via `qxv-sdk`, multisig
- **Jurisdictions** — UAE, Switzerland, Kazakhstan (RU — separate track, ФЗ-282)

## Related

- [`qxv-docs/docs/23-cex.md`](https://github.com/QXVault/qxv-docs/blob/main/docs/23-cex.md) — full CEX spec
- [`qxv-fiat-gateway`](https://github.com/QXVault/qxv-fiat-gateway) — fiat gateway (NFC, on/off-ramp)
- [`qxv-contracts`](https://github.com/QXVault/qxv-contracts) — QC20, QC721, escrows
- [`qxv-sdk`](https://github.com/QXVault/qxv-sdk) — client SDK

## License

MIT (to be added at testnet stage).
