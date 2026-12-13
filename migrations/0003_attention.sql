CREATE TABLE attention_session (
    id uuid PRIMARY KEY,
    protocol text NOT NULL CHECK (protocol IN ('pvt-b-v1', 'pvt-10-v1')),
    device_id uuid NOT NULL,
    recorded_at bigint NOT NULL,
    measured_hz real NOT NULL CHECK (measured_hz > 0),
    frame_jitter_ms real NOT NULL CHECK (frame_jitter_ms >= 0),
    dropped_frames integer NOT NULL CHECK (dropped_frames >= 0),
    duration_ms real NOT NULL CHECK (duration_ms >= 0),
    invalid_reason text,
    trials integer NOT NULL,
    lapses integer NOT NULL,
    false_starts integer NOT NULL,
    mean_inverse_rt double precision
);

CREATE TABLE attention_trial (
    session_id uuid NOT NULL REFERENCES attention_session,
    seq integer NOT NULL,
    stimulus_at_ms double precision,
    response_at_ms double precision,
    PRIMARY KEY (session_id, seq),
    CHECK (stimulus_at_ms IS NOT NULL OR response_at_ms IS NOT NULL)
);
