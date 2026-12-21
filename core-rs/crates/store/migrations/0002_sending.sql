-- Addresses compare without case when deciding who may be mailed.
CREATE INDEX IF NOT EXISTS idx_bm_contacts_group_email_lower ON bm_contacts (group_id, lower(email));
CREATE INDEX IF NOT EXISTS idx_abnormal_recipient_lower ON abnormal_recipient (lower(recipient));
