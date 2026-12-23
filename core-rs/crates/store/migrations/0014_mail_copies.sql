-- The last copy of old mail into each mailbox. The password for the other
-- server is never stored.
CREATE TABLE IF NOT EXISTS mail_copies (
    mailbox VARCHAR(255) PRIMARY KEY REFERENCES mailbox(username) ON DELETE CASCADE ON UPDATE CASCADE,
    host TEXT NOT NULL,
    port INT NOT NULL,
    security TEXT NOT NULL,
    login TEXT NOT NULL,
    state TEXT NOT NULL,
    problem TEXT NOT NULL DEFAULT '',
    detail TEXT NOT NULL DEFAULT '',
    total BIGINT NOT NULL DEFAULT 0,
    copied BIGINT NOT NULL DEFAULT 0,
    skipped BIGINT NOT NULL DEFAULT 0,
    bytes BIGINT NOT NULL DEFAULT 0,
    start_time BIGINT NOT NULL DEFAULT 0,
    end_time BIGINT NOT NULL DEFAULT 0
);

-- How far each folder of another server was copied. "source" stands for the
-- server, the login, the folder and its UIDVALIDITY.
CREATE TABLE IF NOT EXISTS mail_copy_folders (
    mailbox VARCHAR(255) NOT NULL REFERENCES mailbox(username) ON DELETE CASCADE ON UPDATE CASCADE,
    source TEXT NOT NULL,
    last_uid BIGINT NOT NULL,
    PRIMARY KEY (mailbox, source)
);
