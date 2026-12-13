ALTER TABLE focus_experiment
    ADD COLUMN protocol jsonb CHECK (protocol IS NULL OR jsonb_typeof(protocol)='object'),
    ADD COLUMN time_zone text,
    ADD CHECK ((protocol IS NULL) = (time_zone IS NULL));

ALTER TABLE focus_experiment_session
    DROP CONSTRAINT focus_experiment_session_condition_check,
    DROP CONSTRAINT focus_experiment_session_outcome_check,
    DROP CONSTRAINT focus_experiment_session_check,
    ADD COLUMN scheduled_day date,
    ADD COLUMN locked_at timestamptz,
    ADD COLUMN recorded_at timestamptz,
    ADD COLUMN measured_value double precision CHECK (measured_value BETWEEN -1000000000 AND 1000000000),
    ADD COLUMN resumption_seconds integer CHECK (resumption_seconds BETWEEN 0 AND 86400),
    ADD CHECK (condition IN ('breath','quiet','a','b')),
    ADD CHECK (outcome IN ('complete','incomplete','skipped','measured')),
    ADD CHECK (outcome IS NULL OR outcome='skipped' OR task IS NOT NULL),
    ADD CHECK ((outcome IS NOT DISTINCT FROM 'measured') = (measured_value IS NOT NULL)),
    ADD CHECK (outcome IS DISTINCT FROM 'skipped' OR resumption_seconds IS NULL);
