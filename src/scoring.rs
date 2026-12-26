//! 종목 점수 산출. 지표는 사전 계산해 표준화한 상수로 만들고,
//! 최적화는 선형으로 유지한다 (방법 A/B).
//! PER 대신 이익수익률 E/P를 쓰고, 적자 종목은 하한을 둔다.

use rust_decimal::Decimal;

#[derive(Debug, Clone)]
pub struct StockMetrics {
    pub symbol: String,
    pub earnings_yield: Option<Decimal>, // E/P
    pub net_margin: Option<Decimal>,
    pub roe: Option<Decimal>,
    pub earnings_growth: Option<Decimal>,
    pub debt_ratio: Option<Decimal>,
    pub volatility: Option<Decimal>,
}

#[derive(Debug, Clone)]
pub struct StockScores {
    pub symbol: String,
    pub value_score: Decimal,
    pub quality_score: Decimal,
    pub growth_score: Decimal,
    pub risk_score: Decimal,
}

#[derive(Debug, Clone, Copy)]
pub struct ObjectiveWeights {
    pub value_weight: Decimal,
    pub quality_weight: Decimal,
    pub growth_weight: Decimal,
    pub risk_weight: Decimal,
}

/// 윈저라이즈: 극단값을 분위 경계로 자른다.
pub fn winsorize(values: &[Decimal], lower: Decimal, upper: Decimal) -> Vec<Decimal> {
    values
        .iter()
        .map(|v| (*v).clamp(lower, upper))
        .collect()
}

/// 표준화(z-score). 분산이 0이면 전부 0.
pub fn standardize(values: &[Decimal]) -> Vec<Decimal> {
    if values.is_empty() {
        return Vec::new();
    }
    let n = Decimal::from(values.len() as u64);
    let mean = values.iter().sum::<Decimal>() / n;
    let variance = values
        .iter()
        .map(|v| (*v - mean) * (*v - mean))
        .sum::<Decimal>()
        / n;
    if variance.is_zero() {
        return vec![Decimal::ZERO; values.len()];
    }
    // Decimal sqrt: f64 경유는 점수 산출에서만 허용하지 않는다.
    // 뉴턴 반복으로 제곱근을 구한다.
    let std_dev = decimal_sqrt(variance);
    values.iter().map(|v| (*v - mean) / std_dev).collect()
}

fn decimal_sqrt(value: Decimal) -> Decimal {
    if value.is_zero() {
        return Decimal::ZERO;
    }
    let mut guess = value / Decimal::TWO;
    for _ in 0..50 {
        let next = (guess + value / guess) / Decimal::TWO;
        if (next - guess).abs() < Decimal::new(1, 12) {
            return next;
        }
        guess = next;
    }
    guess
}

/// 이익수익률 하한: 적자 폭이 큰 종목의 과도한 불리함을 막는다.
pub fn floored_earnings_yield(earnings_yield: Decimal) -> Decimal {
    earnings_yield.max(Decimal::new(-5, 2)) // -0.05
}

/// 종목별 종합 점수 mu_i = w_V v_i + w_Q q_i + w_G g_i - w_R r_i
pub fn composite_score(scores: &StockScores, weights: &ObjectiveWeights) -> Decimal {
    weights.value_weight * scores.value_score
        + weights.quality_weight * scores.quality_score
        + weights.growth_weight * scores.growth_score
        - weights.risk_weight * scores.risk_score
}
