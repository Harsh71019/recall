CREATE TABLE guided_battery_run (
    id uuid PRIMARY KEY,
    device_id uuid NOT NULL,
    context jsonb NOT NULL CHECK (jsonb_typeof(context) = 'object'),
    created_at timestamptz NOT NULL DEFAULT now(),
    completed_stages smallint NOT NULL DEFAULT 0 CHECK (completed_stages BETWEEN 0 AND 3),
    completed_at timestamptz,
    ended_at timestamptz,
    CHECK ((completed_at IS NOT NULL) = (completed_stages = 3)),
    CHECK (completed_at IS NULL OR ended_at IS NULL)
);
CREATE UNIQUE INDEX guided_battery_one_open ON guided_battery_run (device_id)
    WHERE completed_at IS NULL AND ended_at IS NULL;
CREATE INDEX guided_battery_latest ON guided_battery_run (device_id, created_at DESC);

ALTER TABLE attention_session ADD COLUMN guided_run_id uuid REFERENCES guided_battery_run;
ALTER TABLE attention_session ADD CHECK (guided_run_id IS NULL OR protocol = 'pvt-b-v1');
CREATE UNIQUE INDEX guided_pvt_completion ON attention_session (guided_run_id)
    WHERE guided_run_id IS NOT NULL AND invalid_reason IS NULL;

ALTER TABLE battery_assessment ADD COLUMN guided_run_id uuid REFERENCES guided_battery_run;
CREATE UNIQUE INDEX guided_assessment_completion ON battery_assessment (guided_run_id, protocol)
    WHERE guided_run_id IS NOT NULL AND invalid_reason IS NULL;
