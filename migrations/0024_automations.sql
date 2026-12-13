-- Review cards drafted from study passages by the study agent. One job per distinct
-- passage: sessions that reuse saved material do not queue it again.
CREATE TABLE card_preparation (
    passage_hash text PRIMARY KEY,
    session_id uuid NOT NULL REFERENCES study_material,
    status text NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'running', 'done')),
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    lease_id uuid,
    lease_until timestamptz,
    model text,
    prompt_version text,
    CHECK ((status = 'running') = (lease_id IS NOT NULL AND lease_until IS NOT NULL))
);
CREATE INDEX card_preparation_queue ON card_preparation (next_attempt_at) WHERE status <> 'done';

CREATE FUNCTION queue_card_preparation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO card_preparation (passage_hash, session_id)
    VALUES (md5(NEW.passage), NEW.session_id) ON CONFLICT DO NOTHING;
    RETURN NEW;
END $$;
CREATE TRIGGER study_material_cards AFTER INSERT ON study_material
    FOR EACH ROW EXECUTE FUNCTION queue_card_preparation();

INSERT INTO card_preparation (passage_hash, session_id)
SELECT DISTINCT ON (md5(passage)) md5(passage), session_id FROM study_material
ORDER BY md5(passage), session_id
ON CONFLICT DO NOTHING;

CREATE TABLE card_draft (
    id uuid PRIMARY KEY,
    passage_hash text NOT NULL REFERENCES card_preparation,
    kind text NOT NULL CHECK (kind IN ('basic', 'cloze')),
    front text NOT NULL CHECK (char_length(btrim(front)) BETWEEN 1 AND 1000),
    back text NOT NULL CHECK (char_length(btrim(back)) BETWEEN 1 AND 3000),
    source_anchor text NOT NULL,
    status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'accepted', 'rejected')),
    created_at timestamptz NOT NULL DEFAULT now(),
    decided_at timestamptz,
    item_id uuid REFERENCES review_item,
    CHECK ((status = 'pending') = (decided_at IS NULL)),
    CHECK ((status = 'accepted') = (item_id IS NOT NULL))
);
CREATE INDEX card_draft_pending ON card_draft (created_at) WHERE status = 'pending';

-- ISO weekdays (1 = Monday) on which the daily battery is expected. Other days are
-- rest days; the battery can still be taken.
CREATE TABLE battery_schedule (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    weekdays smallint[] NOT NULL CHECK (
        cardinality(weekdays) BETWEEN 1 AND 7 AND weekdays <@ ARRAY[1,2,3,4,5,6,7]::smallint[]),
    updated_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO battery_schedule (weekdays) VALUES (ARRAY[1,2,4,6]::smallint[]);

-- Push notifications already sent, so restarts do not repeat them.
CREATE TABLE notification_sent (
    kind text NOT NULL,
    period text NOT NULL,
    sent_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (kind, period)
);
