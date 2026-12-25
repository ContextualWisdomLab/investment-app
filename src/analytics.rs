//! 수익률 계산. 입출금은 수익이 아니다.
//! TWR: 외부 흐름 시점마다 구간을 나눠 구간 수익률을 곱한다.

use rust_decimal::Decimal;

/// 구간 수익률 목록에서 시간가중수익률(TWR)을 계산한다.
/// 각 구간: (구간 시작 평가액, 구간 끝 평가액) — 외부 흐름 반영 후 시작값 기준.
pub fn time_weighted_return(segments: &[(Decimal, Decimal)]) -> Option<Decimal> {
    if segments.is_empty() {
        return None;
    }
    let mut growth = Decimal::ONE;
    for (start_value, end_value) in segments {
        if start_value.is_zero() {
            return None;
        }
        growth *= end_value / start_value;
    }
    Some(growth - Decimal::ONE)
}

/// 최대 낙폭(MDD). 평가액 시계열 기준, 양수 비율로 반환.
pub fn max_drawdown(values: &[Decimal]) -> Decimal {
    let mut peak = Decimal::ZERO;
    let mut worst = Decimal::ZERO;
    for value in values {
        if *value > peak {
            peak = *value;
        }
        if !peak.is_zero() {
            let drawdown = (peak - value) / peak;
            if drawdown > worst {
                worst = drawdown;
            }
        }
    }
    worst
}

/// 해외 종목 손익 분해: 주가 효과와 환율 효과.
pub fn decompose_fx_pnl(
    quantity: Decimal,
    avg_price: Decimal,
    market_price: Decimal,
    avg_fx_rate: Decimal,
    current_fx_rate: Decimal,
) -> (Decimal, Decimal) {
    let price_effect = quantity * (market_price - avg_price) * current_fx_rate;
    let fx_effect = quantity * avg_price * (current_fx_rate - avg_fx_rate);
    (price_effect, fx_effect)
}
