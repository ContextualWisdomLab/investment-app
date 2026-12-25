//! 증권사 어댑터 공통 인터페이스.
//! 증권사 응답의 camelCase 키는 어댑터 경계에서 snake_case 도메인 타입으로
//! 변환하고, 안쪽으로는 들이지 않는다.

use async_trait::async_trait;
use chrono::NaiveDate;

use crate::domain::{
    BalanceSnapshot, Broker, BrokerAccount, Holding, OrderAck, OrderRequest, OrderStatus,
    Transaction,
};

#[derive(Debug, thiserror::Error)]
pub enum AdapterError {
    #[error("인증 실패: {0}")]
    Auth(String),
    #[error("호출 한도 초과")]
    RateLimited,
    #[error("응답 스키마 검증 실패: {0}")]
    Schema(String),
    #[error("네트워크 오류: {0}")]
    Network(String),
    #[error("주문 경로 비활성화 (단계 승격 전)")]
    OrderDisabled,
}

#[async_trait]
pub trait BrokerAdapter: Send + Sync {
    fn broker(&self) -> Broker;

    async fn list_accounts(&self) -> Result<Vec<BrokerAccount>, AdapterError>;

    async fn fetch_balance(
        &self,
        account_ref: &str,
    ) -> Result<BalanceSnapshot, AdapterError>;

    async fn fetch_holdings(
        &self,
        account_ref: &str,
    ) -> Result<Vec<Holding>, AdapterError>;

    async fn fetch_transactions(
        &self,
        account_ref: &str,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Transaction>, AdapterError>;

    /// 주문은 단계 승격 전까지 기본 비활성화 (fail-closed).
    async fn place_order(&self, _order: &OrderRequest) -> Result<OrderAck, AdapterError> {
        Err(AdapterError::OrderDisabled)
    }

    async fn fetch_order_status(
        &self,
        broker_order_id: &str,
    ) -> Result<OrderStatus, AdapterError>;
}
