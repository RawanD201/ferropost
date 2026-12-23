-- Most mails a campaign sends per hour, evenly spread; 0 for no limit.
ALTER TABLE email_tasks ADD COLUMN IF NOT EXISTS emails_per_hour INT NOT NULL DEFAULT 0;

-- Two-step sign-in to the console (codes of an authenticator app).
CREATE TABLE IF NOT EXISTS account_two_step (
    account_id INT PRIMARY KEY REFERENCES account(account_id) ON DELETE CASCADE,
    -- Base32, as the app got it.
    secret VARCHAR(64) NOT NULL,
    -- 0 until a first code showed that the app has the secret.
    enabled SMALLINT NOT NULL DEFAULT 0,
    -- The time step of the last code used: each works once.
    last_step BIGINT NOT NULL DEFAULT 0,
    -- SHA-256 of the unused recovery codes.
    recovery TEXT[] NOT NULL DEFAULT '{}'::TEXT[],
    create_time BIGINT NOT NULL DEFAULT 0
);
