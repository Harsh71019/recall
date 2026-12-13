CREATE TABLE focus_experiment (
    id uuid PRIMARY KEY,
    title text NOT NULL CHECK (char_length(trim(title)) BETWEEN 1 AND 160),
    completion_rule text NOT NULL CHECK (char_length(trim(completion_rule)) BETWEEN 1 AND 2000),
    pair_count integer NOT NULL CHECK (pair_count BETWEEN 2 AND 16),
    created_at bigint NOT NULL
);
CREATE TABLE focus_experiment_session (
    experiment_id uuid NOT NULL REFERENCES focus_experiment,
    seq integer NOT NULL CHECK (seq >= 0),
    condition text NOT NULL CHECK (condition IN ('breath', 'quiet')),
    task text,
    outcome text CHECK (outcome IN ('complete', 'incomplete', 'skipped')),
    PRIMARY KEY (experiment_id, seq),
    CHECK (outcome IS NULL OR task IS NOT NULL)
);
