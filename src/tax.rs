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

/// 금융소득종합과세 기준금액 (이자소득 + 배당소득 합계).
pub fn comprehensive_taxation_threshold() -> Decimal {
    Decimal::from(20_000_000)
}

/// 배당가산율(Gross-up). 지급일 기준으로 2027-01-01 이후 지급분부터 11%,
/// 그 전 지급분은 10%다. 사업연도가 아니라 지급일로 판정한다.
pub fn dividend_gross_up_rate(payment_date: NaiveDate) -> Decimal {
    if payment_date >= NaiveDate::from_ymd_opt(2027, 1, 1).unwrap() {
        Decimal::new(11, 2)
    } else {
        Decimal::new(10, 2)
    }
}

/// 가산 대상 배당액: 금융소득 합계가 기준금액을 넘는 부분 중 배당소득분.
/// 기준금액 이하이면 0이다.
pub fn gross_up_base(financial_income_total: Decimal, dividend_income: Decimal) -> Decimal {
    let excess = financial_income_total - comprehensive_taxation_threshold();
    if excess <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    excess.min(dividend_income).max(Decimal::ZERO)
}

/// 배당가산액 = 2,000만 원 초과분 중 배당분 × 배당가산율.
/// 공제액(배당세액공제) 상한 규칙은 확정 수치 확인 후 별도로 반영한다.
pub fn dividend_gross_up_amount(
    financial_income_total: Decimal,
    dividend_income: Decimal,
    payment_date: NaiveDate,
) -> Decimal {
    gross_up_base(financial_income_total, dividend_income) * dividend_gross_up_rate(payment_date)
}
