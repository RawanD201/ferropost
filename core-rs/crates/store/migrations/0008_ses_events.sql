-- Bounces and complaints reported by Amazon SES. `applied` once the delivery
-- in the statistics is corrected: the report can be faster than the mail log.
CREATE TABLE IF NOT EXISTS ses_events (
    message_id TEXT NOT NULL,
    recipient VARCHAR(320) NOT NULL,
    ses_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    reason TEXT NOT NULL,
    sent_millis BIGINT NOT NULL,
    create_time BIGINT NOT NULL,
    applied BOOLEAN NOT NULL DEFAULT FALSE,
    PRIMARY KEY (message_id, recipient)
);
CREATE INDEX IF NOT EXISTS idx_ses_events_time ON ses_events (create_time);
