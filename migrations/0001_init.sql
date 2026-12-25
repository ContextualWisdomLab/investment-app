-- 0001_init.sql: 투자 앱 초기 스키마
-- 모든 이름 snake_case, 금액 numeric, 시각 timestamptz

create table broker_accounts (
  id          bigint generated always as identity primary key,
  broker      text not null check (broker in ('kis','toss','kakaopay')),
  account_ref text not null,              -- 증권사 계좌 식별자 (마스킹 표시용 별도 컬럼)
  account_mask text not null,
  currency    text not null default 'KRW',
  created_at  timestamptz not null default now(),
  unique (broker, account_ref)
);

create table balance_snapshots (
  id          bigint generated always as identity primary key,
  account_id  bigint not null references broker_accounts(id),
  taken_at    timestamptz not null,
  total_value numeric(20,2) not null,
  cash        numeric(20,2) not null,
  currency    text not null,
  fx_rate     numeric(12,4),              -- 원화 환산에 쓴 환율
  source      text not null check (source in ('api','derived')),
  unique (account_id, taken_at)
);

create table holdings_snapshots (
  id           bigint generated always as identity primary key,
  snapshot_id  bigint not null references balance_snapshots(id),
  symbol       text not null,
  quantity     numeric(20,6) not null,
  avg_price    numeric(20,6),
  market_price numeric(20,6),
  currency     text not null,
  unique (snapshot_id, symbol)
);

create table transactions (
  id           bigint generated always as identity primary key,
  account_id   bigint not null references broker_accounts(id),
  external_id  text,                      -- 증권사 체결/거래 식별자
  kind         text not null check (kind in
                 ('buy','sell','dividend','interest','deposit','withdraw','fx','fee','tax','external_flow')),
  symbol       text,
  quantity     numeric(20,6),
  price        numeric(20,6),
  amount       numeric(20,2) not null,    -- 부호 포함, 계좌 통화 기준
  currency     text not null,
  fee          numeric(20,2) not null default 0,
  tax          numeric(20,2) not null default 0,
  executed_at  timestamptz not null,
  origin       text not null default 'manual' check (origin in ('manual','auto')),
  order_id     bigint,                    -- 자동 주문이면 orders 참조
  unique (account_id, external_id)
);

create table proposals (
  id           bigint generated always as identity primary key,
  bundle_id    uuid not null,
  side         text not null check (side in ('buy','sell')),
  symbol       text not null,
  quantity     numeric(20,6) not null,
  limit_price  numeric(20,6) not null,
  rationale    text not null,
  premise      text not null,             -- 전제 한 문장
  falsifier    text not null,             -- 틀렸다는 신호
  mu           numeric(10,6),
  sigma        numeric(10,6),
  checks       jsonb not null,            -- 제약 검사 결과
  status       text not null default 'pending'
               check (status in ('pending','approved','rejected','expired','held')),
  expires_at   timestamptz not null,
  created_at   timestamptz not null default now()
);

create table decisions (
  id           bigint generated always as identity primary key,
  proposal_id  bigint not null references proposals(id),
  decision     text not null check (decision in ('approved','rejected')),
  reason       text,                      -- 거절 사유 칩
  decided_at   timestamptz not null default now(),
  unique (proposal_id)
);

create table orders (
  id              bigint generated always as identity primary key,
  proposal_id     bigint not null references proposals(id),
  account_id      bigint not null references broker_accounts(id),
  idempotency_key uuid not null unique,   -- 중복 주문 방지
  broker_order_id text,
  status          text not null check (status in
                    ('submitted','filled','partial','cancelled','rejected','held')),
  filled_qty      numeric(20,6) not null default 0,
  filled_price    numeric(20,6),
  submitted_at    timestamptz,
  filled_at       timestamptz
);

create table signal_observations (
  id          bigint generated always as identity primary key,
  observed_on date not null,
  signal      text not null,              -- cii_tw, vix, shipping, sentiment, ...
  value       numeric(20,6),
  source      text not null,              -- worldmonitor, market, macro
  unique (observed_on, signal, source)
);

create table theta_estimates (
  id           bigint generated always as identity primary key,
  estimated_on date not null unique,
  theta        numeric(10,6) not null,
  theta_se     numeric(10,6) not null,    -- 표준오차, 화면 표기용
  regime       text not null check (regime in ('calm','warn','crisis')),
  model_run_id text not null              -- fast-mlsirm 실행 식별자
);

create table signal_items (
  id             bigint generated always as identity primary key,
  model_run_id   text not null,
  signal         text not null,
  discrimination numeric(10,6),
  difficulty     numeric(10,6),
  status         text not null check (status in ('active','downweighted','excluded')),
  unique (model_run_id, signal)
);

create table audit_log (
  id         bigint generated always as identity primary key,
  occurred_at timestamptz not null default now(),
  actor      text not null check (actor in ('user','engine','sync','system')),
  event      text not null,
  detail     jsonb not null default '{}'
);
