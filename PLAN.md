# Recall: an evidence-based learning and cognition tracker

Working name: **Recall**. Self-hosted on the Proxmox homelab. Single owner, built to production standards.

**Stack:** Rust (Axum + Tokio + SQLx) · PostgreSQL 17 · React 19 + TypeScript + React Bits · FSRS-6 via `fsrs-rs` (native + WASM offline engine) · Docker via Coolify on Proxmox · Async local LLM via LAN Ollama.

**Design rule:** every feature and metric in this plan states the evidence behind it, the effect size or reliability where it is known, and an evidence label. Where the evidence is weak, the app says so on screen.

| Label | Meaning |
|---|---|
| **Strong** | Large meta-analyses or big benchmarks, consistent effects |
| **Moderate** | Meta-analytic support with real limits (moderators, populations, bias) |
| **Weak / contested** | Small, inconsistent, biased or not shown against active controls |
| **Unvalidated** | Our own heuristic. Useful for you, not backed by research |

References in [brackets] point to section 14. Practice durations and minimum sample counts are product defaults unless a source establishes the specific threshold.

---

## Start here — a four-week personal practice

Choose one ability you want to use outside Recall. For example, “Given an unfamiliar coding problem, I can recognise when a sliding window applies and explain why moving the left boundary is safe.” Keep the goal for four weeks. The schedule below is an adjustable starting routine. Its exact durations and combined effect are **unvalidated**.

| When | What to do | What to record |
|---|---|---|
| Before a study block | Sit comfortably for five minutes. Feel one natural breath at a time. When you notice attention elsewhere, gently return to the next breath. On a distracting workday, use the same move to return to the next line of code. If practice feels distressing, stop. | Minutes and whether the practice felt helpful, neutral or unpleasant. Counting distractions can reward overlooking them. |
| During the block | Choose one concrete output. Try the problem or explanation from memory, check against a worked answer, correct one error and turn that error into a review prompt. Revisit it when FSRS schedules it. | Output attempted, hints used, first answer and correction. |
| Once a week | Try a previously unseen problem of similar difficulty without notes. Before checking, predict whether your solution will pass. Use the same rubric each week, e.g. correct result, explanation of the invariant, and time complexity, one point each. | Rubric score out of three, confidence and the missed criterion. Report individual attempts while the sample is small. |
| Week four | Look back at your work samples and delayed reviews. Choose one adjustment for the next month based on the errors that recur. | One example of something you can now do unaided and one skill that still needs practice. |

**Why these priorities.** Spacing has direct evidence on later learning. Across 22 classroom reports, distributed practice improved performance by a standardised mean difference of 0.54 (95% CI 0.31–0.77). That supports revisiting material. Your weekly unseen problem checks how far the learning carries into your own work. [Mawson & Kang, 2025](https://pubmed.ncbi.nlm.nih.gov/40564553/)

**What meditation can contribute.** One review found no overall advantage over active comparison programs. A larger review found a small average advantage for sustained-attention accuracy (g = 0.21, 95% CI 0.10–0.33). These estimates concern structured programs across varied participants. The five-minute routine is a manageable way to practise noticing and returning. Its effect on your work is an open question. [Whitfield et al.](https://pubmed.ncbi.nlm.nih.gov/34350544/) · [111-trial review](https://pmc.ncbi.nlm.nih.gov/articles/PMC10902202/) · [NCCIH practice guidance](https://www.nccih.nih.gov/health/meditation-and-mindfulness-effectiveness-and-safety)

**Protect time for sleep and movement.** Most adults need at least seven hours of sleep nightly. Adult activity guidance calls for at least 150 minutes of moderate activity per week or an equivalent amount of vigorous activity, plus strengthening on two days. Work up from your current activity level. Use these as health targets. Section 4 describes the narrower evidence about cognitive outcomes. [CDC sleep guidance](https://www.cdc.gov/heart-disease/about/sleep-and-heart-health.html) · [CDC physical activity guidance](https://www.cdc.gov/physical-activity-basics/guidelines/adults.html)

### How to tell whether your practice is paying off

Start with a work sample before the first practice session. Save the prompt, your unaided answer and the rubric you used. Each week, use a fresh task from the same skill family at roughly the same difficulty. Score the first answer before looking at feedback. Record any hints separately. Keep the original answers so you can revisit a scoring decision.

| Question at the weekly review | Evidence to compare | What you can reasonably conclude |
|---|---|---|
| Can I do something I previously struggled with? | Compare the baseline and latest work samples criterion by criterion. Include the task and an excerpt from each answer. | Name the specific improvement, such as explaining when a sliding window can safely shrink. Try it again on another fresh task to see whether it repeats. |
| Does it stick after a delay? | Record the elapsed time and unaided outcome when revisiting a previously learned item. Compare reviews at similar delays and show successes alongside total attempts. | Describe recall for the material sampled. Recalling a familiar answer and applying the idea to a fresh problem answer different questions. |
| Is attention practice carrying into my work? | Before a study block, write down one intended output. Afterwards record whether you completed it and, if distracted, how you resumed. Review examples alongside meditation sessions. | Minutes practised describe adherence. Completed outputs and accounts of returning to task describe everyday behaviour. Whether meditation contributed remains an open question (§5.3). |

At the four-week review, write one sentence grounded in your own work: “On the first task I needed a hint to ___; on the last two comparable tasks I independently ___.” If the results vary, record where the skill still breaks down. Keep missed weeks visible as missing observations. The rubric and four-week cadence are personal tracking choices. The spacing evidence above supports testing delayed recall; it does not validate this rubric as a general cognitive measure.

## 1. What the app measures, and what it refuses to claim

| Question | What the app does | Evidence |
|---|---|---|
| How much of what I learn do I keep? | Logs every recall attempt and models forgetting per item with FSRS | **Strong** [1, 2, 11, 12] |
| Is my brain sharper or duller than my normal? | Repeated validated attention and working-memory tasks, compared with your own baseline, with practice effects modelled out | **Moderate**: tasks are validated; single-day scores are noisy [14, 16, 17, 18] |
| Does learning a lot make me sharper in general? | Within-person time-series analysis of learning effort vs daily scores, with controls | **Weak / contested**: broad transfer is not supported [20, 21, 22] |
| What's my IQ? | Not measured. No IQ number anywhere | Home RT and span tasks are not IQ tests |
| Is my attention span shrinking ("brain rot")? | Sustained-attention tasks (PVT, go/no-go) as the closest valid proxy; screen-heavy days logged as a personal variable | Proxy is **Moderate** [14, 16]; habitual media-multitasking links to task-based attention are **Weak / contested** (r ≈ 0.13 across 118 assessments, shrinking after bias adjustment, vs r ≈ 0.20 for self-report [33]) |

---

## 2. The science of retention, and how each finding becomes a feature

### 2.1 Learning techniques ranked by evidence

| Technique | Evidence | Effect size | Feature in Recall |
|---|---|---|---|
| **Retrieval practice** (testing yourself) | **Strong**. 272 effects, 15,427 people [4]. Rated high utility [3] | g = 0.51 vs restudying; g = 0.93 vs no activity. Benefit holds with or without feedback (g 0.60 vs 0.63). Largest at 1 to 6 day retention intervals (g = 0.82) [4] | Every item is a recall test. No "read the card" mode. Answer is hidden until you commit |
| **Spacing** (distributed practice) | **Strong**. 839 assessments, 317 experiments [1]. Rated high utility [3] | Best gap grows as the retention goal grows. As a share of the retention interval it shrinks: about 20 to 40% for a 1-week goal, about 5 to 10% for a 1-year goal (n > 1,350) [2] | FSRS schedules each item at the point its predicted recall drops to your target |
| **Generation** (produce, don't read) | **Strong**. 86 studies, 445 effects [5] | d = 0.40 overall; d = 0.64 at retention intervals over 1 day; cued recall d = 0.55 > free recall d = 0.32 [5] | `code`, `free_recall` and `cloze` items make you produce the answer before reveal |
| **Interleaving** (mix related topics) | **Moderate**. 238 effects, 59 studies [6] | g = 0.42 overall. Strongest for visual categories (g = 0.67), small for maths (g = 0.34), **harmful for word lists** (g = −0.39) [6] | Review queue interleaves within a topic family (e.g. DSA patterns, system-design trade-offs). Pure fact/vocabulary decks stay blocked. Togglable per topic |
| **Elaborative interrogation / self-explanation** | **Moderate** (rated moderate utility) [3] | Not pooled in [3] | Optional "Why is this true?" prompt on items; `free_recall` asks you to explain, not list |
| **Rereading, highlighting, summarising** | Rated **low** utility [3] | n/a | Reading time is logged as effort, but never counted as retention. The app nudges you to turn reading into items |

### 2.2 Sleep and memory

| Finding | Effect | Evidence | Feature |
|---|---|---|---|
| Sleep deprivation **before** learning hurts encoding | g = 0.62 (55 effects, 927 people) [7] | **Strong** | Morning context log asks sleep hours. New-item sessions after under 6 hours of sleep get a soft warning |
| Sleep deprivation **after** learning hurts retention | g = 0.28, falls to g = 0.17 after publication-bias correction; most studies had about 14% power [7] | **Moderate**: real but smaller and less certain | Sleep is a covariate in retention analysis; label shows the uncertainty |

### 2.3 The scheduler: FSRS

FSRS models each item with three variables, based on the DSR model introduced by Ye, Su & Cao [8, 13]:

- **Stability (S):** time for predicted recall to fall from 100% to 90%. By definition R = 90% when t = S. Successful reviews never reduce S, and S grows more when you recall something you were close to forgetting [13].
- **Difficulty (D):** 1 to 10. The FSRS author calls it a "crude heuristic" [13]. We store it but don't build user-facing claims on it.
- **Retrievability (R):** predicted probability of recall now. FSRS-6 uses a power-law forgetting curve with a trainable decay parameter [13].

**How accurate is it?** On 349.9 million reviews from 9,999 Anki collections [11, 12]:

| Model | Log loss ↓ | RMSE (bins) ↓ | AUC ↑ |
|---|---|---|---|
| FSRS-6, optimised | 0.346 | 0.065 | 0.703 |
| FSRS-5 | 0.356 | 0.074 | 0.701 |
| FSRS-4.5 | 0.363 | 0.076 | 0.689 |
| HLR (Duolingo's model) | 0.469 | 0.128 | 0.637 |

FSRS-6 beat Anki's SM-2-based default on log loss in 99.6% of collections, though SM-2 was never designed to output probabilities [12]. Personal optimisation beat default parameters in 84.3% of collections [12].

**Interpretation.** Benchmark calibration describes pooled historical reviews. Show topic-level R as a forecast and compare it with this owner's later observed pass rates, including counts. An aggregate benchmark cannot establish accuracy for a new owner's specific topic.

**Implementation:**
- `fsrs-rs` (crate `fsrs`) for scheduling and the optimiser, natively in Rust. Modern `fsrs-rs` uses scalar/SIMD kernels and analytic gradients without a heavy deep-learning tensor runtime, so the pure 21-parameter FSRS-6 (`w0`–`w20`, including trainable decay `w20` and same-day review weights `w17`–`w19`) scheduling math also compiles cleanly to **WebAssembly** for exact offline PWA parity.
- Optimiser eligibility check starts at **400 due reviews** (the `fsrs` pretrain/fit floor), moving to monthly full refits (`compute_parameters_from_card_prefixes`) at **1,000+ reviews**. Candidate parameters are evaluated on a chronological time-series holdout split and go live **only** if held-out log loss beats both the defaults and the currently active parameter set. Card states are then rebuilt deterministically from `review_event`.
- Desired retention default `0.90` for core skills (DSA, system design), overridable per top-level topic (e.g. `0.85` for broad book reading, since `0.90` roughly doubles steady-state review workload relative to `0.85`).
- Every review stores `fsrs_version` and `params_id`.

### 2.4 Retention metrics the app computes

| Metric | Definition | Why it's valid |
|---|---|---|
| **True retention** | Pass rate on reviews that were due, per topic | Direct observed outcome |
| **Predicted knowledge** | Mean R across a topic's items now | Uses FSRS's calibrated probability [12] |
| **Calibration on your data** | Your own log loss and RMSE(bins), monthly | Same metrics as the public benchmark [11], so you can compare |
| **Stability growth** | Median S per topic over time | How durable the knowledge is becoming |
| **Fading items** | R below 0.80 | Early warning, labelled as rough per item |
| **Workload forecast** | Due reviews per day, next 30 days | Deterministic from the schedule |

---

## 3. Measuring cognition validly

### 3.1 What the research says about the tasks

| Task | Evidence | Reliability / sensitivity | Decision |
|---|---|---|---|
| **Psychomotor Vigilance Test (PVT)** | Standard alertness and sleep-loss measure [14] | Most sensitive metrics: response speed (mean `1/RT`) and lapses. Effect sizes up to 1.21 (partial sleep loss) and about 1.9 (total sleep loss). Mean and median RT were the **least** sensitive [14] | **Core.** Primary outcomes: mean `1/RT` and lapses. False start: response under 100 ms or with no stimulus [14] |
| PVT duration & protocol (`10-min` vs `3-min PVT-B`) | 10-min version (`2–10 s` ISI, `≥ 500 ms` lapses) recommended [14]. A 3-min brief version (**PVT-B**) requires shortening ISI to **`1–4 s`** and lowering the lapse threshold to **`≥ 355 ms`** to preserve trial count and sensitivity [27]; even then, 3-min PVT-B showed inadequate convergent validity as a direct 1:1 substitute for 10-min PVT (most correlations under 0.70) [15] | Sensitivity to sleep loss preserved when parameterized as PVT-B (`1–4 s` ISI, `355 ms` lapses) [27], but constructs diverge across recovery [15] | Weekly **10-min PVT** (`2–10 s` ISI, `500 ms` lapses) as the reference measure. Daily **3-min PVT-B** (`1–4 s` ISI, `355 ms` lapses) tracked on a strictly separate longitudinal axis, never pooled with 10-min scores |
| **Go/No-Go (SART-style)** | Test-retest ICC: commission errors 0.76 in two studies; go RT 0.63 to 0.74 [16] | Among the most reliable measures studied [16] | **Core.** Fixed-pace rapid presentation with rare no-go trials (~11–15% no-go) so prepotent motor response builds and commission errors avoid floor effects. Primary: commission errors. Secondary: go RT and RT CV |
| **Digit span** (forward and backward) | Showed little or no practice effect over repeated testing [18] | | **Core** for working memory. Two trials per span length, pseudo-random digits disallowing simple runs/repeats; scored by both max span and total correct trials |
| Stroop / flanker **difference scores** | RT costs ICC 0.40 to 0.66, lower than the raw RTs they come from (0.62 to 0.77). This is the "reliability paradox" [16] | Weak for tracking an individual | Not in the composite. If added later, track raw congruent and incongruent RT, not the cost |
| Stop-signal (SSRT) | ICC 0.36 to 0.49 [16] | Unreliable | **Excluded** |
| **n-back** | Split-half reliability 0.26 to 0.86 depending on variant; weak and inconsistent correlations with other working-memory tasks [17] | Mixed | **Optional**, outside the composite. Shown separately with its own reliability score |

### 3.2 Three measurement problems, and how the app handles each

**1. Practice effects.** Repeated testing improved scores in 17 of 25 tests, d = 0.36 to 1.19, with the biggest jump between sessions 1 and 2 and a plateau around 3 months when testing every 3 weeks [18]. Meta-analyses of cognitive ability and working-memory retesting confirm that gains concentrate across the first 3 to 4 administrations (e.g. `g = 0.28` on first WMC retest, stabilizing after administration 4) [30, 31]. With daily testing the curve compresses in calendar time, and unconstrained 3-parameter nonlinear fits on noisy `n = 1` data can fail to converge or misread an exhausted Day 1 as a large "learning gain".

App response:
- Fit a **constrained, Huber-robust** practice curve per metric: `score = a + b · (1 − exp(−session_number / τ))`, enforcing improvement-direction sign (`b ≥ 0`) and bounded time-constant `τ ∈ [2, 40]` sessions (falling back to log-linear `a + b · ln(session)` when `n < 15` or profile likelihood for `τ` is flat).
- Exclude or partial out acute sleep-deprived sessions (`< 6 h` sleep) and severe sleep-inertia sessions (`< 20 min` post-wake) from the curve-anchor fit so a rough early morning does not depress `a`.
- Detect the plateau when the fitted curve's predicted gain over the last 10 valid sessions falls below `0.25 × SEM`.
- Build the baseline only from post-plateau sessions. Before that, the dashboard says "Learning the test: not a measure of change yet".
- Later trends are computed on residuals from the fitted curve, so a "you got sharper" claim never comes from simply getting used to the test.

**2. Day-to-day noise.** Brief ambulatory tests averaged over multi-day "measurement bursts" reached between-person reliability of 0.97 or higher, whereas **within-person reliability of single occasions was only 0.41 to 0.53** [19]. Averaging 4 to 7 brief daily sessions recovers reliability comparable to a long laboratory session.

App response:
- Daily points are drawn faint. The headline line is the weekly burst mean (requiring ≥ 4 valid sessions in that 7-day window) or 7-session rolling mean.
- Label baseline spread as descriptive (see 3.3).
- Show valid trial counts, misses, false starts and interruptions per session. Estimate split-half correlations across repeated sessions with odd/even or stratified trial halves and Spearman-Brown correction. One pair of half-scores cannot yield a correlation.

**3. Device, browser chronometry and biological state.** Hardware benchmarks show web browsers overestimate raw RTs by a device/OS-specific constant offset (~25 to 80 ms) while achieving modest trial-to-trial jitter (~2 to 10 ms SD) when stimuli align to `requestAnimationFrame`, though uncontrolled background load, `< 100 ms` visual flashes or mobile power-saving modes degrade precision and can create bimodal latency shifts [28, 29]. Separately, **sleep inertia** impairs PVT vigilance most severely in the first **15 to 30 minutes** after waking (longer after sleep restriction) [32].

App response:
- Every session stores `device_id`, `measured_hz` and `frame_jitter_ms`. Baselines, bands and trends are strictly per device **and** refresh-rate tier (catching a laptop or phone dropping from `120 Hz` to `60 Hz` battery-saver mode, which shifts frame quantization by ~8.3 ms on the same `device_id`).
- Pre-test frame warmup: measure 60 `requestAnimationFrame` intervals over ~1 second before Trial 1 and monitor dropped frames during the battery. Flag or invalidate sessions with refresh-rate throttling or high frame jitter.
- Timing: record stimulus onset from the `requestAnimationFrame` callback timestamp of the painted frame, and response onset from `event.timeStamp` on `pointerdown`/`keydown` (both sharing the browser's monotonic `DOMHighResTimeStamp` origin, avoiding main-thread JS callback queue delay). Enforce `touch-action: manipulation` on mobile targets.
- Sessions are invalidated if the tab loses visibility mid-test (Page Visibility API), loses fullscreen/focus, or shows implausible RTs.
- Biological timing & zero-typing morning context: target window is **30 to 90 minutes post-wake** (past acute sleep inertia [32], standardized relative to caffeine). **Apple Watch** (via an automated iOS Wake-Up Shortcut or Health Auto Export `POST /api/v1/ingest/apple-health`) automatically populates Total Sleep Time, exact `wake_at`, yesterday's workouts (`exercise_min`, `exercise_kind`), and `meditation_min`. Against inpatient polysomnography, Apple Watch detects general sleep vs wake with `≥ 95%` sensitivity, whereas 4-stage sleep architecture (Deep/REM/Core) shows systematic stage bias (underestimating Deep and wake-after-sleep-onset, overestimating Light/Core) [35] — so Recall uses **Total Sleep Time** and **wake timestamp** in models, stores stage minutes and overnight RHR/HRV (`SDNN`) as exploratory only, and refuses to invent a proprietary "Readiness Score". Before starting the laptop battery, you only confirm caffeine (`none` vs `before_test`) and hit Spacebar.

### 3.3 Deciding whether a change is real: reliable change

Using the Jacobson-Truax approach [23]:

- Standard error of measurement: `SEM = SD × √(1 − r)`
- Standard error of a difference: `S_diff = √2 × SEM`
- Reliable change: `RC = (x₂ − x₁) / S_diff`. |RC| > 1.96 means the change is unlikely (p < .05) to be noise [23].

The formula above is background for two individual scores. For this owner, estimate variation across comparable sessions and account for serial dependence when comparing window means. Trial consistency alone cannot estimate between-day error. Use descriptive raw trends until simulations on held-out stable periods establish interval coverage and false-alert frequency.

### 3.4 Weekly cognition summary

Report each task in its own units, with valid session counts, device, protocol version and practice history. Keep separate histories for the three-minute and ten-minute PVT. Show a missing week as missing. Defer the Sharpness index and automated decline flags pending validation. A mixed score could hide improvement on one task and deterioration on another.

---

## 4. What actually improves cognition: the evidence

The app treats these as **levers you can log and test on yourself**, each with its honest evidence label.

| Lever | Evidence | Effect size | In the app |
|---|---|---|---|
| **Retrieval practice + spacing** | **Strong** for the material practised [1, 2, 4] | g = 0.51 vs restudy [4] | The core loop |
| **Sleep** | **Strong** for learning new material [7] | Deprivation before learning g = 0.62 [7] | Logged daily; a covariate in every model |
| **Regular exercise** | **Moderate**. 36 studies, adults over 50 [9] | g = 0.29 overall; 45 to 60 min sessions at moderate intensity or more; aerobic, resistance, multicomponent and tai chi all significant [9]. Evidence in younger adults is less direct | Exercise minutes and type logged; personal experiment template |
| **A single exercise bout** | **Weak**. 79 studies [10] | g ≈ 0.10, during, immediately after, or delayed [10] | Logged as context; effect expected to be small |
| **Mindfulness practice** | **Weak / contested** | 45 studies: g = 0.15 overall; working memory g = 0.23; **not better than active controls** [24]. 111 RCTs: g = 0.19 to 0.39 vs active controls, mainly sustained attention and WM accuracy, no effect on episodic memory, stronger in clinical samples [25] | Meditation minutes logged; outcome watched on PVT and go/no-go |
| **Brain-training games / WM training** | **Weak** for anything beyond the trained task | Trained tasks improve, near transfer is limited, far transfer has little support [20]. WM training in older adults: near transfer g = 0.27, far transfer g ≈ 0 against active controls [21] | Not offered as a feature. The daily battery is measurement only, and the app says practice gains on it are not general sharpness |
| **Structured reasoning / speed training** | **Moderate** for the trained abilities, long term | ACTIVE trial (n = 2,832): at 10 years, 73.6% of reasoning-trained vs 61.7% of controls at or above baseline in reasoning; 70.7% vs 48.8% for speed. Memory training: no lasting difference. Everyday function improved only by self-report [22] | Context only: domain practice works for that domain |

**What this means for the "learning more makes me sharper" question:** the best evidence says gains are mostly specific to what you practise [20, 21, 22]. The app will test the general question on your data, but expect the honest answer to be "small or none", with sleep and exercise as the more likely drivers.

---

## 5. Statistical methods

### 5.1 Minimum data before anything is shown

| Output | Minimum | Reason |
|---|---|---|
| Topic retention % | 30 due reviews in that topic, shown with a 95% Wilson interval | At 90% observed retention, 30 reviews gives a 95% interval of about 74% to 97%; 100 reviews narrows it to about 83% to 94% |
| FSRS personal parameters | 400 due reviews for initial fit check; 1,000+ reviews for monthly refits, gated on chronological holdout log-loss gain | Optimised params beat defaults in 84.3% of collections [12], not all; small logs overfit 21 weights |
| Brain-test baseline | Post-plateau, at least 14 valid sessions per device | Practice effects largest early [18]; single sessions are noisy [19] |
| Brain trend / slope | 28 valid post-baseline sessions | Enough points for a slope with a usable CI |
| Automated change flags | Deferred | Requires demonstrated false-alert control on stable periods |
| Learning vs sharpness | 84 paired days to start exploratory analysis, CI always shown | About 85 independent observations are needed to detect r = 0.3 with 80% power; daily data are autocorrelated, so effective n is lower |

Every chart below its minimum shows "Collecting data: N of M".

### 5.2 Noise bands and trends

- Bands: your descriptive baseline spread until window-level uncertainty passes validation (3.3).
- Trends: robust linear fit (Theil-Sen) on practice-curve residuals, with a bootstrap CI. Use time blocks to preserve serial dependence and show the estimated slope as exploratory.

### 5.3 Within-person analysis (n = 1 time series)

Correlating two series from one person is easy to get wrong. Pooling repeated measures as if independent can produce spurious or even reversed associations [26].

For one person over time, the app:
1. **Detrends** both series first (practice curve on scores, long-term trend on learning effort), so "both went up over the months" doesn't look like a link.
2. Fits a **regression with covariates**: `score_t ~ learning_effort_{t−1} + sleep_t + caffeine_t + time_of_day_t + exercise_t`, with **AR(1) errors** or Newey-West standard errors to handle day-to-day autocorrelation.
3. Reports the effect with a 95% CI from a **block bootstrap** (weekly blocks).
4. Tests a **lag** (yesterday's learning → today's score), because same-day correlation can run either way.
5. States in the UI: "Association on your data, controlling for X. Not proof of cause."

**Structured N-of-1 experiments (CENT-aligned).** Observational regressions are supplemented by optional single-person randomized crossover trials modeled on the **CENT 2015** N-of-1 reporting standard [34]:
- **Pre-registration in DB:** Fix `primary_metric`, block pair count (`target_pairs`), phase length, and `washout_days` *before* Phase 1 starts so stopping early on a lucky streak cannot inflate false positives.
- **Counterbalanced randomization & washout:** Randomize condition order within each pair (`AB` or `BA`). For levers with physiological carryover (e.g. afternoon caffeine, vigorous exercise), exclude the first `washout_days` of each phase analytically.
- **Exact randomization inference:** Compute p-values and CIs via an exact permutation test over the `2^k` physically possible block assignments (paired with AR(1) / block-bootstrap effect estimates), which remains valid without normal-theory i.i.d. assumptions.

**First optional personal experiment.** Ask whether five minutes of breath practice immediately before study helps you finish a preselected task compared with five minutes of quiet sitting. Before assigning the condition, choose comparable tasks and define completion. Randomise the order within each pair of study days (e.g. `k = 12` pre-registered pairs = 24 study days), log assignment, completion, time-to-resumption after distraction and skipped days. Report completion counts per condition, paired differences and exact randomization uncertainty. Small samples, unblinded expectancy and missed sessions limit interpretation. This tests the immediate behavioral effect of the pre-study routine; skills acquired across weeks can persist into either condition.

If the app ever goes multi-user, cross-person associations use repeated-measures correlation [26], never pooled Pearson.

### 5.4 Implementation

Statistics live in the pure Rust crates `metrics` and `stats`:
- `statrs` for distributions (Wilson intervals, normal and t quantiles)
- Own implementations of Spearman-Brown, SEM/RC, Theil-Sen, block bootstrap, permutation tests, AR(1)/Newey-West regression (`nalgebra` for linear algebra)
- Every function covered by golden tests against values computed in R or Python once, checked into the repo

---

## 6. Architecture

### 6.1 Why Rust for the backend

- Fastest practical option: native code, no GC pauses, an Axum service idles at a few MB of RAM, which suits the homelab laptop.
- `fsrs-rs` is FSRS's reference implementation and includes the optimiser, so scheduling and fitting stay in one language.
- SQLx checks every SQL query against the real schema at compile time.
- Strong types protect the data the statistics depend on (grades, durations, units).

Trade-off: for one user, Postgres and the network dominate latency, so Go would feel similar and is quicker to write. Rust wins on memory, native FSRS optimiser and long-term correctness.

### 6.2 Shape

```
                    ┌────────────────────────────────────────────────────┐
  Phone / laptop ──►│  Web PWA (React 19, React Bits, TanStack, IndexedDB)│
                    │  + recall-wasm (FSRS-6 offline scheduling parity)  │
                    └─────────────────────────┬──────────────────────────┘
                                              │ HTTPS (LAN / Tailscale) · OpenAPI-typed
                    ┌─────────────────────────▼──────────────────────────┐
                    │  recall-api (Rust · Axum · Tokio)                  │
                    │  auth · items · reviews · scheduler · hud summary  │
                    │  tests · stats · experiments · HA context webhook  │
                    └──────────┬─────────────────────────┬───────────────┘
                               │ SQLx                    │ job table + LISTEN/NOTIFY
                    ┌──────────▼───────────┐  ┌──────────▼──────────────────────────┐
                    │ PostgreSQL 17 (NVMe) │◄─│ recall-worker (Rust)                │
                    │ append-only events   │  │ constrained practice fits · RC ·    │
                    └──────────┬───────────┘  │ FSRS-6 optimiser · pgBackRest verify│
                               │              │ opportunistic LLM jobs ─────────┐   │
                         pgBackRest           └─────────────────────────────────┼───┘
                                                                                ▼
                                              ┌─────────────────────────────────────┐
                                              │ LAN Gaming PC (192.168.0.34:11434)  │
                                              │ Ollama (async; drains when awake)   │
                                              └─────────────────────────────────────┘
```

### 6.3 Cargo workspace

```
recall/
├── crates/
│   ├── domain/       # types, grades, units, errors (no I/O, WASM-safe)
│   ├── scheduler/    # FSRS-6 scheduling & state rebuild (WASM-safe) + optimiser feature
│   ├── wasm/         # wasm-bindgen bridge for offline PWA review scheduling
│   ├── metrics/      # 1/RT, 355/500ms lapses, commission errors, span, split-half, SEM, RC
│   ├── stats/        # Wilson CI, Huber curve fit, Theil-Sen, bootstrap, AR(1), CENT permutation
│   ├── store/        # SQLx repositories, migrations
│   ├── api/          # Axum routers, auth, HA/HUD endpoints, OpenAPI (utoipa)
│   ├── worker/       # jobs, cron, optimiser, opportunistic Ollama client, backup checks
│   └── cli/          # import/export, rebuild states, recompute metrics
├── web/
├── migrations/
├── deploy/
└── PLAN.md
```

Key crates: `axum`, `tokio`, `tower-http`, `sqlx`, `fsrs`, `wasm-bindgen`, `utoipa`, `webauthn-rs`, `tower-sessions`, `statrs`, `nalgebra`, `tracing`, `opentelemetry`, `sentry` (to GlitchTip), `metrics-exporter-prometheus`, `thiserror`, `anyhow`.

### 6.4 Frontend

- **React 19 + Vite + TypeScript**, installed as an offline-capable **PWA** backed by **IndexedDB** for queued `review_event` writes and **recall-wasm** so intra-session `Again` cards reschedule identically offline and online.
- **React Bits** (reactbits.dev) for the visual layer: animated counters, text effects, backgrounds, transitions. Copied in via the shadcn or jsrepo CLI so you own the code.
- **shadcn/ui + Tailwind** as the base design system.
- **TanStack Router** and **TanStack Query**; typed client generated from the OpenAPI spec.
- **Charts:** Apache ECharts (bands, heatmaps, scatter with CI ribbons).
- **Hard rule:** test screens use **zero animation, zero React Bits, and zero background polling**. Animation work on the main thread adds timing jitter. Tests are code-split, static, full-screen components using `requestAnimationFrame` paint timestamps, `event.timeStamp` input capture, `touch-action: manipulation`, and pre-test `measured_hz` frame-cadence checks.
- Respect `prefers-reduced-motion`.

### 6.5 Security

Passkeys (WebAuthn) only; `HttpOnly`, `Secure`, `SameSite=Strict` session cookies; rate limits; scoped hashed API tokens for scripts and the homelab HUD; non-superuser DB role for the app.

---

## 7. Data model (PostgreSQL)

```sql
-- Identity
app_user, webauthn_cred, session, device(id, user_id, name, user_agent, input_kind)

-- Knowledge
topic        (id, user_id, path LTREE UNIQUE, name,
              interleave BOOL DEFAULT true, desired_retention REAL) -- NULL inherits user default (0.90)
item         (id UUID, user_id, topic_id, kind item_kind,      -- basic|cloze|free_recall|code|diagram|typed
              front, back, why_prompt, reference_md, source,
              suspended BOOL, created_at, updated_at, search TSVECTOR)
item_tag, asset

-- Scheduling
card_state   (item_id PK, stability, difficulty, phase, last_review_at, due_at,
              reps, lapses, params_id, fsrs_version)
review_event (id BIGSERIAL, item_id, reviewed_at, grade SMALLINT, duration_ms,
              r_predicted, s_before, d_before, s_after, d_after,
              elapsed_days, scheduled_days, params_id, fsrs_version,
              client_id UUID UNIQUE)                         -- append-only
fsrs_params  (id, weights REAL[], desired_retention, fitted_at,
              review_count, log_loss_train, log_loss_holdout, rmse_bins, active BOOL)

-- Practice
learning_source (id, kind, title, edition_or_url)     -- book or problem collection
item_origin (item_id, study_session_id)
skill_goal (id, topic_id, description, rubric, started_at)
practice_attempt (id, goal_id, study_session_id, attempted_at, kind, prompt, output,
                  familiarity, assistance, confidence, rubric_snapshot, rubric_scores, correction)

-- Effort, levers and wearable telemetry
study_session  (id, topic_id, source_id, locator, started_at, minutes, kind)    -- reading|course|building|review
lever_log      (date, sleep_hours, sleep_quality, wake_at, exercise_min, exercise_kind,
                meditation_min, caffeine_mg, screen_heavy BOOL,
                source TEXT DEFAULT 'manual', confirmed BOOL DEFAULT true, note) -- manual|apple_watch|home_assistant
wearable_daily (date PK, source TEXT, total_sleep_min, in_bed_min, wake_at,
                rem_min, core_min, deep_min, awake_min,                         -- stages stored as noisy/exploratory [35]
                resting_hr_bpm REAL, hrv_sdnn_ms REAL, workout_min INT,
                mindful_min INT, raw_payload JSONB, synced_at TIMESTAMPTZ)

-- Cognition
test_session  (id UUID, device_id, started_at, battery_version, kind,           -- quick_3m|full_10m
               measured_hz REAL, frame_jitter_ms REAL, hz_tier SMALLINT,        -- e.g. 60 vs 120
               caffeine_state TEXT, minutes_since_wake SMALLINT,                -- none|before_test
               visibility_lost_count SMALLINT DEFAULT 0, valid BOOL, invalid_reason)
test_trial    (session_id, test_kind, seq, stimulus_at_ms, response_at_ms,
               correct BOOL, payload JSONB)                                     -- append-only, raw
test_metric   (session_id, test_kind, metric, value, split_half_r)
practice_fit  (device_id, hz_tier, test_kind, metric, model_kind,               -- exp_bounded|log_linear
               a, b, tau, plateau_session, excluded_low_sleep INT, fitted_at)
baseline      (device_id, hz_tier, test_kind, metric, mean, sd, reliability, n, from_session, to_session)
change_flag   (id, device_id, hz_tier, metric, window_start, window_end, rc, direction, context_diff JSONB)

-- Experiments
experiment    (id, lever, primary_metric, design, target_pairs SMALLINT,
               phase_length_days SMALLINT, washout_days SMALLINT DEFAULT 0,
               started_at, status)                                              -- pre-registered stopping rule
experiment_phase (experiment_id, pair_no, phase_no, condition, start_date, end_date)

-- Derived and infra
mv_topic_retention, mv_weekly_brain, job, audit_log
```

Rules: `review_event` and `test_trial` are append-only; every metric, fit and baseline can be recomputed from them by the CLI when a formula changes.

---

## 8. Tracking DSA and book learning

**What you enter after studying.** Choose the source and record where you stopped. Recall prepares questions from the material available for that session (§8.2). For a book, the locator can be a section heading in your edition. For DSA, paste the problem link and record whether you solved it independently, used a hint, read the solution, or left it unfinished. A reading-only session takes just a bookmark and an optional duration. The learner can start the prepared questions immediately or leave them for review.

| Stage | DSA example · sliding windows | Book example · *Designing Data-Intensive Applications*, replication |
|---|---|---|
| Today's work | Attempt “longest substring without repeated characters.” Save the first approach and whether you saw a hint before it worked. Link the attempt to the sliding-window goal. | Bookmark the section on replication lag. Close the book and explain how a successful profile update could be followed by a read showing the old value. Save the first explanation, then check it against the text. |
| Delayed recall | At the scheduled review, trace the window through **abba**. Explain why the left boundary must never move backward. Save the grade and elapsed days. | At the scheduled review, explain from memory what read-your-writes guarantees and give one way to provide it. Compare with the reference after answering. |
| Application | On a later day, attempt a fresh problem such as the longest segment containing at most two distinct values. Hide the pattern tag before the attempt. Score selection of the approach, a correct implementation, and an explanation of the invariant. | Work through a fresh design case. A user changes an address, then switches devices and sees stale data. Sketch the write and read paths, propose how the second device could see the write, and name a cost. Grade those three criteria against a saved rubric with room for alternative designs. |
| Next action | If the trace is correct but the new implementation fails, queue another implementation task targeting the failed case. | If the guarantee is clear but the design assumes both requests use the same device, keep the explanation and practise how the system would carry or recover the required version. |

**What the weekly report says.** For each topic show sources covered, delayed recall outcomes and independent application attempts. Example with fictional data: “Sliding windows — 3 problems attempted, 4 of 5 due prompts recalled, 1 of 2 fresh problems solved unaided. Both implementations passed the examples; the second failed on an empty input.” For a book: “Replication — read through replication lag, recalled 2 of 3 due prompts, explained the stale read unaided, needed a hint to design the cross-device guarantee.” Link each statement to its attempt or review. Show counts immediately, apply §5.1 before displaying retention percentages, and mark untested concepts as awaiting a first check. A section bookmark alone supports a coverage claim.

**Scoring rules.** Preserve the initial answer and assistance level before feedback. A retry of a known problem counts as repeated practice. Only a first encounter with a fresh task counts toward independent application, and an attempt that required a hint stays in its denominator. Let the learner mark prior exposure elsewhere. Imported solves with unknown assistance or familiarity appear in coverage until there is a scored attempt. Recall proposes a criterion-by-criterion assessment of explanations and design trade-offs. The learner can confirm or correct it after seeing the evidence. Showing each criterion keeps a correct implementation with a weak explanation visible.

**Research basis.** A meta-analysis found an average transfer benefit from practice testing versus re-exposure (d = 0.40, 95% CI 0.31–0.50), with substantial variation by task. That supports asking a fresh application question and observing performance directly. Research on introductory programming also found relationships among tracing, explaining, and writing code. These findings motivate the choice of tasks. The DSA and book rubrics above are personal tracking instruments with unvalidated thresholds. [Pan & Rickard, 2018](https://pubmed.ncbi.nlm.nih.gov/29733621/) · [Lopez et al., 2008](https://opus.lib.uts.edu.au/handle/10453/10806)

### 8.1 Getting items in

| Phase | Method |
|---|---|
| 1A | Keyboard-first quick-add; Markdown bulk import (`Q:`/`A:`, `{{cloze}}`) |
| 1A | `free_recall` items with Markdown reference and diagram, for architecture and system-design patterns |
| 1B | Local question generation from a matched problem or selected section via async Ollama worker, with answer keys, source checks and rubric feedback (§8.2) |
| 2 | DSA tracker import (problems become `code` items); Anki `.apkg` import |
| 3 | Image occlusion for diagrams |

Item quality rules shown in the editor, based on section 2: one idea per card; prefer cued recall and production over recognition [4, 5]; add a "why" prompt for concepts [3].

### 8.2 Who writes the questions and checks the answers?

**Finishing a session triggers asynchronous question preparation.** Saving a study session always succeeds immediately (`< 50 ms`) without waiting on an LLM. `recall-worker` first looks for an existing checked question for that source and learning goal. If it needs a new one, it queues an `llm_draft` job targeting **Ollama on the LAN Gaming PC (`192.168.0.34:11434`)**. When the Gaming PC is awake, drafts arrive within seconds; when it is asleep, jobs remain queued and drain opportunistically the next time `binary_sensor.gaming_pc` / port `11434` comes online (with an optional scheduled batch Wake-on-LAN hook, off by default). A useful default is one short recall question for the next session and one unseen application question held for later. Keep the application prompt, topic hint and both answer keys hidden until their respective attempts. The learner's job is to answer. Writing a card manually is always available and never blocked by the worker.

| Finished activity | Material the worker can use | Question delivery |
|---|---|---|
| DSA problem | Match the URL or problem ID to a local collection containing the specification, constraints and checked examples. Use the learner's saved error or hinted step to select what to revisit. Treat their code as an attempt, even when it passed the examples. | Select a trace with a verified output or ask about the invariant behind the missed step. For application, prefer a different checked problem with a compatible difficulty and constraints. Record prior exposure before revealing its pattern. |
| DDIA section | Use the edition and section locator to retrieve the relevant passage from a locally supplied copy, excerpt or notes. Preserve the paragraph locator and label notes as learner-authored. When only a bookmark is available, offer to attach the passage or a few notes and keep the reading session saved. | Extract one checkable claim, then draft a closed-book explanation prompt. Draft a fresh scenario with explicit assumptions that requires using the claim. Fix the key, acceptable alternatives and criteria before presenting the question. |

**Which drafts enter the queue.** Store the intended skill, exact prompt, source anchors, key and grading method together. Check that cited text exists, that it supports each required concept, that the prompt supplies the facts needed to answer, and that it does not reveal the answer. For generated traces, calculate the expected output independently. Drop duplicate prompts or recycle them explicitly as repeat practice. If checks disagree, use an existing checked item or mark the draft for revision. Agreement between two model calls alone is weak evidence of correctness. A textbook question-generation study found that models could produce the requested question type while giving a wrong answer. [Analysis of LLMs for educational question classification and generation](https://www.sciencedirect.com/science/article/pii/S2666920X24001012)

**How checking works after submission**

| Answer | Check | Feedback the learner receives |
|---|---|---|
| Numeric result or DSA trace | Compare each requested value with the verified key, normalising harmless formatting. State indexing and tie rules in the prompt. | For “Give the zero-based left boundary after each character of `abba` in the longest unique suffix,” the key is `[0,0,2,2]`. An answer ending in `1` gets feedback on the final step: moving back includes both b’s. |
| Code | Run the submission against versioned examples and hidden boundary cases in an isolated, resource-limited runner. For small inputs compare with a trusted brute-force implementation. If no checked suite exists, offer a trace or explanation question instead. | Report cases passed and one failing input with expected and actual output. Score reasoning about complexity separately. Expanded tests in EvalPlus exposed defects missed by original benchmark tests. [Liu et al., NeurIPS 2023](https://proceedings.neurips.cc/paper_files/paper/2023/hash/43e9d647ccd3e4b7b5baab53f0368686-Abstract.html) |
| Explanation or design | Give a separate grading call the frozen rubric, supporting passage, prompt and committed answer. For each criterion return met, missing, contradicted or uncertain, plus a short quotation from the answer when applicable. Accept equivalent wording and any design satisfying the stated assumptions. | For “Why can a successful profile edit appear stale, and how could the service avoid that on the next read?”, “the replica is behind” earns the lag criterion. Ask which read path would guarantee visibility of the write. Reading from the leader under the stated single-leader assumptions is one acceptable answer. Show the passage after submission. |

**Effect on progress.** Save the first response, hints, question version, test-suite or rubric version, grader version, provisional verdict and any owner correction. A runner error or ambiguous rubric leaves the attempt unscored. Let the learner dispute a grade or flag a flawed question, preserving the original attempt for regrading. For a scheduled item, show the evidence before the learner confirms an FSRS rating. Record fresh application tasks in the skill history. Keep provisional and disputed outcomes out of retention and independent-success counts, and show how many await resolution.

**How we will evaluate the local model.** Exact scores from GPT-4o matched human graders on 55% of quiz cases in one undergraduate computational linguistics study, despite strong score correlation. Recall's own grading accuracy is unknown. Before relying on it, reserve a human-labelled set of DSA and DDIA questions and answers outside prompt development. Include paraphrases, plausible misconceptions, alternate designs, partly correct responses and insufficient source material. Audit generated questions for answerability and source support. Report criterion-level exact agreement, false passes, false failures and abstentions separately for each answer type, with counts. Repeat on model or prompt changes. Use advisory feedback for types with unresolved errors. [Byun, Rajwal & Choi](https://arxiv.org/abs/2511.10819)

---

## 9. Screens

1. **Home:** due reviews (animated counter), today's battery, current skill goal and latest unaided work sample, predicted knowledge by topic, fading items.
2. **Review:** card, reveal, grade 1 to 4, optional why-prompt, response time captured.
3. **Battery:** quick daily (3-min PVT, go/no-go, digit span) or weekly full (10-min PVT added). Context log first.
4. **Retention:** per-topic retention with Wilson intervals, stability growth, calibration vs benchmark, forecast.
5. **Cognition:** each metric with practice curve, plateau marker, baseline, band, valid trial counts and measurement quality.
6. **Levers & experiments:** sleep, exercise, meditation, caffeine; within-person models with CIs; n-of-1 experiment setup and results.
7. **Evidence:** every metric's definition, reliability, effect size and citation, in-app.

---

## 10. Deployment on Proxmox (`192.168.0.10`)

Aligned directly with the existing Proxmox homelab topology so zero redundant management planes are introduced:

- **Application stack:** Docker Compose (`recall-api` + `recall-worker` + static PWA + isolated code-runner container in Phase 1B) deployed via **Coolify (`VM 105`)** (or dedicated LXC alongside `CT 102` `apps`). Multi-stage Rust builds (`cargo-chef` + `wasm-pack` + distroless runtime, idling under ~30 MB RAM).
- **PostgreSQL 17:** Dedicated NVMe-backed Postgres instance (isolated DB/role + ZFS/LVM snapshots), keeping `review_event` and `test_trial` on fast local storage.
- **LAN & remote access:** Reverse-proxied on LAN via **NPMplus + AdGuard Home (`CT 104`, `192.168.0.12`)** for clean HTTPS (`WebAuthn` requires a secure context); external mobile/laptop access over **Tailscale** (zero public ingress ports opened).
- **Apple Watch + Home Assistant bridge (`VM 106`, `192.168.0.162`):** Scoped bearer-token endpoint `POST /api/v1/ingest/apple-health` receives automatic morning Apple Health syncs (via a native iOS "Wake-Up Alarm Stopped" Shortcut or Health Auto Export over LAN/Tailscale, or forwarded from HA) to auto-fill Total Sleep Time, exact `wake_at`, workouts, mindful minutes, RHR, and HRV (`SDNN`). HA also exposes `binary_sensor.gaming_pc` before dispatching Ollama jobs.
- **LAN Gaming PC (`192.168.0.34:11434`):** Runs Ollama on the RTX GPU for §8.2 question drafting and explanation rubric grading. Strictly asynchronous; optional batch WOL (`button.wake_gaming_pc`) + Sleep-On-LAN (`:7760/sleep`) support for weekly batch runs.
- **Homelab HUD tie-in (`192.168.0.10:8911`):** Scoped read-only bearer token endpoint `/api/v1/stats/hud` feeding due reviews, today's battery status, and fading-item count to `/usr/local/lib/homelab-display/` runtime JSON (strictly leaving Screen 1 `proxmox` untouched).
- **Backups:** `pgBackRest` (weekly full, daily differential, continuous WAL archiving) to secondary storage + off-box encrypted copy, Proxmox `vzdump`, and a **monthly automated restore-and-checksum job** inside `recall-worker` that alerts via HA on failure.
- **CI/CD & observability:** GitHub Actions (`cargo fmt`, `clippy`, `nextest`, `wasm-pack test`, `sqlx prepare --check`, Vitest, Playwright against Postgres, GHCR push, Coolify webhook); `tracing` JSON logs viewable in **Dozzle (`CT 100:8888`)**, host health in **Beszel (`CT 100:8090`)**, Prometheus `/metrics`, and GlitchTip error tracking.

---

## 11. Testing

| Layer | Approach |
|---|---|
| `metrics`, `stats` | Golden tests against R/Python reference values; property tests (`proptest`): R in `[0,1]`, intervals non-negative, RC sign symmetric, bootstrap endpoints ordered, bounded `τ ∈ [2,40]` convergence under synthetic Day-1 sleep-loss outliers |
| `scheduler`, `wasm` | Parity tests against upstream `fsrs-rs` vectors; WASM offline scheduler == native Rust server scheduler bit-for-bit; rebuild-from-log equals incremental `card_state` |
| Timing | Playwright test with synthetic responder at known delays + simulated `120 Hz → 60 Hz` frame throttling to verify `measured_hz` tiering and `event.timeStamp` capture |
| `store` | `testcontainers` Postgres |
| API, web | Axum router tests; Vitest; Playwright flows including offline review sync |

---

## 12. Build phases

Splitting Phase 1 into **1A** and **1B** gets the append-only longitudinal clock running in ~2 weeks instead of gating daily data collection behind the LLM grader and sandboxed code runner.

**Phase 1A: Start the longitudinal clock (core loop & valid raw capture)**
Cargo + Vite workspace, Postgres 17 schema, Coolify + NPMplus + Tailscale deploy, `pgBackRest` backups, WebAuthn passkeys; keyboard-first items (`basic`, `cloze`, `free_recall`) + Markdown import; FSRS-6 reviews (`fsrs-rs` native + `recall-wasm` offline queue with `client_id` sync); daily quick battery (**3-min PVT-B** at `1–4 s` ISI / `355 ms` lapses, SART Go/No-Go, Digit Span) with pre-test `measured_hz` warmup, `event.timeStamp` capture, visibility invalidation, and Apple Watch / HA auto-filled `lever_log` (`/api/v1/ingest/apple-health`); constrained Huber practice-curve tracker ("Learning the test" state); per-topic retention with 95% Wilson CIs; React Bits home screen.

**Phase 1B: Study workflow, async Ollama & homelab HUD**
Study session logging (`learning_source`, `skill_goal`, meditation timer, weekly unaided work-sample rubric); opportunistic async `recall-worker` integration with Gaming PC Ollama (`192.168.0.34:11434`) for §8.2 question preparation and rubric grading; reserved human-labelled DSA/DDIA grading audit set; isolated resource-limited code runner for checked DSA suites; `/api/v1/stats/hud` feed for the Proxmox portable display.

**Phase 2: Real statistics & FSRS personalisation**
Post-plateau device+Hz baselines, odd/even split-half reliability, burst-mean uncertainty validation; weekly **10-min PVT** (`2–10 s` ISI, `500 ms` lapses) on its separate reference axis; FSRS-6 optimiser (400-review initial check, 1,000-review monthly refits with chronological holdout gate) and calibration chart (log loss + RMSE(bins)); per-topic interleaving and `desired_retention` controls; within-person AR(1)/Newey-West regression with weekly block bootstrap; in-app Evidence screen.

**Phase 3: CENT-grade N-of-1 experiments & ecosystem depth**
Pre-registered N-of-1 crossover designer (counterbalanced `AB/BA` pairs, washout windows, exact randomization inference) starting with the §5.3 pre-study breath experiment; optional n-back (outside composite); image occlusion; DSA history and Anki `.apkg` imports; weekly synthesis report; automated monthly `pgBackRest` restore verification job.

---

## 13. Defaults locked in (and remaining personal choices)

| Decision | Recommended default | Why / when to change |
|---|---|---|
| 1. Desired retention | **`0.90`** default; **`0.85`** override on broad reading topics | `0.90` suits high-value DSA invariants and core systems concepts; `0.85` cuts review volume ~40–50% on lower-stakes breadth |
| 2. Primary baseline device | **Laptop (physical keyboard, fixed refresh tier)**; phone used for flashcard reviews anywhere | Physical keyswitches (`keydown` on Space) give lower motor jitter than capacitive touchscreens [28, 29]. Phone test runs are still allowed, tracked in their own `(device_id, hz_tier)` bucket so they never pollute the laptop baseline |
| 3. Daily battery window | **`30–90 min` after waking**, standardized before first caffeine (or logged `caffeine_state`) | Clears the severe 15–30 min post-wake sleep-inertia trough [32] while avoiding evening circadian drift |
| 4. PVT cadence | **Daily 3-min PVT-B** (`1–4 s` ISI, `355 ms` lapses) + **Sunday 10-min PVT** (`2–10 s` ISI, `500 ms` lapses) | Preserves daily adherence without violating Antler et al.'s non-equivalence finding [15, 27] |
| 5. First N-of-1 experiment | **Paired pre-study 5-min breath vs 5-min quiet sitting** (`k = 12` pairs, task-completion primary endpoint) | Tests immediate behavioral adherence/resumption without needing 84 days of cognitive baseline first (§5.3) |
| 6. Outside access | **Tailscale** (+ LAN NPMplus/AdGuard HTTPS) | Single owner, zero public attack surface, already running across Proxmox LXCs |

---

## 14. References

All of these were read for this plan (abstract, full text or results page).

**Retention and learning**
1. Cepeda, N. J., Pashler, H., Vul, E., Wixted, J. T., & Rohrer, D. (2006). Distributed practice in verbal recall tasks: A review and quantitative synthesis. *Psychological Bulletin, 132*(3), 354–380. doi:10.1037/0033-2909.132.3.354
2. Cepeda, N. J., Vul, E., Rohrer, D., Wixted, J. T., & Pashler, H. (2008). Spacing effects in learning: A temporal ridgeline of optimal retention. *Psychological Science, 19*(11), 1095–1102. doi:10.1111/j.1467-9280.2008.02209.x
3. Dunlosky, J., Rawson, K. A., Marsh, E. J., Nathan, M. J., & Willingham, D. T. (2013). Improving students' learning with effective learning techniques. *Psychological Science in the Public Interest, 14*(1), 4–58.
4. Adesope, O. O., Trevisan, D. A., & Sundararajan, N. (2017). Rethinking the use of tests: A meta-analysis of practice testing. *Review of Educational Research, 87*(3), 659–701. doi:10.3102/0034654316689306
5. Bertsch, S., Pesta, B. J., Wiscott, R., & McDaniel, M. A. (2007). The generation effect: A meta-analytic review. *Memory & Cognition, 35*(2), 201–210.
6. Brunmair, M., & Richter, T. (2019). Similarity matters: A meta-analysis of interleaved learning and its moderators. *Psychological Bulletin, 145*(11), 1029–1052. doi:10.1037/bul0000209
7. Newbury, C. R., Crowley, R., Rastle, K., & Tamminen, J. (2021). Sleep deprivation and memory: Meta-analytic reviews of studies on sleep deprivation before and after learning. *Psychological Bulletin, 147*(11), 1215–1240. doi:10.1037/bul0000348

**Spaced-repetition models**
8. Ye, J., Su, J., & Cao, Y. (2022). A stochastic shortest path algorithm for optimizing spaced repetition scheduling. *Proceedings of KDD '22*, 4381–4390. doi:10.1145/3534678.3539081
11. open-spaced-repetition. *srs-benchmark* (results tables: 9,999 collections, 349.9M evaluation reviews). GitHub.
12. Expertium. *Benchmark of Spaced Repetition Algorithms*. expertium.github.io/Benchmark.html
13. Expertium. *Technical explanation of FSRS*. expertium.github.io/Algorithm.html

**Measuring cognition**
14. Basner, M., & Dinges, D. F. (2011). Maximizing sensitivity of the psychomotor vigilance test (PVT) to sleep loss. *Sleep, 34*(5), 581–591. doi:10.1093/sleep/34.5.581
15. Antler, C. A., Yamazaki, E. M., Casale, C. E., Brieva, T. E., & Goel, N. (2022). The 3-minute psychomotor vigilance test demonstrates inadequate convergent validity relative to the 10-minute PVT across sleep loss and recovery. *Frontiers in Neuroscience, 16*, 815697. doi:10.3389/fnins.2022.815697
16. Hedge, C., Powell, G., & Sumner, P. (2018). The reliability paradox: Why robust cognitive tasks do not produce reliable individual differences. *Behavior Research Methods, 50*, 1166–1186. doi:10.3758/s13428-017-0935-1
17. Jaeggi, S. M., Buschkuehl, M., Perrig, W. J., & Meier, B. (2010). The concurrent validity of the N-back task as a working memory measure. *Memory, 18*(4), 394–412. doi:10.1080/09658211003702171
18. Bartels, C., Wegrzyn, M., Wiedl, A., Ackermann, V., & Ehrenreich, H. (2010). Practice effects in healthy adults: A longitudinal study on frequent repetitive cognitive testing. *BMC Neuroscience, 11*, 118. doi:10.1186/1471-2202-11-118
19. Sliwinski, M. J., et al. (2018). Reliability and validity of ambulatory cognitive assessments. *Assessment, 25*(1), 14–30. doi:10.1177/1073191116643164
27. Basner, M., Mollicone, D., & Dinges, D. F. (2011). Validity and sensitivity of a brief psychomotor vigilance test (PVT-B) to total and partial sleep deprivation. *Acta Astronautica, 69*(11–12), 949–959. doi:10.1016/j.actaastro.2011.07.015
28. Bridges, D., Pitiot, A., MacAskill, M. R., & Peirce, J. W. (2020). The timing mega-study: comparing a range of experiment generators, both lab-based and online. *PeerJ, 8*, e9414. doi:10.7717/peerj.9414
29. Pronk, T., Wiers, R. W., Molenkamp, B., & Murre, J. (2020). Mental chronometry in the pocket? Timing accuracy of web applications on touchscreen and keyboard devices. *Behavior Research Methods, 52*(3), 1371–1382. doi:10.3758/s13428-019-01321-2
30. Scharfen, J., Jansen, K., & Holling, H. (2018). Retest effects in working memory capacity tests: A meta-analysis. *Psychonomic Bulletin & Review, 25*(6), 2175–2199. doi:10.3758/s13423-018-1461-6
31. Scharfen, J., Peters, J. M., & Holling, H. (2018). Retest effects in cognitive ability tests: A meta-analysis. *Intelligence, 67*, 44–66. doi:10.1016/j.intell.2018.01.003
32. Hilditch, C. J., & McHill, A. W. (2019). Sleep inertia: current insights. *Nature and Science of Sleep, 11*, 155–165. doi:10.2147/NSS.S188911
33. Parry, D. A., & le Roux, D. B. (2021). "Cognitive control in media multitaskers" ten years on: A meta-analysis. *Cyberpsychology: Journal of Psychosocial Research on Cyberspace, 15*(2), Article 7. doi:10.5817/CP2021-2-7
35. Robbins, R., Weaver, M. D., Sullivan, J. P., Quan, S. F., Gilmore, K., Shaw, S., ... & Duffy, J. F. (2024). Accuracy of three commercial wearable devices for sleep tracking in healthy adults. *Sensors, 24*(20), 6532. doi:10.3390/s24206532

**Improving cognition**
9. Northey, J. M., Cherbuin, N., Pumpa, K. L., Smee, D. J., & Rattray, B. (2018). Exercise interventions for cognitive function in adults older than 50: A systematic review with meta-analysis. *British Journal of Sports Medicine, 52*(3), 154–160.
10. Chang, Y. K., Labban, J. D., Gapin, J. I., & Etnier, J. L. (2012). The effects of acute exercise on cognitive performance: A meta-analysis. *Brain Research, 1453*, 87–101. doi:10.1016/j.brainres.2012.02.068
20. Simons, D. J., et al. (2016). Do "brain-training" programs work? *Psychological Science in the Public Interest, 17*(3), 103–186.
21. Sala, G., Aksayli, N. D., Tatlidil, K. S., Gondo, Y., & Gobet, F. (2019). Working memory training does not enhance older adults' cognitive skills: A comprehensive meta-analysis. *Intelligence, 77*, 101386. doi:10.1016/j.intell.2019.101386
22. Rebok, G. W., et al. (2014). Ten-year effects of the ACTIVE cognitive training trial on cognition and everyday functioning in older adults. *Journal of the American Geriatrics Society*. doi:10.1111/jgs.12607
24. Whitfield, T., Barnhofer, T., Acabchuk, R., et al. (2022). The effect of mindfulness-based programs on cognitive function in adults: A systematic review and meta-analysis. *Neuropsychology Review, 32*(3), 677–702. doi:10.1007/s11065-021-09519-y
25. [Mindfulness Enhances Cognitive Functioning: A Meta-Analysis of 111 Randomized Controlled Trials](https://pmc.ncbi.nlm.nih.gov/articles/PMC10902202/).

**Statistical methods**
23. Jacobson, N. S., & Truax, P. (1991). Clinical significance: A statistical approach to defining meaningful change in psychotherapy research. *Journal of Consulting and Clinical Psychology, 59*(1), 12–19.
26. Bakdash, J. Z., & Marusich, L. R. (2017). Repeated measures correlation. *Frontiers in Psychology, 8*, 456. doi:10.3389/fpsyg.2017.00456
34. Shamseer, L., Sampson, M., Bukutu, C., Schmid, C. H., Nikles, J., Tate, R., ... & Vohra, S. (2015). CONSORT extension for reporting N-of-1 trials (CENT) 2015: Explanation and elaboration. *BMJ, 350*, h1793 (companion to CENT 2015 Statement, *BMJ, 350*, h1738. doi:10.1136/bmj.h1738).

### Known gaps
- Practice-curve shape for *daily* testing isn't established by [18, 30, 31], which synthesize multi-day to multi-week retest intervals; the app estimates it from your data with bounded `τ` and sleep-loss exclusions.
- Browser `requestAnimationFrame` + `event.timeStamp` cannot eliminate constant hardware scanout/input lag (~25–80 ms [28, 29]), so raw millisecond RTs are valid only within the same `(device_id, hz_tier)`, never compared directly against dedicated lab hardware norms.
- Exercise evidence [9] is from adults over 50; direct evidence for younger healthy adults is thinner.
- Reliability values in [16] come from student samples tested about 3 weeks apart, not daily single-person bursts.
- Personal experiments are exploratory (unblinded self-experimentation carries expectancy bias even under CENT block randomization [34]). The Sharpness index remains deferred.
