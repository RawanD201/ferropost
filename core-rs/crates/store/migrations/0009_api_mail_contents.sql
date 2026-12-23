-- Subject, content and reply address a send API call gave itself, instead of
-- the API's own. One row per call, removed when all its mail is settled.
CREATE TABLE IF NOT EXISTS api_mail_contents (
    id BIGSERIAL PRIMARY KEY,
    subject TEXT NOT NULL DEFAULT '',
    html TEXT NOT NULL DEFAULT '',
    reply_to TEXT NOT NULL DEFAULT ''
);
ALTER TABLE api_mail_logs ADD COLUMN IF NOT EXISTS content_id BIGINT;
CREATE INDEX IF NOT EXISTS idx_api_mail_logs_content ON api_mail_logs (content_id)
    WHERE content_id IS NOT NULL AND status IN (0, 1);
