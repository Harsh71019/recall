# Recall

Recall is a single-owner learning and focus tracker. The [product plan](PLAN.md) describes the full scope. The local app records skill goals, focus blocks, work samples, study sessions, and attention trials in PostgreSQL. It schedules review cards with FSRS-6 and supports pre-registered crossover experiments, starting with breath practice vs quiet sitting. See [build status](BUILD_STATUS.md) for completed and pending items.

## Local development

Install Docker with Compose, Rust with Cargo, and Node.js 22.12+ or 24. Install the WebAssembly target before starting Vite.

```sh
rustup target add wasm32-unknown-unknown
```

From the repository root, start the database and API.

```sh
docker compose up -d
RECALL_DEV_BYPASS=true DATABASE_URL=postgres://recall:recall_dev@127.0.0.1:55432/recall cargo run -p recall-api
```

In another terminal, start the web app.

```sh
npm --prefix web ci
npm --prefix web run dev
```

Open http://127.0.0.1:5173. Vite proxies API calls to Axum at 127.0.0.1:8080. The API applies embedded migrations on startup. The Postgres volume persists between restarts. The explicit development bypass accepts loopback hosts and origins. Use this mode for local development only. The Compose credentials are for this local development instance.

## Passkey sign-in

Use `RECALL_PUBLIC_ORIGIN` with the exact browser origin, such as `https://recall.example.com` for a deployed instance. The API stays on loopback and expects the web server to forward `/api/` on the same HTTPS origin. Omit `RECALL_DEV_BYPASS` in passkey mode.

For a private account on this Mac, use `http://localhost:5173` and open that exact URL. Generate a one-time owner enrollment token with `openssl rand -hex 32` and put it in `RECALL_ENROLL_TOKEN` when starting the API. Enter it in Recall to register the first passkey. Remove the environment variable after enrollment. Once signed in, use **Account → Add backup passkey** to enroll another authenticator. Store the backup separately from your primary passkey.

Passkey registration and sign-in use short-lived, one-time server challenges. PostgreSQL stores credential public data and session token hashes. The browser session expires after seven days. A previously signed-in browser can open cached reviews offline until that expiry. Sign-out syncs queued ratings first and removes the cached deck. Resolve conflicts in Reviews before signing out.

## Layout

- `web/` contains the React and Vite client and vendored React Bits PillNav, Stepper, SpotlightCard, ShinyText, and CountUp components.
- `crates/api/` contains Axum routing, request validation, and startup.
- `crates/store/` contains SQLx queries and transaction boundaries.
- `crates/scheduler/` contains the shared FSRS-6 scheduling logic.
- `crates/wasm/` builds the browser scheduler from that same Rust code.
- `crates/metrics/` contains validated-input scoring for Go/No-Go and digit span.
- `crates/stats/` contains practice-curve fits, baseline summaries, split-half estimates, and calendar-week block bootstraps.
- `migrations/` contains the Postgres schema.

Verify a change with `cargo fmt --all -- --check`, `cargo check --workspace --locked`, `npm --prefix web run build`, and `npm --prefix web run test:scheduler`.


## Offline reviews

The production build installs a service worker for the application shell and scheduler. For a local production preview, run `npm --prefix web run build` and `npm --prefix web run preview` from the repository root with the API running. Open Reviews while online once to prepare this browser. Recall stores the next 30 days of cards, up to 1,000, in IndexedDB. Ratings are stored with their review timestamp and synced after reconnecting. If the card changed on another device, Recall keeps the rejected rating visible in a conflict notice.

The development server supports the local scheduler and queue. Use the production preview to test reloading the app with the network disabled. The offline store includes card prompts and answers on the browser profile you use.

In **Reviews → Topic review settings**, set a retention target from 70% to 99%. An empty field uses 90%. The target applies the next time you rate a card. Assign the same family name to related topics and enable interleaving to alternate their due cards within that family. Topics without a family or with interleaving disabled keep their original queue positions.

An offline rating uses the topic settings cached on that device. Recall records the settings revision and target on the review event so replay produces the same due date if you change the topic settings elsewhere while offline.

The Rust worker checks for an FSRS fit at startup and once per hour. Run `cargo run --locked -p recall-worker -- --fit-fsrs` for a one-time eligibility check. The first fit requires 400 eligible due reviews. Monthly fits require 1,000. Recall trains on the earlier reviews and evaluates on the latest 20%, keeping reviews with the same timestamp together. A candidate must beat the default weights and the active weights on the same holdout log loss.

**Reviews → FSRS calibration** shows the sample sizes, holdout scores and observed-versus-predicted recall. On activation, Recall rebuilds memory from the review history and keeps existing due dates. A rating from an older offline deck uses that deck’s weights when it syncs. The live worker can run FSRS fitting without an Ollama model configured.


## Daily context and Apple Health

Open **Daily context** to record sleep, wake time, exercise, meditation, caffeine, and notes. Imported estimates are shown alongside your entries. A manual value takes precedence. Leaving a manual field blank allows any imported estimate to be used. Attention assessments save the sleep, wake time, and caffeine selection from the start of the test.

In **Daily context → Apple Health integration**, create a token for your automation. Configure it to send a JSON `POST` to `/api/v1/ingest/apple-health` with `Authorization: Bearer <token>`. Use Recall's private HTTPS address when sending from your phone. The token grants import access only.

- For Health Auto Export, enable **Summarize Data**, group health metrics by **Days**, and export JSON. Recall supports Sleep Analysis, Apple Exercise Time, Mindful Minutes, Resting Heart Rate, Heart Rate Variability, and the separate Workouts payload. An Apple Watch can be selected as the source in the export app. [REST setup](https://help.healthyapps.dev/en/health-auto-export/automations/rest-api/) · [Metrics format](https://help.healthyapps.dev/en/health-auto-export/export-format/health-metrics/) · [Workout format](https://help.healthyapps.dev/en/health-auto-export/export-format/workouts/)
- A Shortcut or Home Assistant automation can send a daily summary. Use the device's calendar date and explicit timezone offsets. Omit quantities when their values are unknown.

```json
{
  "days": [{
    "date": "2026-12-12",
    "observedAt": "2026-12-12T08:00:00+05:30",
    "sleepMinutes": 435,
    "wakeAt": "2026-12-12T07:10:00+05:30",
    "exerciseMinutes": 30,
    "mindfulMinutes": 5
  }]
}
```

Optional fields include `inBedMinutes`, `remMinutes`, `coreMinutes`, `deepMinutes`, `awakeMinutes`, `restingHeartRateBpm`, and `hrvSdnnMs`. Workouts use the Health Auto Export fields `id`, `name`, `start`, `end`, and `duration` in seconds. Recall stores the supported numeric and timestamp fields and basic workout details. Unsupported payload fields, including workout routes, are discarded.


## Attention trends

Use **Trends** to choose a protocol, device, refresh-rate tier, and metric. Observed points stay visible while Recall collects enough data for a fitted practice curve. Sessions logged with under six hours of sleep or fewer than 20 minutes since waking are kept in history but excluded from fitting. When a plateau is confirmed, the first 14 eligible sessions after it form the descriptive baseline.

Weekly means weight tested days equally and require at least four days in a calendar week. The baseline band is the baseline mean plus or minus one standard deviation. It describes variability in recorded sessions. Exploratory residual slopes use Theil–Sen estimation and resample calendar weeks for an interval. The plateau cutoff uses a robust residual-noise estimate until separate measurement-error validation is available.

After a regular baseline exists, select **Stable reference session** before comparable attention tests. Use the same device and refresh rate, a known caffeine state, at least six hours of logged sleep, and the 30–90 minute window after your recorded wake time. Recall keeps the reference sessions out of the regular trend sample and uses the first eligible result each day for each caffeine condition. **Trends → Personal repeatability and weekly interval checks** shows daily score spread after 14 reference days and consecutive-day difference spread after 10 consecutive-day pairs. Those spreads include day-to-day changes in performance.

The first 24 calendar weeks form the training period for adjacent-week differences, with at least four scored days per week and 16 training pairs. Recall checks the candidate range against later, non-overlapping week pairs. It shows the interval after at least 20 held-out pairs with at least 95% observed coverage and an approximate upper bound of 15% on the fraction outside the range. The uncertainty check resamples adjacent held-out pairs as blocks and uses a Wilson bound as a floor on uncertainty for sparse misses. It applies to differences between consecutive reference-week averages. [Reliable change and the error of a difference](https://doi.org/10.1017/S1754470X22000484)

**Yesterday’s learning and today’s score** uses the first valid assessment on each day after baseline, for the selected protocol, device, refresh tier and metric. It needs 84 paired days with recorded learning minutes the previous calendar day and saved sleep, caffeine, local test time and exercise. Daily context’s **Learning minutes** can record the full daily total or an explicit zero. Without a manual value, Recall uses timed study-session logs, then completed focus time from work samples. It groups timestamped learning logs using `RECALL_ANALYSIS_TIME_ZONE`, which inherits the HUD zone and defaults to `Asia/Kolkata`.

Recall removes the practice curve from scores and a linear calendar trend from learning minutes. The model adjusts for calendar time and the recorded test covariates. It shows a 95% interval from resampling calendar weeks and reports a Newey–West standard error using calendar-day lags. Read the result as a personal association. [Newey–West and missing observations](https://www.federalreserve.gov/pubs/ifdp/2012/1060/IFDP1060.htm)


## Daily attention battery

Open **Attention → Daily battery** to confirm your caffeine context once and take PVT-B, Go/No-Go, and digit span in order. Save each completed assessment to continue. Progress survives a reload and is linked to the same browser device. The current tab can also restore a finished capture whose save was interrupted. A stopped assessment can be saved as an interrupted attempt for later review, then retried. Ending an incomplete run keeps its saved results. Use the separate **Vigilance** tab for the 10-minute reference test.


## Meditation and weekly work samples

Open **Meditation** to run a breath-practice timer and log the elapsed time. The timer survives a reload. Recall uses timed minutes in Daily context when neither a manual value nor an Apple Health mindful-time estimate is available.

In **Practice**, add a scoring rubric to the current skill goal before starting a focus block. Each block keeps its rubric version even if the goal’s rubric changes. Save the first answer and optional confidence, then score the criteria in **Work samples**. The **Weekly unaided samples** view shows fresh unaided attempts and their rubric versions over the current week and the previous three weeks.

## Study question preparation

In **Study log**, attach a source excerpt, checked problem statement, or learner notes. Later sessions with the same source, activity and section can reuse that material. Saving or attaching material queues preparation in PostgreSQL. An existing bookmark can receive its material later.

Drafting and grading run outside the API, in one of two ways.

**Scheduled agent (recommended).** Create a token under **Study log → Study question agent**. Then schedule a Claude task with the prompt in [deployment/study-agent/PROMPT.md](deployment/study-agent/PROMPT.md). The agent works through the `/api/v1/agent/study/*` endpoints:

- it claims a job with a 15-minute lease;
- it receives the same instructions and input the Ollama worker used;
- it posts its JSON answer back.

Recall applies the same checks to the answer. Anchors and quotes must be verbatim. An answer that fails is refused with the reason, and the lease is kept so the agent can correct it. The token can only read the queued passages and answers and submit results. The API listens on localhost, so a cloud-hosted task needs a public HTTPS route through your reverse proxy or a Tailscale funnel.

**Ollama worker.** Start the API first so it applies the database migrations. Set `RECALL_OLLAMA_MODEL` and `RECALL_OLLAMA_URL`, then run `cargo run --locked -p recall-worker` with the same `DATABASE_URL`. The worker retries queued work when the host is unavailable. Pass `-- --once` to process at most one job. [Ollama chat API](https://docs.ollama.com/api/chat)

Recall looks for checked questions before generating drafts. Recall verifies quoted anchors against the saved material and filters duplicate prompts. In the session, use **Preview drafts and answer keys** to check the source support and rubrics before approval. Previewing counts as prior exposure for that application question. Practice saves the first recall answer before opening the application prompt and asks about prior exposure before reveal. The answer key becomes visible when the corresponding answer is committed.

Saving an explanation also queues rubric feedback. The worker uses the frozen rubric, passage and first answer, and verifies quoted evidence against the saved answer. **Review rubric yourself** is available even while a grade is queued. Disputing an assessment puts it back in the awaiting-review count. Regrading adds a revision and keeps the original answer and feedback. Model feedback remains provisional. An attempt leaves the awaiting-review count after an undisputed owner review resolves every criterion. Recall calculates FSRS and retention from review events.

Run `cargo run --locked -p recall-worker -- --audit /path/to/held-out-grades.json` with the Ollama environment above to report criterion agreement, false passes, false failures and abstentions by domain and question type. Use [grading-example.json](audit/grading-example.json) as a format example. Its agent-authored practice labels are for exercising the command. A human-reviewed holdout kept out of prompt development is required for measuring live grading accuracy.

## Automations

These cut down time spent in the app. All are optional.

- **Suggested cards.** Each distinct study passage queues a card job for the study agent
  (`/api/v1/agent/study/cards/*`, same token and lease rules as drafts and grades). The agent
  returns up to 8 basic or cloze cards, each anchored to a verbatim passage quote. They appear
  under **Reviews → Suggested cards**, where Keep, Edit or Skip takes one tap. Kept cards are due
  immediately.
- **Battery days.** The daily battery is planned only on chosen weekdays (default Mon, Tue, Thu,
  Sat). Change them under **Attention → Daily battery**. Rest days skip the nudge; the battery
  can still be taken. The display feed reports `batteryDay`.
- **Notifications.** With `RECALL_NTFY_URL` set, the worker posts to ntfy: a morning message from
  `RECALL_NOTIFY_MORNING_HOUR` (default 8) listing due cards, the battery on battery days,
  suggested cards and study questions to check, but only if something is waiting; a Sunday
  summary after 19:00; and an alert when new suggested cards arrive. Each is sent once per day or
  week, using `RECALL_HUD_TIME_ZONE`.
- **LeetCode import.** With `RECALL_LEETCODE_USERNAME` set, the worker imports your recent
  accepted solves every 3 hours through the DSA import, under the source "LeetCode". It reads
  LeetCode's public recent-submissions list (the last 20), so no login is stored; solves older
  than that must come in through the file import.

## Homelab display feed

In **Practice → Homelab display integration**, create a HUD read token. `GET /api/v1/stats/hud` accepts it as a bearer credential and returns due reviews, reviewed cards with FSRS recall estimates below 80%, and guided battery progress for the current day. Set `RECALL_HUD_TIME_ZONE` to the owner’s IANA time zone if it differs from `Asia/Kolkata`.

The [`deployment/hud`](deployment/hud) poller is intended for the Proxmox display host. It writes a versioned snapshot to `/run/homelab-display-control/recall.json` on each successful fetch. The included service expects the script at `/usr/local/lib/homelab-display/poll_recall.py`, `RECALL_HUD_URL` in `/etc/default/recall-hud` set to the private HTTPS feed URL, and the token in the root-readable `/etc/homelab-display/recall.token` credential file with mode `0600`. Install the units in `/etc/systemd/system` and enable `recall-hud.timer` after confirming the display service user can write the runtime directory. A display consumer should check `generatedAt` before presenting a retained snapshot as current.

## Imports

**Learn → Import** accepts an Anki `.apkg` export (legacy or current collection format). Cards keep their deck as their topic, and their review history is replayed through FSRS, so due dates continue from where Anki left off. Media is not imported and images become `[image]`. Importing the same deck again skips cards that are already in Recall. The same page imports past DSA solves, either from a `progress.json` keyed by LeetCode slug with a `lastReviewed` date or from a CSV with `problem`, `date` and optional `url` columns. Each solve becomes a problem session that counts as coverage only.

To make image occlusion cards, choose **Image occlusion** under **Reviews → Add a card**. Pick a PNG, JPEG or WebP image, drag across each region to hide, and name each region. Every region becomes its own card. The offline deck stores the images, so these cards also review offline.

## Restore verification

`recall-worker` checks a restore of the latest backup once a month, and retries a day after a failed or interrupted check. It runs `RECALL_RESTORE_COMMAND` to restore into a scratch database at `RECALL_RESTORE_DATABASE_URL`. It then compares the copy with the live database:

- every migration in the copy must be applied identically in live;
- in each append-only table (cards, review events, images, attempts, study sessions and assessments), rows written more than `RECALL_RESTORE_MAX_LAG_HOURS` ago (default 26) must hash identically in both databases.

After that it runs `RECALL_RESTORE_CLEANUP_COMMAND` and records the result in `restore_check`. When `RECALL_HA_WEBHOOK_URL` is set, failures are posted to that Home Assistant webhook as JSON with `title` and `message` fields.

`deployment/backup/restore-scratch.sh` and `cleanup-scratch.sh` restore pgBackRest into a scratch cluster on port 55433 with WAL archiving off. Run them on a host that can read the repository. To run a check now:

```sh
RECALL_RESTORE_COMMAND=deployment/backup/restore-scratch.sh \
RECALL_RESTORE_CLEANUP_COMMAND=deployment/backup/cleanup-scratch.sh \
RECALL_RESTORE_DATABASE_URL=postgres://recall:...@127.0.0.1:55433/recall \
cargo run -p recall-worker -- --verify-restore
```

## Production deployment

The repository builds three images from one `Dockerfile`: `api`, `worker`, and `web`. The `web` image is nginx; it serves the PWA and proxies `/api`. `compose.prod.yaml` runs them with PostgreSQL 17. Both the API and the worker apply migrations at startup.

```sh
cp .env.example .env   # set POSTGRES_PASSWORD, RECALL_PUBLIC_ORIGIN, RECALL_ENROLL_TOKEN
docker compose -f compose.prod.yaml --env-file .env up -d --build
```

Point an NPMplus proxy host for the `RECALL_PUBLIC_ORIGIN` domain at `RECALL_HTTP_BIND:RECALL_HTTP_PORT` (default `127.0.0.1:8913`). Turn on SSL and allow 210 MB request bodies. Passkeys only work on that exact HTTPS origin. Open it, enter the enrollment token and create the owner passkey. Then clear `RECALL_ENROLL_TOKEN` and run `up -d` again. In Coolify, create a Docker Compose resource from this repository with `compose.prod.yaml` and the same variables.

A cloud-scheduled study agent needs a public HTTPS route to the API, for example through a Tailscale Funnel. Keep that route limited to `/api/v1/agent/` if you can, so everything else stays Tailscale-only.
