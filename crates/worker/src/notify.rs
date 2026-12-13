//! Push notifications through ntfy: a morning nudge when something needs doing,
//! a Sunday-evening weekly summary, and alerts from other jobs.

use std::{env, time::Duration};

use chrono::{Datelike, Timelike, Utc, Weekday};
use chrono_tz::Tz;
use recall_store::{automation, hud, weekly};
use reqwest::{Client, Url};
use serde_json::Value;
use sqlx::PgPool;

pub struct Ntfy {
    client: Client,
    topic: Url,
    token: Option<String>,
    click: Option<String>,
    zone: Tz,
    morning_hour: u32,
}

impl Ntfy {
    /// `None` when RECALL_NTFY_URL is unset, which turns notifications off.
    pub fn from_env(zone: Tz) -> Result<Option<Self>, String> {
        let Some(topic) = env::var("RECALL_NTFY_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
        else {
            return Ok(None);
        };
        let topic = Url::parse(&topic)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.path().len() > 1)
            .ok_or(
                "RECALL_NTFY_URL must be a full ntfy topic URL, such as http://host:3007/recall",
            )?;
        let morning_hour = match env::var("RECALL_NOTIFY_MORNING_HOUR") {
            Ok(value) => value
                .parse()
                .ok()
                .filter(|hour| (4..=11).contains(hour))
                .ok_or("RECALL_NOTIFY_MORNING_HOUR must be between 4 and 11")?,
            Err(_) => 8,
        };
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Some(Self {
            client,
            topic,
            token: env::var("RECALL_NTFY_TOKEN")
                .ok()
                .filter(|value| !value.is_empty()),
            click: env::var("RECALL_PUBLIC_ORIGIN")
                .ok()
                .filter(|value| !value.is_empty()),
            zone,
            morning_hour,
        }))
    }

    pub async fn send(
        &self,
        title: &str,
        body: &str,
        tags: &str,
        priority: u8,
    ) -> Result<(), reqwest::Error> {
        let mut request = self
            .client
            .post(self.topic.clone())
            .header("Title", title)
            .header("Tags", tags)
            .header("Priority", priority.to_string())
            .body(body.to_owned());
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        if let Some(click) = &self.click {
            request = request.header("Click", click.as_str());
        }
        request.send().await?.error_for_status()?;
        Ok(())
    }

    /// Sends whatever is due now. Each message is sent at most once per period.
    pub async fn tick(&self, pool: &PgPool) -> Result<(), String> {
        let now = Utc::now();
        let local = now.with_timezone(&self.zone);
        let day = local.date_naive();
        let error = |error: recall_store::StoreError| format!("{error:?}");

        let period = day.to_string();
        if (self.morning_hour..12).contains(&local.hour())
            && !automation::was_sent(pool, "morning", &period)
                .await
                .map_err(error)?
        {
            let home = hud::snapshot(pool, day, now).await.map_err(error)?;
            let (questions, cards) = automation::waiting_for_owner(pool).await.map_err(error)?;
            let lines = morning_lines(
                home.due_reviews(),
                home.battery_day() && !home.battery_finished(),
                questions,
                cards,
            );
            if !lines.is_empty() {
                self.send("Recall today", &lines.join("\n"), "brain", 3)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            automation::mark_sent(pool, "morning", &period)
                .await
                .map_err(error)?;
        }

        let week = weekly::week_containing(day).to_string();
        if day.weekday() == Weekday::Sun
            && local.hour() >= 19
            && !automation::was_sent(pool, "weekly", &week)
                .await
                .map_err(error)?
        {
            let report = weekly::report(pool, day, self.zone.name())
                .await
                .map_err(error)?;
            let report = serde_json::to_value(report).map_err(|e| e.to_string())?;
            self.send("Recall week", &weekly_summary(&report), "calendar", 2)
                .await
                .map_err(|e| e.to_string())?;
            automation::mark_sent(pool, "weekly", &week)
                .await
                .map_err(error)?;
        }
        Ok(())
    }
}

fn plural(count: i64, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

fn morning_lines(due: usize, battery: bool, questions: i64, cards: i64) -> Vec<String> {
    let mut lines = Vec::new();
    if due > 0 {
        lines.push(format!("{} due for review", plural(due as i64, "card")));
    }
    if battery {
        lines.push("Battery day: take the attention battery".to_owned());
    }
    if cards > 0 {
        lines.push(format!("{} to approve", plural(cards, "suggested card")));
    }
    if questions > 0 {
        lines.push(format!(
            "{} with study questions to check",
            plural(questions, "session")
        ));
    }
    lines
}

fn weekly_summary(report: &Value) -> String {
    let sum = |list: &str, field: &str| -> i64 {
        report[list].as_array().map_or(0, |items| {
            items.iter().filter_map(|item| item[field].as_i64()).sum()
        })
    };
    let sources = report["sources"].as_array().map_or(0, Vec::len) as i64;
    let (due, recalled) = (sum("topics", "dueReviews"), sum("topics", "recalled"));
    let added = sum("topics", "cardsAdded");
    let (fresh, unaided) = (
        sum("goals", "freshTasks"),
        sum("goals", "freshUnaidedCompleted"),
    );
    let mut lines = vec![format!(
        "Studied {} · {} sessions",
        plural(sources, "source"),
        sum("sources", "sessions")
    )];
    if due > 0 {
        lines.push(format!(
            "Recalled {recalled} of {due} due cards ({}%) · {} added",
            recalled * 100 / due,
            added
        ));
    } else {
        lines.push(format!("No due reviews · {} added", plural(added, "card")));
    }
    lines.push(if fresh > 0 {
        format!(
            "{unaided} of {} solved unaided",
            plural(fresh, "fresh task")
        )
    } else {
        "No fresh tasks attempted".to_owned()
    });
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn morning_is_quiet_when_nothing_is_due() {
        assert!(morning_lines(0, false, 0, 0).is_empty());
        assert_eq!(
            morning_lines(1, true, 2, 3),
            [
                "1 card due for review",
                "Battery day: take the attention battery",
                "3 suggested cards to approve",
                "2 sessions with study questions to check"
            ]
        );
    }

    #[test]
    fn weekly_summary_totals_the_report() {
        let report = json!({
            "sources": [{"sessions": 3}, {"sessions": 2}],
            "topics": [{"dueReviews": 30, "recalled": 27, "cardsAdded": 4}, {"dueReviews": 10, "recalled": 6, "cardsAdded": 0}],
            "goals": [{"freshTasks": 3, "freshUnaidedCompleted": 2}]
        });
        assert_eq!(
            weekly_summary(&report),
            "Studied 2 sources · 5 sessions\nRecalled 33 of 40 due cards (82%) · 4 added\n2 of 3 fresh tasks solved unaided"
        );
    }
}
