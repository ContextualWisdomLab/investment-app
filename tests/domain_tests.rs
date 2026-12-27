use investment_app::domain::{classify_regime, price_gap_held, Regime, TransactionKind};
use rust_decimal::Decimal;

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

#[test]
fn regime_hysteresis() {
    // 평온에서 주의 진입은 0.8 이상
    assert_eq!(classify_regime(d("0.7"), Regime::calm), Regime::calm);
    assert_eq!(classify_regime(d("0.8"), Regime::calm), Regime::warn);
    // 주의에서 평온 복귀는 0.5 미만 (히스테리시스)
    assert_eq!(classify_regime(d("0.6"), Regime::warn), Regime::warn);
    assert_eq!(classify_regime(d("0.4"), Regime::warn), Regime::calm);
    // 위기 진입은 빠르게, 복귀는 느리게
    assert_eq!(classify_regime(d("1.6"), Regime::calm), Regime::crisis);
    assert_eq!(classify_regime(d("1.3"), Regime::crisis), Regime::crisis);
    assert_eq!(classify_regime(d("1.1"), Regime::crisis), Regime::warn);
}

#[test]
fn price_gap_threshold() {
    assert!(!price_gap_held(d("100"), d("100.9")));
    assert!(price_gap_held(d("100"), d("101.1")));
    assert!(price_gap_held(d("0"), d("100")));
}

#[test]
fn serialization_keys_are_snake_case() {
    let json = serde_json::to_string(&TransactionKind::external_flow).unwrap();
    assert_eq!(json, "\"external_flow\"");
    let json = serde_json::to_string(&Regime::crisis).unwrap();
    assert_eq!(json, "\"crisis\"");
}
