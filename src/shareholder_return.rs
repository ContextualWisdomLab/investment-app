//! 고배당기업 판정과 주주환원율.
//!
//! 2027년 사업연도 배당부터 이익배당금액에 소각한 자기주식 취득가액을
//! 더한 주주환원율도 고배당기업 판정에 쓰인다. 자사주 매입액과 소각분
//! 취득가액을 나눠 수집해야 매입만 한 기업을 주주환원형으로 잘못
//! 분류하지 않는다. 매입액은 환원율에 넣지 않고, 소각분 취득가액만 넣는다.

use rust_decimal::Decimal;

/// 수집 항목: 배당과 자기주식 활동을 분리해 기록한다.
#[derive(Debug, Clone)]
pub struct ShareholderReturnRecord {
    pub symbol: String,
    pub fiscal_year: i32,
    /// 이익배당금액
    pub dividend_amount: Decimal,
    /// 자기주식 매입액 (환원율 계산에 넣지 않는다)
    pub treasury_purchase_amount: Decimal,
    /// 소각한 자기주식 취득가액 (2027년 사업연도부터 환원율에 포함)
    pub treasury_cancelled_acquisition_cost: Decimal,
    /// 당기순이익 (분모)
    pub net_income: Decimal,
}

/// 주주환원율. 2027년 사업연도부터 소각분 취득가액을 더한다.
/// 순이익이 0 이하이면 판정 불가로 None.
pub fn shareholder_return_rate(record: &ShareholderReturnRecord) -> Option<Decimal> {
    if record.net_income <= Decimal::ZERO {
        return None;
    }
    let numerator = if record.fiscal_year >= 2027 {
        record.dividend_amount + record.treasury_cancelled_acquisition_cost
    } else {
        record.dividend_amount
    };
    Some(numerator / record.net_income)
}

/// 고배당기업 판정. 기준 비율 이상이면 고배당기업으로 본다.
pub fn is_high_dividend_company(
    record: &ShareholderReturnRecord,
    threshold_rate: Decimal,
) -> bool {
    shareholder_return_rate(record)
        .map(|rate| rate >= threshold_rate)
        .unwrap_or(false)
}
