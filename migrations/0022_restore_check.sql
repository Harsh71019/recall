-- Results of restore verification runs by recall-worker.
CREATE TABLE restore_check (
    id uuid PRIMARY KEY,
    started_at timestamptz NOT NULL,
    finished_at timestamptz,
    status text NOT NULL CHECK (status IN ('running', 'passed', 'failed')),
    report jsonb,
    CHECK ((status = 'running') = (finished_at IS NULL))
);
CREATE INDEX restore_check_started ON restore_check (started_at DESC);
