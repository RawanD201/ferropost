-- Recipients put off (warmup limits, refused for now) are due in order of
-- time; the queue is read that way, so those not due yet are not read at all.
CREATE INDEX IF NOT EXISTS idx_recipient_info_due ON recipient_info (task_id, sent_time, id) WHERE is_sent = 0;
DROP INDEX IF EXISTS idx_recipient_info_queue;
-- Addresses compare without case when someone subscribes or leaves.
CREATE INDEX IF NOT EXISTS idx_bm_contacts_email_lower ON bm_contacts (lower(email));
