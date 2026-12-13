use std::{env, time::Duration};

mod audit;
mod leetcode;
mod notify;
mod restore;

use recall_store::fsrs_models;
use recall_store::study_grading::{
    self, CriterionFeedback, GRADER_VERSION, GRADING_INSTRUCTIONS, GradingInput,
};
use recall_store::study_questions::{self, DRAFT_INSTRUCTIONS, Draft, Job, PROMPT_VERSION};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgPoolOptions;

#[derive(Deserialize)]
struct Drafts {
    questions: Vec<Draft>,
}

#[derive(Deserialize)]
struct Feedback {
    verdicts: Vec<CriterionFeedback>,
}

#[derive(Deserialize)]
struct ChatResult {
    done: bool,
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: String,
}

struct Ollama {
    client: Client,
    base: Url,
    model: String,
}

impl Ollama {
    fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let base = Url::parse(
            &env::var("RECALL_OLLAMA_URL").unwrap_or_else(|_| "http://192.168.0.34:11434".into()),
        )?;
        if !matches!(base.scheme(), "http" | "https")
            || base.host_str().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.path() != "/"
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err("RECALL_OLLAMA_URL must be an Ollama origin".into());
        }
        let model = env::var("RECALL_OLLAMA_MODEL")?;
        if model.trim().is_empty() {
            return Err("RECALL_OLLAMA_MODEL must name an installed Ollama model".into());
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(90))
            .build()?;
        Ok(Self {
            client,
            base,
            model,
        })
    }

    async fn generate(&self, job: &Job) -> Result<Vec<Draft>, reqwest::Error> {
        Ok(self
            .chat::<Drafts>(DRAFT_INSTRUCTIONS, job)
            .await?
            .map_or_else(Vec::new, |drafts| drafts.questions))
    }

    async fn grade(
        &self,
        input: &GradingInput,
    ) -> Result<Option<Vec<CriterionFeedback>>, reqwest::Error> {
        Ok(self
            .chat::<Feedback>(GRADING_INSTRUCTIONS, input)
            .await?
            .and_then(|feedback| study_grading::validate_feedback(input, feedback.verdicts)))
    }

    async fn chat<T: serde::de::DeserializeOwned>(
        &self,
        instructions: &str,
        data: &impl Serialize,
    ) -> Result<Option<T>, reqwest::Error> {
        let input = json!({
            "model": self.model,
            "stream": false,
            "format": "json",
            "options": {"temperature": 0, "num_predict": 2048, "num_ctx": 12288},
            "messages": [
                {"role": "system", "content": instructions},
                {"role": "user", "content": serde_json::to_string(data).expect("study data serializes")}
            ],
        });
        let mut response = self
            .client
            .post(self.base.join("/api/chat").expect("fixed Ollama path"))
            .json(&input)
            .send()
            .await?
            .error_for_status()?;
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if chunk.len() > 128 * 1024 - body.len() {
                return Ok(None);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(serde_json::from_slice::<ChatResult>(&body)
            .ok()
            .filter(|result| result.done)
            .and_then(|result| serde_json::from_str(&result.message.content).ok()))
    }
}

async fn draft_once(pool: &sqlx::PgPool, ollama: &Ollama) -> Result<bool, String> {
    let Some(job) = study_questions::claim(pool)
        .await
        .map_err(|e| format!("Claim study job: {e:?}"))?
    else {
        return Ok(false);
    };
    let reused = study_questions::reuse_checked(pool, &job)
        .await
        .map_err(|e| format!("Select checked questions: {e:?}"))?;
    if !reused {
        let result = match ollama.generate(&job).await {
            Ok(drafts) => {
                study_questions::complete(pool, &job, &ollama.model, PROMPT_VERSION, drafts)
                    .await
                    .map(drop)
            }
            Err(_) => {
                eprintln!("Ollama is unavailable. The study preparation will retry.");
                study_questions::retry(pool, &job).await
            }
        };
        result.map_err(|e| format!("Update study job: {e:?}"))?;
    }
    Ok(true)
}

async fn grade_once(pool: &sqlx::PgPool, ollama: &Ollama) -> Result<bool, String> {
    let Some(job) = study_grading::claim(pool)
        .await
        .map_err(|e| format!("Claim grading job: {e:?}"))?
    else {
        return Ok(false);
    };
    let result = match ollama.grade(&job.input).await {
        Ok(feedback) => {
            study_grading::complete(pool, &job, &ollama.model, GRADER_VERSION, feedback)
                .await
                .map(drop)
        }
        Err(_) => {
            eprintln!("Ollama is unavailable. Study grading will retry.");
            study_grading::retry(pool, &job).await
        }
    };
    result.map_err(|e| format!("Update grading job: {e:?}"))?;
    Ok(true)
}

async fn fit_once(pool: &sqlx::PgPool) -> Result<&'static str, Box<dyn std::error::Error>> {
    let Some(work) = fsrs_models::prepare(pool)
        .await
        .map_err(|e| format!("Read FSRS history: {e:?}"))?
    else {
        return Ok("not-due");
    };
    let result = tokio::task::spawn_blocking(move || work.compute())
        .await?
        .map_err(|e| format!("Fit FSRS: {e:?}"))?;
    Ok(fsrs_models::finish(pool, result)
        .await
        .map_err(|e| format!("Save FSRS fit: {e:?}"))?)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if let [flag, path] = args.as_slice() {
        if flag == "--audit" {
            return audit::run(&Ollama::from_env()?, std::path::Path::new(path)).await;
        }
    }
    if !args.is_empty()
        && args != ["--once"]
        && args != ["--fit-fsrs"]
        && args != ["--verify-restore"]
    {
        return Err(
            "Usage: recall-worker [--once | --fit-fsrs | --verify-restore | --audit PATH]".into(),
        );
    }
    let restore = restore::Config::from_env()?;
    let once = args == ["--once"];
    let pool = PgPoolOptions::new()
        .max_connections(3)
        .connect(&env::var("DATABASE_URL")?)
        .await?;
    // Starting alongside the API, the worker must not race its migrations.
    sqlx::migrate!("../../migrations").run(&pool).await?;
    if args == ["--fit-fsrs"] {
        println!("{}", fit_once(&pool).await?);
        return Ok(());
    }
    if args == ["--verify-restore"] {
        let config = restore.ok_or("Set RECALL_RESTORE_COMMAND to verify a restore")?;
        let passed = restore::run(&pool, &config).await?;
        println!("{}", if passed { "passed" } else { "failed" });
        return if passed {
            Ok(())
        } else {
            Err("restore check failed".into())
        };
    }
    let ollama = env::var_os("RECALL_OLLAMA_MODEL")
        .map(|_| Ollama::from_env())
        .transpose()?;
    let zone: chrono_tz::Tz = env::var("RECALL_HUD_TIME_ZONE")
        .unwrap_or_else(|_| "UTC".into())
        .parse()
        .map_err(|_| "RECALL_HUD_TIME_ZONE must be an IANA time zone")?;
    let ntfy = notify::Ntfy::from_env(zone)?;
    let leetcode = leetcode::LeetCode::from_env(zone)?;
    let mut next_fit = tokio::time::Instant::now();
    let mut next_notify = tokio::time::Instant::now();
    let mut next_leetcode = tokio::time::Instant::now();
    let mut alerted_cards = 0;
    loop {
        if !once && tokio::time::Instant::now() >= next_notify {
            if let Some(ntfy) = &ntfy {
                if let Err(error) = ntfy.tick(&pool).await {
                    eprintln!("Notifications: {error}");
                }
                // One alert when a new batch of suggested cards arrives, not one per card.
                if let Ok(waiting) = recall_store::card_drafts::pending_count(&pool).await {
                    if waiting >= alerted_cards + 5 || (alerted_cards == 0 && waiting > 0) {
                        let body =
                            format!("{waiting} suggested review cards are waiting for approval.");
                        if ntfy
                            .send("Recall cards ready", &body, "card_index", 2)
                            .await
                            .is_ok()
                        {
                            alerted_cards = waiting;
                        }
                    } else if waiting < alerted_cards {
                        alerted_cards = waiting;
                    }
                }
            }
            next_notify = tokio::time::Instant::now() + Duration::from_secs(300);
        }
        if !once && tokio::time::Instant::now() >= next_leetcode {
            if let Some(leetcode) = &leetcode {
                match leetcode.sync(&pool).await {
                    Ok(0) => {}
                    Ok(new) => eprintln!("LeetCode: imported {new} solves"),
                    Err(error) => eprintln!("{error}"),
                }
            }
            next_leetcode = tokio::time::Instant::now() + Duration::from_secs(3 * 3600);
        }
        if !once && tokio::time::Instant::now() >= next_fit {
            match fit_once(&pool).await {
                Ok("not-due") => {}
                Ok(outcome) => eprintln!("FSRS fit: {outcome}"),
                Err(error) => eprintln!("{error}"),
            }
            if let Some(config) = &restore {
                match restore::due(&pool).await {
                    Ok(true) => {
                        if let Err(error) = restore::run(&pool, config).await {
                            eprintln!("Restore check: {error}");
                        }
                    }
                    Ok(false) => {}
                    Err(error) => eprintln!("Restore check schedule: {error}"),
                }
            }
            next_fit = tokio::time::Instant::now() + Duration::from_secs(3600);
        }
        let (mut drafted, mut graded) = (false, false);
        if let Some(ollama) = &ollama {
            drafted = draft_once(&pool, ollama).await?;
            if once && drafted {
                return Ok(());
            }
            graded = grade_once(&pool, ollama).await?;
        }
        if once {
            return Ok(());
        }
        if !drafted && !graded {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }
}
