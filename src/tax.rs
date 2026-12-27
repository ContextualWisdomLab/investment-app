//! 계좌 유형별 세제 규칙.
//!
//! 생산적금융 ISA: 2026-12-22 공포된 조세특례제한법 개정으로
//! 2027-01-01 시행 예정이며 이자소득과 배당소득이 금액 한도 없이
//! 전액 비과세다. 다만 계좌 출시일이 미정이라, 출시일이 확정되기
//! 전까지 이 비과세를 현재 사용 가능한 계좌의 세후 배당수익률
//! 계산에 반영하지 않는다. 출시일 확정 시 활성화한다.

use chrono::NaiveDate;
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountType {
    General,
    Isa,
    /// 생산적금융 ISA (출시일 미정, 비과세 미적용 상태로 분리 보관)
    ProductiveFinanceIsa,
}

/// 생산적금융 ISA 비과세 시행일.
pub fn productive_finance_isa_effective_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
}

/// 배당소득 세율. 생산적금융 ISA는 출시일이 확정되고 시행일이
/// 지난 뒤에만 0을 돌려준다. 그 전에는 일반 세율을 적용한다.
pub fn dividend_tax_rate(
    account_type: AccountType,
    on_date: NaiveDate,
    productive_finance_isa_launch_date: Option<NaiveDate>,
    general_rate: Decimal,
) -> Decimal {
    match account_type {
        AccountType::ProductiveFinanceIsa => match productive_finance_isa_launch_date {
            Some(launch_date)
                if on_date >= launch_date
                    && on_date >= productive_finance_isa_effective_date() =>
            {
                Decimal::ZERO
            }
            _ => general_rate,
        },
        AccountType::General | AccountType::Isa => general_rate,
    }
}

/// 세후 배당수익률 = 세전 수익률 × (1 - 세율)
pub fn after_tax_dividend_yield(
    pre_tax_yield: Decimal,
    account_type: AccountType,
    on_date: NaiveDate,
    productive_finance_isa_launch_date: Option<NaiveDate>,
    general_rate: Decimal,
) -> Decimal {
    let rate = dividend_tax_rate(
        account_type,
        on_date,
        productive_finance_isa_launch_date,
        general_rate,
    );
    pre_tax_yield * (Decimal::ONE - rate)
}
