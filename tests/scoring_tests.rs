use investment_app::scoring::{
    composite_score, floored_earnings_yield, standardize, winsorize, ObjectiveWeights,
    StockScores,
};
use rust_decimal::Decimal;

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

#[test]
fn standardize_mean_zero() {
    let scores = standardize(&[d("1"), d("2"), d("3")]);
    let mean = scores.iter().sum::<Decimal>() / d("3");
    assert!(mean.abs() < d("0.0000001"));
    assert!(scores[0] < scores[1] && scores[1] < scores[2]);
}

#[test]
fn standardize_zero_variance() {
    assert_eq!(standardize(&[d("5"), d("5")]), vec![d("0"), d("0")]);
}

#[test]
fn winsorize_clamps_extremes() {
    let values = winsorize(&[d("-10"), d("0"), d("10")], d("-2"), d("2"));
    assert_eq!(values, vec![d("-2"), d("0"), d("2")]);
}

#[test]
fn earnings_yield_floor_for_loss_makers() {
    assert_eq!(floored_earnings_yield(d("-0.30")), d("-0.05"));
    assert_eq!(floored_earnings_yield(d("0.08")), d("0.08"));
}

#[test]
fn composite_score_weighted_sum() {
    let scores = StockScores {
        symbol: "TEST".to_string(),
        value_score: d("1"),
        quality_score: d("0.5"),
        growth_score: d("0"),
        risk_score: d("0.2"),
    };
    let weights = ObjectiveWeights {
        value_weight: d("0.4"),
        quality_weight: d("0.3"),
        growth_weight: d("0.2"),
        risk_weight: d("0.1"),
    };
    // 0.4 + 0.15 + 0 - 0.02 = 0.53
    assert_eq!(composite_score(&scores, &weights), d("0.53"));
}
