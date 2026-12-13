CREATE TABLE integration_token (
    id uuid PRIMARY KEY,
    scope text NOT NULL CHECK (scope IN ('apple-health:write')),
    label text NOT NULL CHECK (char_length(label) BETWEEN 1 AND 100),
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    revoked_at timestamptz
);

CREATE TABLE lever_log (
    day date PRIMARY KEY,
    data jsonb NOT NULL CHECK (jsonb_typeof(data) = 'object'),
    revision integer NOT NULL DEFAULT 1 CHECK (revision > 0),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE wearable_daily_metric (
    day date NOT NULL,
    metric text NOT NULL CHECK (metric IN ('sleepMinutes', 'inBedMinutes', 'wakeAt',
        'remMinutes', 'coreMinutes', 'deepMinutes', 'awakeMinutes', 'exerciseMinutes',
        'mindfulMinutes', 'restingHeartRateBpm', 'hrvSdnnMs')),
    value jsonb NOT NULL,
    observed_at timestamptz NOT NULL,
    source text NOT NULL CHECK (source IN ('apple-health', 'health-auto-export')),
    PRIMARY KEY (day, metric)
);

CREATE TABLE wearable_workout (
    id uuid PRIMARY KEY,
    day date NOT NULL,
    kind text NOT NULL CHECK (char_length(kind) BETWEEN 1 AND 100),
    started_at timestamptz NOT NULL,
    ended_at timestamptz NOT NULL CHECK (ended_at > started_at),
    duration_seconds double precision NOT NULL CHECK (duration_seconds > 0 AND duration_seconds <= 86400)
);
CREATE INDEX wearable_workout_day ON wearable_workout (day);

CREATE TABLE health_import (
    payload_hash bytea PRIMARY KEY CHECK (octet_length(payload_hash) = 32),
    token_id uuid NOT NULL REFERENCES integration_token,
    source text NOT NULL CHECK (source IN ('apple-health', 'health-auto-export')),
    imported_at timestamptz NOT NULL DEFAULT now(),
    metric_count integer NOT NULL CHECK (metric_count >= 0),
    workout_count integer NOT NULL CHECK (workout_count >= 0)
);
