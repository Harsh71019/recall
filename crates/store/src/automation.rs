//! Battery days and the log of push notifications already sent.

use chrono::{Datelike, NaiveDate};
use sqlx::PgPool;

use crate::StoreError;

/// ISO weekdays (1 = Monday) on which the battery is expected.
pub async fn battery_days(pool: &PgPool) -> Result<Vec<i16>, StoreError> {
    let mut days: Vec<i16> =
        sqlx::query_scalar("SELECT weekdays FROM battery_schedule WHERE singleton")
            .fetch_optional(pool)
            .await?
            .unwrap_or_else(|| (1..=7).collect());
    days.sort_unstable();
    Ok(days)
}

pub async fn set_battery_days(pool: &PgPool, mut days: Vec<i16>) -> Result<Vec<i16>, StoreError> {
    days.sort_unstable();
    days.dedup();
    if days.is_empty() || days.iter().any(|day| !(1..=7).contains(day)) {
        return Err(StoreError::Conflict);
    }
    sqlx::query(
        "INSERT INTO battery_schedule (weekdays) VALUES ($1)
         ON CONFLICT (singleton) DO UPDATE SET weekdays=EXCLUDED.weekdays, updated_at=now()",
    )
    .bind(&days)
    .execute(pool)
    .await?;
    Ok(days)
}

pub fn is_battery_day(days: &[i16], day: NaiveDate) -> bool {
    days.contains(&(day.weekday().number_from_monday() as i16))
}

pub async fn was_sent(pool: &PgPool, kind: &str, period: &str) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM notification_sent WHERE kind=$1 AND period=$2)",
    )
    .bind(kind)
    .bind(period)
    .fetch_one(pool)
    .await?)
}

pub async fn mark_sent(pool: &PgPool, kind: &str, period: &str) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO notification_sent (kind,period) VALUES ($1,$2) ON CONFLICT DO NOTHING",
    )
    .bind(kind)
    .bind(period)
    .execute(pool)
    .await?;
    Ok(())
}

/// Study drafts waiting for the owner's check, and card drafts waiting for approval.
pub async fn waiting_for_owner(pool: &PgPool) -> Result<(i64, i64), StoreError> {
    Ok(sqlx::query_as(
        "SELECT (SELECT count(*) FROM study_preparation WHERE status='review'),
                (SELECT count(*) FROM card_draft WHERE status='pending')",
    )
    .fetch_one(pool)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_days_use_iso_weekdays() {
        let monday = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert!(is_battery_day(&[1, 2, 4, 6], monday));
        assert!(!is_battery_day(
            &[1, 2, 4, 6],
            monday.succ_opt().unwrap().succ_opt().unwrap()
        ));
        assert!(is_battery_day(
            &[7],
            NaiveDate::from_ymd_opt(2026, 12, 13).unwrap()
        ));
    }
}
