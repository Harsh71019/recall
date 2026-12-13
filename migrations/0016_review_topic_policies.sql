CREATE TABLE review_topic_policy (
    topic text NOT NULL CHECK (char_length(btrim(topic)) BETWEEN 1 AND 120),
    revision integer NOT NULL CHECK (revision > 0),
    retention_percent smallint CHECK (retention_percent BETWEEN 70 AND 99),
    family text CHECK (char_length(btrim(family)) BETWEEN 1 AND 120),
    interleave boolean NOT NULL,
    PRIMARY KEY (topic, revision)
);

CREATE VIEW review_topic_current AS
SELECT DISTINCT ON (topic) topic,revision,retention_percent,family,interleave
FROM review_topic_policy ORDER BY topic,revision DESC;

CREATE INDEX review_item_topic ON review_item(topic);

ALTER TABLE review_event
    ADD COLUMN retention_percent smallint NOT NULL DEFAULT 90 CHECK (retention_percent BETWEEN 70 AND 99),
    ADD COLUMN topic_policy_revision integer NOT NULL DEFAULT 0 CHECK (topic_policy_revision >= 0);
