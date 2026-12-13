use recall_scheduler::{DEFAULT_RETENTION_PERCENT, Grade, MemoryState, Scheduler};

#[unsafe(no_mangle)]
pub extern "C" fn review_value(
    stability: f32,
    difficulty: f32,
    last_review_at: f64,
    reviewed_at: f64,
    grade: i32,
    field: u32,
) -> f64 {
    review_value_at_target(
        stability,
        difficulty,
        last_review_at,
        reviewed_at,
        grade,
        field,
        i32::from(DEFAULT_RETENTION_PERCENT),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn review_value_at_target(
    stability: f32,
    difficulty: f32,
    last_review_at: f64,
    reviewed_at: f64,
    grade: i32,
    field: u32,
    target_percent: i32,
) -> f64 {
    let Ok(scheduler) = Scheduler::new(&[]) else {
        return f64::NAN;
    };
    schedule_value(
        &scheduler,
        stability,
        difficulty,
        last_review_at,
        reviewed_at,
        grade,
        field,
        target_percent,
    )
}

fn schedule_value(
    scheduler: &Scheduler,
    stability: f32,
    difficulty: f32,
    last_review_at: f64,
    reviewed_at: f64,
    grade: i32,
    field: u32,
    target_percent: i32,
) -> f64 {
    let Ok(target_percent) = i16::try_from(target_percent) else {
        return f64::NAN;
    };
    let Ok(grade) = i16::try_from(grade)
        .map_err(|_| ())
        .and_then(Grade::try_from)
    else {
        return f64::NAN;
    };
    let previous = (last_review_at >= 0.0).then_some(last_review_at as i64);
    let memory = previous.map(|_| MemoryState {
        stability,
        difficulty,
    });
    let Ok(result) =
        scheduler.schedule_due(memory, previous, reviewed_at as i64, grade, target_percent)
    else {
        return f64::NAN;
    };
    match field {
        0 => result.due_at as f64,
        1 => f64::from(result.memory.stability),
        2 => f64::from(result.memory.difficulty),
        _ => f64::NAN,
    }
}

thread_local! {
    static WEIGHTS: std::cell::RefCell<[f32; 21]> = const { std::cell::RefCell::new([0.0; 21]) };
}

// JavaScript writes these 21 floats in the WASM memory before making a synchronous call.
#[unsafe(no_mangle)]
pub extern "C" fn parameter_buffer() -> *mut f32 {
    WEIGHTS.with(|weights| weights.borrow_mut().as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn review_value_with_parameters(
    stability: f32,
    difficulty: f32,
    last_review_at: f64,
    reviewed_at: f64,
    grade: i32,
    field: u32,
    target_percent: i32,
) -> f64 {
    WEIGHTS.with(|weights| {
        let Ok(scheduler) = recall_scheduler::Scheduler::new(weights.borrow().as_slice()) else {
            return f64::NAN;
        };
        schedule_value(
            &scheduler,
            stability,
            difficulty,
            last_review_at,
            reviewed_at,
            grade,
            field,
            target_percent,
        )
    })
}
