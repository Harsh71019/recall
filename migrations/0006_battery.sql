CREATE TABLE battery_assessment (
    id uuid PRIMARY KEY,
    protocol text NOT NULL CHECK (protocol IN ('sart-v1', 'digit-span-v1')),
    recorded_at bigint NOT NULL,
    device_id uuid NOT NULL,
    measured_hz real NOT NULL CHECK (measured_hz > 0),
    frame_jitter_ms real NOT NULL CHECK (frame_jitter_ms >= 0),
    invalid_reason text,
    trial_log jsonb NOT NULL,
    score jsonb,
    CHECK ((invalid_reason IS NULL) = (score IS NOT NULL))
);
CREATE INDEX battery_assessment_recent ON battery_assessment (recorded_at DESC);
