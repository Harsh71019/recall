CREATE TABLE skill_goal (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    description text NOT NULL CHECK (char_length(trim(description)) BETWEEN 1 AND 220),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE focus_block (
    id uuid PRIMARY KEY,
    goal_id bigint NOT NULL REFERENCES skill_goal,
    task text NOT NULL CHECK (char_length(trim(task)) BETWEEN 1 AND 240),
    minutes integer NOT NULL CHECK (minutes BETWEEN 1 AND 120),
    ends_at bigint NOT NULL,
    finished_at bigint
);

CREATE TABLE practice_attempt (
    block_id uuid PRIMARY KEY REFERENCES focus_block,
    recorded_at bigint NOT NULL,
    answer text NOT NULL CHECK (char_length(trim(answer)) BETWEEN 1 AND 32000),
    kind text NOT NULL CHECK (kind IN ('Practice', 'Baseline', 'Fresh task')),
    assistance text NOT NULL CHECK (assistance IN ('Unaided', 'Used a hint', 'Checked a reference')),
    outcome text NOT NULL CHECK (outcome IN ('Completed', 'Partial', 'Unfinished')),
    refocus text NOT NULL CHECK (char_length(refocus) <= 4000),
    seconds integer NOT NULL CHECK (seconds >= 0)
);

CREATE TABLE practice_state (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    goal_id bigint REFERENCES skill_goal,
    block_id uuid REFERENCES focus_block
);

INSERT INTO practice_state DEFAULT VALUES;
