CREATE TABLE recall_owner (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    user_handle uuid NOT NULL UNIQUE DEFAULT gen_random_uuid()
);
INSERT INTO recall_owner DEFAULT VALUES;

CREATE TABLE owner_passkey (
    credential_id bytea PRIMARY KEY,
    passkey jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE owner_session (
    token_hash bytea PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    CHECK (expires_at > created_at)
);
CREATE INDEX owner_session_expiry ON owner_session (expires_at);
