-- The senders take the next waiting rows in order, every few seconds, from
-- queues that keep what was sent.
CREATE INDEX IF NOT EXISTS idx_recipient_info_queue ON recipient_info (task_id, id) WHERE is_sent = 0;
CREATE INDEX IF NOT EXISTS idx_api_mail_logs_queue ON api_mail_logs (status, id) WHERE status IN (0, 1);
