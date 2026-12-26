//! 도메인 타입. 모든 필드와 직렬화 키는 snake_case (rename 금지).
//! 금액은 Decimal, 시각은 DateTime<Utc>.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_camel_case_types)]
pub enum Broker {
    kis,
    toss,
    kakaopay,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrokerAccount {
    pub broker: Broker,
    pub account_ref: String,
    pub account_mask: String,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceSnapshot {
    pub account_ref: String,
    pub taken_at: DateTime<Utc>,
    pub total_value: Decimal,
    pub cash: Decimal,
    pub currency: String,
    pub fx_rate: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Holding {
    pub symbol: String,
    pub quantity: Decimal,
    pub avg_price: Option<Decimal>,
    pub market_price: Option<Decimal>,
    pub currency: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_camel_case_types)]
pub enum TransactionKind {
    buy,
    sell,
    dividend,
    interest,
    deposit,
    withdraw,
    fx,
    fee,
    tax,
    external_flow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub external_id: Option<String>,
    pub kind: TransactionKind,
    pub symbol: Option<String>,
    pub quantity: Option<Decimal>,
    pub price: Option<Decimal>,
    pub amount: Decimal,
    pub currency: String,
    pub fee: Decimal,
    pub tax: Decimal,
    pub executed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_camel_case_types)]
pub enum Side {
    buy,
    sell,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderRequest {
    pub idempotency_key: Uuid,
    pub account_ref: String,
    pub side: Side,
    pub symbol: String,
    pub quantity: Decimal,
    pub limit_price: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderAck {
    pub broker_order_id: String,
    pub submitted_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_camel_case_types)]
pub enum OrderStatus {
    submitted,
    filled,
    partial,
    cancelled,
    rejected,
    held,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_camel_case_types)]
pub enum Regime {
    calm,
    warn,
    crisis,
}

/// 국면 판정: theta 임계 + 히스테리시스.
/// 위기 진입은 빠르게, 복귀는 느리게 (비대칭).
pub fn classify_regime(theta: Decimal, previous: Regime) -> Regime {
    let warn_enter = Decimal::new(8, 1); // 0.8
    let crisis_enter = Decimal::new(16, 1); // 1.6
    let warn_exit = Decimal::new(5, 1); // 0.5
    let crisis_exit = Decimal::new(12, 1); // 1.2
    match previous {
        Regime::calm => {
            if theta >= crisis_enter {
                Regime::crisis
            } else if theta >= warn_enter {
                Regime::warn
            } else {
                Regime::calm
            }
        }
        Regime::warn => {
            if theta >= crisis_enter {
                Regime::crisis
            } else if theta < warn_exit {
                Regime::calm
            } else {
                Regime::warn
            }
        }
        Regime::crisis => {
            if theta < warn_exit {
                Regime::calm
            } else if theta < crisis_exit {
                Regime::warn
            } else {
                Regime::crisis
            }
        }
    }
}

/// 승인 시점 가격 괴리 검사: 1% 초과면 보류.
pub fn price_gap_held(proposed_price: Decimal, current_price: Decimal) -> bool {
    if proposed_price.is_zero() {
        return true;
    }
    let gap = (current_price - proposed_price).abs() / proposed_price;
    gap > Decimal::new(1, 2) // 0.01
}
