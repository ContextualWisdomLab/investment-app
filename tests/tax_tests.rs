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

use investment_app::tax::{dividend_gross_up_amount, dividend_gross_up_rate, gross_up_base};

#[test]
fn gross_up_rate_switches_on_payment_date() {
    assert_eq!(dividend_gross_up_rate(date(2026, 12, 31)), d("0.10"));
    assert_eq!(dividend_gross_up_rate(date(2027, 1, 1)), d("0.11"));
}

#[test]
fn gross_up_boundary_at_twenty_million() {
    let pay = date(2027, 3, 31);
    // 정확히 2,000만 원: 초과분 없음
    assert_eq!(dividend_gross_up_amount(d("20000000"), d("20000000"), pay), d("0"));
    // 1원 초과: 초과분 1원에만 11%
    assert_eq!(dividend_gross_up_amount(d("20000001"), d("20000001"), pay), d("0.11"));
    // 2,000만 원 미만
    assert_eq!(dividend_gross_up_amount(d("19999999"), d("19999999"), pay), d("0"));
}

#[test]
fn gross_up_applies_only_to_dividend_part_of_excess() {
    // 이자 1,900만 + 배당 300만 = 2,200만: 초과 200만 모두 배당분
    assert_eq!(gross_up_base(d("22000000"), d("3000000")), d("2000000"));
    // 이자 2,500만 + 배당 100만: 초과 600만이지만 배당은 100만뿐
    assert_eq!(gross_up_base(d("26000000"), d("1000000")), d("1000000"));
    assert_eq!(
        dividend_gross_up_amount(d("22000000"), d("3000000"), date(2027, 3, 31)),
        d("220000")
    );
    // 같은 금액도 2026년 지급분은 10%
    assert_eq!(
        dividend_gross_up_amount(d("22000000"), d("3000000"), date(2026, 12, 30)),
        d("200000")
    );
}
