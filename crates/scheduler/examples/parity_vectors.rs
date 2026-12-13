use recall_scheduler::{Grade, MemoryState, Scheduler};

fn main() {
    let mut weights = fsrs::DEFAULT_PARAMETERS;
    weights[2] = 7.0;
    weights[20] = 0.3;
    println!("{}", weights.map(|weight| weight.to_string()).join(" "));
    vectors(0, &Scheduler::new(&[]).unwrap());
    vectors(1, &Scheduler::new(&weights).unwrap());
}

fn vectors(model: u8, scheduler: &Scheduler) {
    const DAY_MS: i64 = 86_400_000;
    const START_MS: i64 = 1_800_000_000_000;
    let histories = [
        None,
        Some(MemoryState {
            stability: 0.212,
            difficulty: 6.46,
        }),
        Some(MemoryState {
            stability: 2.3,
            difficulty: 4.78,
        }),
        Some(MemoryState {
            stability: 108.2,
            difficulty: 9.7,
        }),
    ];
    for memory in histories {
        for delta in [0, 10 * 60_000, DAY_MS, 10 * DAY_MS, 90 * DAY_MS] {
            for rating in 1..=4 {
                for target in [70, 85, 90, 95, 99] {
                    let last = memory.map(|_| START_MS);
                    let reviewed = START_MS + delta;
                    let scheduled = scheduler
                        .schedule_due(
                            memory,
                            last,
                            reviewed,
                            Grade::try_from(rating).unwrap(),
                            target,
                        )
                        .unwrap();
                    let (stability, difficulty) =
                        memory.map_or((0.0, 0.0), |state| (state.stability, state.difficulty));
                    println!(
                        "{model} {stability} {difficulty} {} {reviewed} {rating} {target} {} {} {}",
                        last.unwrap_or(-1),
                        scheduled.due_at,
                        scheduled.memory.stability,
                        scheduled.memory.difficulty
                    );
                }
            }
        }
    }
}
