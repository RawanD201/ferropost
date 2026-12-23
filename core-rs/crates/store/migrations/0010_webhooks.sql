-- Addresses of other systems that are told about events. After a failure the
-- next try waits until `next_try`; `failures` counts them since the last success.
CREATE TABLE IF NOT EXISTS webhooks (
    id SERIAL PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    secret TEXT NOT NULL,
    events TEXT[] NOT NULL,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    failures INTEGER NOT NULL DEFAULT 0,
    next_try BIGINT NOT NULL DEFAULT 0,
    last_error TEXT NOT NULL DEFAULT '',
    last_success BIGINT NOT NULL DEFAULT 0,
    create_time BIGINT NOT NULL
);
-- Events still to be delivered, oldest first; a delivered one is removed.
CREATE TABLE IF NOT EXISTS webhook_events (
    id BIGSERIAL PRIMARY KEY,
    webhook_id INTEGER NOT NULL REFERENCES webhooks (id) ON DELETE CASCADE,
    event TEXT NOT NULL,
    data JSONB NOT NULL,
    create_time BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_webhook_events_webhook ON webhook_events (webhook_id, id);
CREATE INDEX IF NOT EXISTS idx_webhook_events_time ON webhook_events (create_time);
