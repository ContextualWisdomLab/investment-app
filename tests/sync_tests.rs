use chrono::NaiveDate;
use investment_app::adapter::BrokerAdapter;
use investment_app::domain::OrderRequest;
use investment_app::mock_adapter::MockAdapter;
use investment_app::sync::{dedupe_transactions, reconcile_cash, sync_account};
use rust_decimal::Decimal;
use uuid::Uuid;

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

#[tokio::test]
async fn mock_sync_pipeline() {
    let adapter = MockAdapter;
    let from = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let to = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    let result = sync_account(&adapter, "mock-1", from, to).await.unwrap();
    assert_eq!(result.holdings.len(), 1);
    assert_eq!(result.transactions.len(), 1);
    // 현금 0 -> 1,000,000, 입금 거래로 전부 설명됨
    let unexplained = reconcile_cash(d("0"), result.balance.cash, &result.transactions);
    assert_eq!(unexplained, None);
}

#[tokio::test]
async fn unexplained_cash_becomes_external_flow_amount() {
    let adapter = MockAdapter;
    let from = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let to = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    let result = sync_account(&adapter, "mock-1", from, to).await.unwrap();
    // 현금이 거래 합계보다 50,000 많으면 설명 안 되는 변동
    let unexplained = reconcile_cash(d("0"), d("1050000"), &result.transactions);
    assert_eq!(unexplained, Some(d("50000")));
}

#[tokio::test]
async fn order_path_disabled_by_default() {
    let adapter = MockAdapter;
    let order = OrderRequest {
        idempotency_key: Uuid::new_v4(),
        account_ref: "mock-1".to_string(),
        side: investment_app::domain::Side::buy,
        symbol: "VOO".to_string(),
        quantity: d("1"),
        limit_price: d("540"),
    };
    assert!(adapter.place_order(&order).await.is_err());
}

#[test]
fn dedupe_by_external_id() {
    let adapter_tx = |id: &str| investment_app::domain::Transaction {
        external_id: Some(id.to_string()),
        kind: investment_app::domain::TransactionKind::buy,
        symbol: Some("VOO".to_string()),
        quantity: Some(d("1")),
        price: Some(d("540")),
        amount: d("-540"),
        currency: "USD".to_string(),
        fee: Decimal::ZERO,
        tax: Decimal::ZERO,
        executed_at: chrono::Utc::now(),
    };
    let deduped = dedupe_transactions(vec![adapter_tx("a"), adapter_tx("a"), adapter_tx("b")]);
    assert_eq!(deduped.len(), 2);
}
