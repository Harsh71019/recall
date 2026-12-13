CREATE TABLE review_item (
    id uuid PRIMARY KEY,
    topic text NOT NULL CHECK (char_length(btrim(topic)) BETWEEN 1 AND 120),
    kind text NOT NULL CHECK (kind IN ('basic', 'cloze', 'free_recall')),
    front text NOT NULL CHECK (char_length(btrim(front)) BETWEEN 1 AND 8000),
    back text NOT NULL CHECK (char_length(btrim(back)) BETWEEN 1 AND 16000),
    source_attempt_id uuid REFERENCES practice_attempt (block_id),
    created_at bigint NOT NULL
);

CREATE TABLE card_state (
    item_id uuid PRIMARY KEY REFERENCES review_item,
    due_at bigint NOT NULL,
    last_review_at bigint,
    stability real,
    difficulty real,
    revision integer NOT NULL DEFAULT 0 CHECK (revision >= 0),
    CHECK ((last_review_at IS NULL AND stability IS NULL AND difficulty IS NULL)
        OR (last_review_at IS NOT NULL AND stability > 0 AND difficulty BETWEEN 1 AND 10))
);
CREATE INDEX card_state_due ON card_state (due_at, item_id);

CREATE TABLE review_event (
    client_id uuid PRIMARY KEY,
    item_id uuid NOT NULL REFERENCES review_item,
    revision integer NOT NULL CHECK (revision > 0),
    grade smallint NOT NULL CHECK (grade BETWEEN 1 AND 4),
    reviewed_at bigint NOT NULL,
    previous_due_at bigint NOT NULL,
    due_at bigint NOT NULL,
    elapsed_days integer NOT NULL CHECK (elapsed_days >= 0),
    stability real NOT NULL,
    difficulty real NOT NULL,
    fsrs_version text NOT NULL,
    params_id text NOT NULL,
    UNIQUE (item_id, revision)
);
