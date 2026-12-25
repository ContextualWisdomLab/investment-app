//! 제안 제약 검사. 모든 검사를 통과해야 승인 가능 (fail-closed).
//! 검사 결과 키는 snake_case.

use rust_decimal::Decimal;
use serde::Serialize;

use crate::domain::{price_gap_held, Regime};

#[derive(Debug, Clone, Serialize)]
pub struct CheckResult {
    pub check_name: String,
    pub passed: bool,
    pub limit_value: Decimal,
    pub actual_value: Decimal,
}

#[derive(Debug, Clone)]
pub struct ProposalContext {
    pub regime: Regime,
    pub is_buy: bool,
    pub is_etf: bool,
    pub proposed_weight_pct: Decimal,
    pub order_amount_krw: Decimal,
    pub daily_order_limit_krw: Decimal,
    pub proposed_price: Decimal,
    pub current_price: Decimal,
    pub sync_age_hours: Decimal,
    pub kill_switch_on: bool,
}

pub fn run_checks(ctx: &ProposalContext) -> Vec<CheckResult> {
    let weight_cap = if ctx.is_etf {
        Decimal::new(50, 0)
    } else {
        Decimal::new(20, 0)
    };
    let crisis_limit = if ctx.regime == Regime::Crisis {
        ctx.daily_order_limit_krw / Decimal::new(2, 0)
    } else {
        ctx.daily_order_limit_krw
    };
    vec![
        CheckResult {
            check_name: "weight_cap".to_string(),
            passed: ctx.proposed_weight_pct <= weight_cap,
            limit_value: weight_cap,
            actual_value: ctx.proposed_weight_pct,
        },
        CheckResult {
            check_name: "order_limit".to_string(),
            passed: ctx.order_amount_krw <= crisis_limit,
            limit_value: crisis_limit,
            actual_value: ctx.order_amount_krw,
        },
        CheckResult {
            check_name: "limit_price_gap".to_string(),
            passed: !price_gap_held(ctx.proposed_price, ctx.current_price),
            limit_value: Decimal::new(1, 2),
            actual_value: if ctx.proposed_price.is_zero() {
                Decimal::ONE
            } else {
                (ctx.current_price - ctx.proposed_price).abs() / ctx.proposed_price
            },
        },
        CheckResult {
            check_name: "sync_freshness".to_string(),
            passed: ctx.sync_age_hours <= Decimal::new(3, 0),
            limit_value: Decimal::new(3, 0),
            actual_value: ctx.sync_age_hours,
        },
        CheckResult {
            check_name: "crisis_no_new_buy".to_string(),
            passed: !(ctx.regime == Regime::Crisis && ctx.is_buy),
            limit_value: Decimal::ZERO,
            actual_value: if ctx.regime == Regime::Crisis && ctx.is_buy {
                Decimal::ONE
            } else {
                Decimal::ZERO
            },
        },
        CheckResult {
            check_name: "kill_switch".to_string(),
            passed: !ctx.kill_switch_on,
            limit_value: Decimal::ZERO,
            actual_value: if ctx.kill_switch_on {
                Decimal::ONE
            } else {
                Decimal::ZERO
            },
        },
    ]
}

pub fn all_passed(checks: &[CheckResult]) -> bool {
    checks.iter().all(|c| c.passed)
}
