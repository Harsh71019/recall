CREATE TABLE study_grade (
    question_id uuid NOT NULL REFERENCES study_question_attempt,
    revision integer NOT NULL CHECK (revision > 0),
    status text NOT NULL DEFAULT 'queued' CHECK (status IN ('queued','running','provisional','unscored')),
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    lease_id uuid,
    lease_until timestamptz,
    model text,
    prompt_version text,
    verdicts jsonb,
    graded_at timestamptz,
    PRIMARY KEY (question_id, revision),
    CHECK ((status = 'running') = (lease_id IS NOT NULL AND lease_until IS NOT NULL)),
    CHECK ((status = 'provisional') = (verdicts IS NOT NULL)),
    CHECK ((status IN ('provisional','unscored')) = (graded_at IS NOT NULL AND model IS NOT NULL AND prompt_version IS NOT NULL))
);
CREATE INDEX study_grade_ready ON study_grade(next_attempt_at, question_id)
    WHERE status IN ('queued','running');
CREATE UNIQUE INDEX study_grade_one_active ON study_grade(question_id)
    WHERE status IN ('queued','running');

INSERT INTO study_grade(question_id,revision)
SELECT question_id,1 FROM study_question_attempt WHERE submitted_at IS NOT NULL;

CREATE TABLE study_grade_resolution (
    question_id uuid NOT NULL,
    grade_revision integer NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    verdicts text[] NOT NULL CHECK (cardinality(verdicts) BETWEEN 1 AND 5),
    reason text NOT NULL CHECK (char_length(reason) <= 1500),
    resolved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (question_id, revision),
    FOREIGN KEY (question_id,grade_revision) REFERENCES study_grade(question_id,revision)
);
