use chrono::NaiveDate;
use investment_app::tax::{after_tax_dividend_yield, dividend_tax_rate, AccountType};
use rust_decimal::Decimal;

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

#[test]
fn productive_finance_isa_not_applied_before_launch_confirmed() {
    // 출시일 미정: 시행일이 지나도 일반 세율 적용
    let rate = dividend_tax_rate(
        AccountType::ProductiveFinanceIsa,
        date(2027, 6, 1),
        None,
        d("0.154"),
    );
    assert_eq!(rate, d("0.154"));
}

#[test]
fn productive_finance_isa_exempt_after_launch_and_effective_date() {
    let launch = Some(date(2027, 3, 1));
    assert_eq!(
        dividend_tax_rate(
            AccountType::ProductiveFinanceIsa,
            date(2027, 3, 1),
            launch,
            d("0.154")
        ),
        d("0")
    );
    // 출시 전 날짜에는 비과세 미적용
    assert_eq!(
        dividend_tax_rate(
            AccountType::ProductiveFinanceIsa,
            date(2027, 2, 1),
            launch,
            d("0.154")
        ),
        d("0.154")
    );
}

#[test]
fn after_tax_yield_uses_general_rate_until_activation() {
    // 세전 4%, 출시일 미정 → 세후 4% × (1 - 0.154)
    let yield_after_tax = after_tax_dividend_yield(
        d("0.04"),
        AccountType::ProductiveFinanceIsa,
        date(2027, 6, 1),
        None,
        d("0.154"),
    );
    assert_eq!(yield_after_tax, d("0.03384"));
    // 활성화 뒤에는 세전과 동일
    let exempt = after_tax_dividend_yield(
        d("0.04"),
        AccountType::ProductiveFinanceIsa,
        date(2027, 6, 1),
        Some(date(2027, 3, 1)),
        d("0.154"),
    );
    assert_eq!(exempt, d("0.04"));
}
