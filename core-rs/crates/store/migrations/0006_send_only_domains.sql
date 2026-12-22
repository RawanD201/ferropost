-- 0: this server only sends for the domain; its mail is received elsewhere
-- (its MX records lead to another provider), so Postfix delivers there.
ALTER TABLE domain ADD COLUMN IF NOT EXISTS receives_mail SMALLINT NOT NULL DEFAULT 1;
