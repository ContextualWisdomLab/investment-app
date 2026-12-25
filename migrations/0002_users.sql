-- 0002_users.sql: 회원 기능 (초대 전용, 소수 사용자)
-- 각 회원은 자기 계좌·자기 API 키·자기 승인만 다룬다.

create table users (
  id            bigint generated always as identity primary key,
  email         text not null unique,
  display_name  text not null,
  password_hash text not null,
  role          text not null default 'member' check (role in ('admin','member')),
  created_at    timestamptz not null default now()
);

create table invitations (
  id          bigint generated always as identity primary key,
  email       text not null,
  token_hash  text not null unique,
  invited_by  bigint not null references users(id),
  expires_at  timestamptz not null,
  accepted_at timestamptz,
  created_at  timestamptz not null default now()
);

create table sessions (
  id           bigint generated always as identity primary key,
  user_id      bigint not null references users(id),
  token_hash   text not null unique,
  expires_at   timestamptz not null,
  created_at   timestamptz not null default now(),
  last_seen_at timestamptz not null default now()
);

-- 데이터 소유권: 계좌와 제안은 회원에게 귀속된다.
alter table broker_accounts
  add column user_id bigint references users(id);
alter table proposals
  add column user_id bigint references users(id);

create index ix_broker_accounts_user_id on broker_accounts (user_id);
create index ix_proposals_user_id on proposals (user_id);
create index ix_sessions_user_id on sessions (user_id);
