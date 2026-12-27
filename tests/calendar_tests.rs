use chrono::NaiveDate;
use investment_app::calendar::{
    is_settlement_day, last_buy_date_for_dividend, settlement_date, year_end_ex_dividend_date,
    RecordDateDisclosure,
};

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

#[test]
fn december_31_is_not_a_settlement_day() {
    assert!(!is_settlement_day(date(2026, 12, 31), &[]));
    assert!(!is_settlement_day(date(2027, 1, 1), &[]));
    assert!(is_settlement_day(date(2026, 12, 30), &[]));
}

#[test]
fn december_29_buy_settles_in_new_year() {
    // 12월 29일 매수: 30일(1), 31일 제외, 1월 1일 제외, 주말 제외, 1월 4일(2)
    assert_eq!(settlement_date(date(2026, 12, 29), &[]), date(2027, 1, 4));
    // 12월 28일 매수: 29일(1), 30일(2) — 연내 결제
    assert_eq!(settlement_date(date(2026, 12, 28), &[]), date(2026, 12, 30));
}

#[test]
fn ex_dividend_only_after_disclosure_check() {
    assert_eq!(
        year_end_ex_dividend_date(2026, RecordDateDisclosure::ConfirmedYearEnd),
        Some(date(2026, 12, 29))
    );
    // 기준일을 이듬해로 옮긴 종목은 제외
    assert_eq!(
        year_end_ex_dividend_date(2026, RecordDateDisclosure::MovedToNextYear),
        None
    );
    // 공시 미확인 종목은 배당락으로 표시하지 않음
    assert_eq!(
        year_end_ex_dividend_date(2026, RecordDateDisclosure::Unchecked),
        None
    );
}

#[test]
fn last_buy_date_is_december_28() {
    assert_eq!(
        last_buy_date_for_dividend(2026, RecordDateDisclosure::ConfirmedYearEnd),
        Some(date(2026, 12, 28))
    );
}
