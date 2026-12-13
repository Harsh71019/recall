CREATE TABLE learning_source (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL UNIQUE CHECK (char_length(trim(title)) BETWEEN 1 AND 240)
);
CREATE TABLE study_session (
    id uuid PRIMARY KEY,
    source_id bigint NOT NULL REFERENCES learning_source,
    goal_id bigint REFERENCES skill_goal,
    locator text NOT NULL CHECK (char_length(locator) <= 500),
    kind text NOT NULL CHECK (kind IN ('reading','course','building','problem')),
    minutes integer CHECK (minutes BETWEEN 1 AND 1440),
    first_attempt text NOT NULL CHECK (char_length(first_attempt) <= 8000),
    recorded_at bigint NOT NULL
);
