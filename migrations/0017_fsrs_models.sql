CREATE TABLE fsrs_model (
    id text PRIMARY KEY,
    weights real[] CHECK (weights IS NULL OR cardinality(weights) = 21),
    created_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO fsrs_model (id) VALUES ('fsrs-rs-6.6.2-default-portable-v1');

CREATE TABLE fsrs_active (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    model_id text NOT NULL REFERENCES fsrs_model
);
INSERT INTO fsrs_active(model_id) VALUES ('fsrs-rs-6.6.2-default-portable-v1');

CREATE TABLE fsrs_fit (
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('initial', 'monthly')),
    eligible_reviews bigint NOT NULL CHECK (eligible_reviews >= 400),
    evaluated_at timestamptz NOT NULL DEFAULT now(),
    previous_model_id text NOT NULL REFERENCES fsrs_model,
    candidate_model_id text REFERENCES fsrs_model,
    status text NOT NULL CHECK (status IN ('accepted', 'rejected', 'insufficient')),
    report jsonb,
    CHECK ((status = 'insufficient') = (report IS NULL)),
    CHECK ((status = 'insufficient') = (candidate_model_id IS NULL))
);
CREATE INDEX fsrs_fit_evaluated_at ON fsrs_fit(evaluated_at DESC);
