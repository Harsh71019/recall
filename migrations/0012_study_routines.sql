CREATE TABLE practice_rubric (
    id uuid PRIMARY KEY,
    goal_id bigint NOT NULL REFERENCES skill_goal,
    version integer NOT NULL CHECK (version > 0),
    criteria text[] NOT NULL CHECK (cardinality(criteria) BETWEEN 1 AND 8),
    UNIQUE (goal_id, version)
);
ALTER TABLE focus_block ADD COLUMN rubric_id uuid REFERENCES practice_rubric;
ALTER TABLE practice_attempt ADD COLUMN confidence smallint CHECK (confidence BETWEEN 0 AND 100);
CREATE TABLE practice_score (
    block_id uuid PRIMARY KEY REFERENCES practice_attempt,
    met boolean[] NOT NULL CHECK (cardinality(met) BETWEEN 1 AND 8),
    scored_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE meditation_session (
    id uuid PRIMARY KEY,
    day date NOT NULL,
    started_at bigint NOT NULL,
    ends_at bigint NOT NULL CHECK (ends_at > started_at),
    finished_at bigint CHECK (finished_at BETWEEN started_at AND ends_at)
);
CREATE UNIQUE INDEX meditation_one_active ON meditation_session ((1)) WHERE finished_at IS NULL;
CREATE INDEX meditation_daily ON meditation_session (day);
