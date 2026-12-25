use investment_app::rebalance::{generate_proposals, PositionWeight};
use rust_decimal::Decimal;

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

fn position(symbol: &str, current: &str, target: &str) -> PositionWeight {
    PositionWeight {
        symbol: symbol.to_string(),
        current_weight_pct: d(current),
        target_weight_pct: d(target),
        current_value_krw: d("0"),
    }
}

#[test]
fn band_and_min_order_filter() {
    let positions = vec![
        position("VOO", "40", "55"),       // +15%p 매수
        position("005930", "30", "20"),    // -10%p 매도
        position("CASH", "30", "25"),      // -5%p, band 1%p 통과
        position("SMALL", "10.5", "10"),   // 0.5%p, band에서 제외
    ];
    let proposals = generate_proposals(&positions, d("40000000"), d("1"), d("100000"));
    assert_eq!(proposals.len(), 3);
    assert_eq!(proposals[0].symbol, "VOO");
    assert!(proposals[0].is_buy);
    assert_eq!(proposals[0].amount_krw, d("6000000"));
    assert!(!proposals[1].is_buy);
}

#[test]
fn min_order_excludes_small_amounts() {
    let positions = vec![position("VOO", "40", "42")];
    // 총자산 100만원, 2%p = 2만원 < 최소 10만원
    let proposals = generate_proposals(&positions, d("1000000"), d("1"), d("100000"));
    assert!(proposals.is_empty());
}
