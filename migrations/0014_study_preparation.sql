CREATE TABLE study_material (
    session_id uuid PRIMARY KEY REFERENCES study_session,
    provenance text NOT NULL CHECK (provenance IN ('sourceExcerpt', 'learnerNotes')),
    passage text NOT NULL CHECK (char_length(btrim(passage)) BETWEEN 1 AND 12000)
);

CREATE TABLE study_preparation (
    session_id uuid PRIMARY KEY REFERENCES study_material,
    status text NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'running', 'review', 'ready', 'revision')),
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    lease_id uuid,
    lease_until timestamptz,
    model text,
    prompt_version text,
    CHECK ((status = 'running') = (lease_id IS NOT NULL AND lease_until IS NOT NULL))
);
CREATE INDEX study_preparation_ready ON study_preparation(next_attempt_at, session_id)
    WHERE status IN ('queued', 'running');

CREATE TABLE study_question (
    id uuid PRIMARY KEY,
    origin_session_id uuid NOT NULL REFERENCES study_material,
    kind text NOT NULL CHECK (kind IN ('recall','application')),
    prompt text NOT NULL,
    source_anchor text NOT NULL,
    answer_key text NOT NULL,
    criteria text[] NOT NULL CHECK (cardinality(criteria) BETWEEN 1 AND 5),
    prompt_fingerprint text NOT NULL UNIQUE,
    checked_at timestamptz,
    UNIQUE (origin_session_id, kind)
);

CREATE TABLE study_question_assignment (
    session_id uuid NOT NULL REFERENCES study_preparation,
    question_id uuid NOT NULL REFERENCES study_question,
    PRIMARY KEY (session_id, question_id)
);

CREATE TABLE study_question_attempt (
    question_id uuid PRIMARY KEY REFERENCES study_question,
    session_id uuid NOT NULL REFERENCES study_session,
    answer text CHECK (char_length(btrim(answer)) BETWEEN 1 AND 8000),
    prior_exposure boolean,
    submitted_at timestamptz,
    disputed_at timestamptz,
    CHECK ((answer IS NULL) = (submitted_at IS NULL)),
    CHECK (answer IS NOT NULL OR prior_exposure IS NOT NULL)
);
