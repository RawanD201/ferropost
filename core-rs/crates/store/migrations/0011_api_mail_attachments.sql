-- Files a send API call attached. They go with its row in api_mail_contents.
CREATE TABLE IF NOT EXISTS api_mail_attachments (
    id BIGSERIAL PRIMARY KEY,
    content_id BIGINT NOT NULL REFERENCES api_mail_contents(id) ON DELETE CASCADE,
    filename TEXT NOT NULL,
    content_type TEXT NOT NULL,
    data BYTEA NOT NULL
);
-- Mostly compressed already.
ALTER TABLE api_mail_attachments ALTER COLUMN data SET STORAGE EXTERNAL;
CREATE INDEX IF NOT EXISTS idx_api_mail_attachments_content ON api_mail_attachments (content_id);
