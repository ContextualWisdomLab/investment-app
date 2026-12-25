//! 규칙 기반 리밸런싱 제안 생성 (자동매매 2단계의 기초).
//! no-trade band와 최소 주문 금액으로 과잉 매매를 억제한다.

use rust_decimal::Decimal;

#[derive(Debug, Clone)]
pub struct PositionWeight {
    pub symbol: String,
    pub current_weight_pct: Decimal,
    pub target_weight_pct: Decimal,
    pub current_value_krw: Decimal,
}

#[derive(Debug, Clone)]
pub struct RebalanceProposal {
    pub symbol: String,
    pub is_buy: bool,
    pub amount_krw: Decimal,
    pub weight_gap_pct: Decimal,
}

pub fn generate_proposals(
    positions: &[PositionWeight],
    total_value_krw: Decimal,
    no_trade_band_pct: Decimal,
    min_order_krw: Decimal,
) -> Vec<RebalanceProposal> {
    let mut proposals = Vec::new();
    for position in positions {
        let gap = position.target_weight_pct - position.current_weight_pct;
        if gap.abs() < no_trade_band_pct {
            continue;
        }
        let amount = (gap.abs() / Decimal::new(100, 0)) * total_value_krw;
        if amount < min_order_krw {
            continue;
        }
        proposals.push(RebalanceProposal {
            symbol: position.symbol.clone(),
            is_buy: gap > Decimal::ZERO,
            amount_krw: amount,
            weight_gap_pct: gap,
        });
    }
    // 비중 이탈 큰 순으로 정렬
    proposals.sort_by(|a, b| b.weight_gap_pct.abs().cmp(&a.weight_gap_pct.abs()));
    proposals
}
