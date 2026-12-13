//! Imports recently accepted LeetCode solves as DSA problem sessions. Uses the public
//! recent-submissions query, so only a username is needed; repeats are skipped by the
//! DSA import's per-problem, per-day key.

use std::{env, time::Duration};

use chrono::DateTime;
use chrono_tz::Tz;
use recall_store::imports::{self, DsaImport, Solve};
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;

const ENDPOINT: &str = "https://leetcode.com/graphql";
const SOURCE: &str = "LeetCode";

pub struct LeetCode {
    client: Client,
    username: String,
    zone: Tz,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Submission {
    title: String,
    title_slug: String,
    timestamp: String,
}

impl LeetCode {
    pub fn from_env(zone: Tz) -> Result<Option<Self>, String> {
        let Some(username) = env::var("RECALL_LEETCODE_USERNAME")
            .ok()
            .filter(|value| !value.trim().is_empty())
        else {
            return Ok(None);
        };
        let username = username.trim().to_owned();
        if username.len() > 40
            || !username
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err("RECALL_LEETCODE_USERNAME must be a LeetCode username".into());
        }
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("recall-worker")
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Some(Self {
            client,
            username,
            zone,
        }))
    }

    /// Imports recent accepted solves. Returns how many were new.
    pub async fn sync(&self, pool: &PgPool) -> Result<usize, String> {
        let response: serde_json::Value = self
            .client
            .post(ENDPOINT)
            .header("Referer", "https://leetcode.com/")
            .json(&json!({
                "query": "query recent($username: String!, $limit: Int!) { recentAcSubmissionList(username: $username, limit: $limit) { title titleSlug timestamp } }",
                "variables": { "username": self.username, "limit": 20 },
            }))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| format!("LeetCode request failed: {error}"))?
            .json()
            .await
            .map_err(|error| format!("LeetCode answer unreadable: {error}"))?;
        let list = response["data"]["recentAcSubmissionList"].clone();
        if list.is_null() {
            return Err(format!(
                "LeetCode returned no submissions for {}: {}",
                self.username, response["errors"]
            ));
        }
        let submissions: Vec<Submission> = serde_json::from_value(list)
            .map_err(|error| format!("LeetCode answer unexpected: {error}"))?;
        let solves = solves(submissions, self.zone);
        if solves.is_empty() {
            return Ok(0);
        }
        let summary = imports::dsa(
            pool,
            DsaImport {
                source: SOURCE.into(),
                solves,
            },
            self.zone.name(),
        )
        .await
        .map_err(|error| format!("{error:?}"))?;
        Ok(summary.imported)
    }
}

fn solves(submissions: Vec<Submission>, zone: Tz) -> Vec<Solve> {
    submissions
        .into_iter()
        .filter_map(|submission| {
            let slug = submission.title_slug;
            let valid = !slug.is_empty()
                && slug.len() <= 120
                && slug
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
            let title = submission.title.trim();
            let seconds = submission.timestamp.parse::<i64>().ok()?;
            let day = DateTime::from_timestamp(seconds, 0)?
                .with_timezone(&zone)
                .date_naive();
            (valid && !title.is_empty() && title.chars().count() <= 200).then(|| Solve {
                problem: title.to_owned(),
                url: Some(format!("https://leetcode.com/problems/{slug}/")),
                day,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn submission(title: &str, slug: &str, timestamp: &str) -> Submission {
        Submission {
            title: title.into(),
            title_slug: slug.into(),
            timestamp: timestamp.into(),
        }
    }

    #[test]
    fn maps_submissions_to_local_days() {
        let zone: Tz = "Asia/Kolkata".parse().unwrap();
        // 2026-12-12 20:00 UTC is already 13 December in India.
        let solves = solves(
            vec![
                submission("Two Sum", "two-sum", "1797105600"),
                submission("Bad", "../../etc", "1797105600"),
                submission("No time", "no-time", "soon"),
            ],
            zone,
        );
        assert_eq!(solves.len(), 1);
        assert_eq!(solves[0].problem, "Two Sum");
        assert_eq!(
            solves[0].url.as_deref(),
            Some("https://leetcode.com/problems/two-sum/")
        );
        assert_eq!(solves[0].day.to_string(), "2026-12-13");
    }
}
