//! 동기화 파이프라인. 잔고 스냅샷이 정답, 거래내역으로 변동을 설명한다.
//! 설명되지 않는 현금 변동은 external_flow로 기록한다 (수동 입력 없음).

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::adapter::{AdapterError, BrokerAdapter};
use crate::domain::{BalanceSnapshot, Holding, Transaction, TransactionKind};

#[derive(Debug)]
pub struct SyncResult {
    pub balance: BalanceSnapshot,
    pub holdings: Vec<Holding>,
    pub transactions: Vec<Transaction>,
}

pub async fn sync_account(
    adapter: &dyn BrokerAdapter,
    account_ref: &str,
    from_date: NaiveDate,
    to_date: NaiveDate,
) -> Result<SyncResult, AdapterError> {
    let balance = adapter.fetch_balance(account_ref).await?;
    let holdings = adapter.fetch_holdings(account_ref).await?;
    let transactions = adapter
        .fetch_transactions(account_ref, from_date, to_date)
        .await?;
    Ok(SyncResult {
        balance,
        holdings,
        transactions,
    })
}

/// 잔고 대조: 스냅샷 간 현금 변동 - 거래 합계 = 설명 안 되는 변동.
/// 0이 아니면 external_flow 거래로 기록할 금액을 돌려준다.
pub fn reconcile_cash(
    previous_cash: Decimal,
    current_cash: Decimal,
    transactions: &[Transaction],
) -> Option<Decimal> {
    let explained: Decimal = transactions.iter().map(|t| t.amount).sum();
    let unexplained = (current_cash - previous_cash) - explained;
    if unexplained.is_zero() {
        None
    } else {
        Some(unexplained)
    }
}

pub fn external_flow_transaction(
    amount: Decimal,
    currency: &str,
    executed_at: chrono::DateTime<chrono::Utc>,
) -> Transaction {
    Transaction {
        external_id: None,
        kind: TransactionKind::external_flow,
        symbol: None,
        quantity: None,
        price: None,
        amount,
        currency: currency.to_string(),
        fee: Decimal::ZERO,
        tax: Decimal::ZERO,
        executed_at,
    }
}

/// 멱등성: 같은 external_id 거래는 한 번만 반영한다.
pub fn dedupe_transactions(transactions: Vec<Transaction>) -> Vec<Transaction> {
    let mut seen = std::collections::HashSet::new();
    transactions
        .into_iter()
        .filter(|t| match &t.external_id {
            Some(id) => seen.insert(id.clone()),
            None => true,
        })
        .collect()
}
