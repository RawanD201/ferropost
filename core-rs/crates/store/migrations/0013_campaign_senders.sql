-- Where replies to a campaign go; empty: to the sender.
ALTER TABLE email_tasks ADD COLUMN IF NOT EXISTS reply_to TEXT NOT NULL DEFAULT '';
-- Mailboxes that send the campaign in turn with its addresser.
ALTER TABLE email_tasks ADD COLUMN IF NOT EXISTS more_senders TEXT[] NOT NULL DEFAULT '{}'::TEXT[];

-- Files every mail of a campaign carries.
CREATE TABLE IF NOT EXISTS campaign_attachments (
    id BIGSERIAL PRIMARY KEY,
    task_id INT NOT NULL REFERENCES email_tasks(id) ON DELETE CASCADE,
    filename TEXT NOT NULL,
    content_type TEXT NOT NULL,
    data BYTEA NOT NULL
);
-- Mostly compressed already.
ALTER TABLE campaign_attachments ALTER COLUMN data SET STORAGE EXTERNAL;
CREATE INDEX IF NOT EXISTS idx_campaign_attachments_task ON campaign_attachments (task_id);
