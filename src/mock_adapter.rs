//! 테스트·개발용 mock 어댑터. 실제 API 키 없이 파이프라인을 검증한다.

use async_trait::async_trait;
use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;

use crate::adapter::{AdapterError, BrokerAdapter};
use crate::domain::{
    BalanceSnapshot, Broker, BrokerAccount, Holding, OrderStatus, Transaction, TransactionKind,
};

pub struct MockAdapter;

#[async_trait]
impl BrokerAdapter for MockAdapter {
    fn broker(&self) -> Broker {
        Broker::toss
    }

    async fn list_accounts(&self) -> Result<Vec<BrokerAccount>, AdapterError> {
        Ok(vec![BrokerAccount {
            broker: Broker::toss,
            account_ref: "mock-1".to_string(),
            account_mask: "****1234".to_string(),
            currency: "KRW".to_string(),
        }])
    }

    async fn fetch_balance(
        &self,
        account_ref: &str,
    ) -> Result<BalanceSnapshot, AdapterError> {
        Ok(BalanceSnapshot {
            account_ref: account_ref.to_string(),
            taken_at: Utc::now(),
            total_value: Decimal::new(10_000_000, 0),
            cash: Decimal::new(1_000_000, 0),
            currency: "KRW".to_string(),
            fx_rate: None,
        })
    }

    async fn fetch_holdings(
        &self,
        _account_ref: &str,
    ) -> Result<Vec<Holding>, AdapterError> {
        Ok(vec![Holding {
            symbol: "VOO".to_string(),
            quantity: Decimal::new(10, 0),
            avg_price: Some(Decimal::new(500, 0)),
            market_price: Some(Decimal::new(540, 0)),
            currency: "USD".to_string(),
        }])
    }

    async fn fetch_transactions(
        &self,
        _account_ref: &str,
        _from_date: NaiveDate,
        _to_date: NaiveDate,
    ) -> Result<Vec<Transaction>, AdapterError> {
        Ok(vec![Transaction {
            external_id: Some("mock-tx-1".to_string()),
            kind: TransactionKind::deposit,
            symbol: None,
            quantity: None,
            price: None,
            amount: Decimal::new(1_000_000, 0),
            currency: "KRW".to_string(),
            fee: Decimal::ZERO,
            tax: Decimal::ZERO,
            executed_at: Utc::now(),
        }])
    }

    async fn fetch_order_status(
        &self,
        _broker_order_id: &str,
    ) -> Result<OrderStatus, AdapterError> {
        Ok(OrderStatus::filled)
    }
}
