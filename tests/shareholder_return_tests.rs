use investment_app::shareholder_return::{
    is_high_dividend_company, shareholder_return_rate, ShareholderReturnRecord,
};
use rust_decimal::Decimal;

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

fn record(fiscal_year: i32, dividend: &str, purchase: &str, cancelled: &str) -> ShareholderReturnRecord {
    ShareholderReturnRecord {
        symbol: "TEST".to_string(),
        fiscal_year,
        dividend_amount: d(dividend),
        treasury_purchase_amount: d(purchase),
        treasury_cancelled_acquisition_cost: d(cancelled),
        net_income: d("1000"),
    }
}

#[test]
fn cancelled_cost_counts_from_2027() {
    // 2026년: 배당 300 / 순이익 1000 = 0.3 (소각분 제외)
    assert_eq!(
        shareholder_return_rate(&record(2026, "300", "0", "150")),
        Some(d("0.3"))
    );
    // 2027년: (300 + 150) / 1000 = 0.45
    assert_eq!(
        shareholder_return_rate(&record(2027, "300", "0", "150")),
        Some(d("0.45"))
    );
}

#[test]
fn buyback_without_cancellation_is_not_shareholder_return() {
    // 매입 500, 소각 0 → 환원율은 배당만으로 계산
    let buyback_only = record(2027, "100", "500", "0");
    assert_eq!(shareholder_return_rate(&buyback_only), Some(d("0.1")));
    assert!(!is_high_dividend_company(&buyback_only, d("0.4")));
}

#[test]
fn high_dividend_determination_with_cancellation() {
    let cancelling = record(2027, "300", "200", "150");
    assert!(is_high_dividend_company(&cancelling, d("0.4")));
    // 같은 수치라도 2026년 사업연도면 기준 미달
    let previous_year = record(2026, "300", "200", "150");
    assert!(!is_high_dividend_company(&previous_year, d("0.4")));
}

#[test]
fn non_positive_net_income_is_undecidable() {
    let mut loss = record(2027, "300", "0", "150");
    loss.net_income = d("-100");
    assert_eq!(shareholder_return_rate(&loss), None);
    assert!(!is_high_dividend_company(&loss, d("0.4")));
}
