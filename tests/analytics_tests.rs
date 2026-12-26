use investment_app::analytics::{decompose_fx_pnl, max_drawdown, time_weighted_return};
use investment_app::domain::Regime;
use investment_app::proposal::{all_passed, run_checks, ProposalContext};
use rust_decimal::Decimal;

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

#[test]
fn twr_excludes_external_flows() {
    // 100 -> 110 (+10%), 입금 후 210 -> 189 (-10%) => TWR -1%
    let twr = time_weighted_return(&[(d("100"), d("110")), (d("210"), d("189"))]).unwrap();
    assert_eq!(twr, d("-0.01"));
    assert_eq!(time_weighted_return(&[]), None);
}

#[test]
fn mdd_basic() {
    assert_eq!(max_drawdown(&[d("100"), d("120"), d("90"), d("110")]), d("0.25"));
    assert_eq!(max_drawdown(&[d("100"), d("110")]), d("0"));
}

#[test]
fn fx_decomposition_sums_to_total() {
    let (price_effect, fx_effect) =
        decompose_fx_pnl(d("10"), d("500"), d("540"), d("1300"), d("1400"));
    let total = d("10") * d("540") * d("1400") - d("10") * d("500") * d("1300");
    assert_eq!(price_effect + fx_effect, total);
}

fn base_context() -> ProposalContext {
    ProposalContext {
        regime: Regime::calm,
        is_buy: true,
        is_etf: false,
        proposed_weight_pct: d("7.4"),
        order_amount_krw: d("500000"),
        daily_order_limit_krw: d("2000000"),
        proposed_price: d("100"),
        current_price: d("100.4"),
        sync_age_hours: d("0.5"),
        kill_switch_on: false,
    }
}

#[test]
fn proposal_checks_pass_and_fail_closed() {
    assert!(all_passed(&run_checks(&base_context())));

    let mut ctx = base_context();
    ctx.proposed_weight_pct = d("25");
    assert!(!all_passed(&run_checks(&ctx)));

    let mut ctx = base_context();
    ctx.regime = Regime::crisis;
    assert!(!all_passed(&run_checks(&ctx))); // 위기 신규 매수 차단

    let mut ctx = base_context();
    ctx.kill_switch_on = true;
    assert!(!all_passed(&run_checks(&ctx)));

    let mut ctx = base_context();
    ctx.sync_age_hours = d("5");
    assert!(!all_passed(&run_checks(&ctx))); // 잔고 오래되면 주문 안 함
}
