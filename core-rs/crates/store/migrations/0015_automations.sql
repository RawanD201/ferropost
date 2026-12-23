-- Automatic email series: mails that go out one after another to everyone
-- who joins a group or gets a tag.
CREATE TABLE IF NOT EXISTS automations (
    id SERIAL PRIMARY KEY,
    name TEXT NOT NULL,
    -- Empty once its group was deleted.
    group_id INT REFERENCES bm_contact_groups(id) ON DELETE SET NULL,
    -- What starts it for a contact: 'joined' or 'tagged'.
    starts_on TEXT NOT NULL DEFAULT 'joined',
    tag_id INT REFERENCES bm_tags(id) ON DELETE SET NULL,
    addresser TEXT NOT NULL,
    full_name TEXT NOT NULL DEFAULT '',
    reply_to TEXT NOT NULL DEFAULT '',
    warmup BOOLEAN NOT NULL DEFAULT FALSE,
    active BOOLEAN NOT NULL DEFAULT FALSE,
    -- Why it paused by itself, and what that is about.
    problem TEXT NOT NULL DEFAULT '',
    problem_about TEXT NOT NULL DEFAULT '',
    create_time INT NOT NULL,
    update_time INT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_automations_group ON automations (group_id);

CREATE TABLE IF NOT EXISTS automation_steps (
    id SERIAL PRIMARY KEY,
    automation_id INT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
    position INT NOT NULL,
    -- From the step before, or from the start.
    wait_minutes INT NOT NULL DEFAULT 0,
    -- Who gets it: 'everyone', 'opened', 'not_opened', 'clicked',
    -- 'not_clicked' (the mail of the step `about_step`), 'tagged', 'not_tagged'.
    only_if TEXT NOT NULL DEFAULT 'everyone',
    about_step INT REFERENCES automation_steps(id) ON DELETE SET NULL,
    about_tag INT REFERENCES bm_tags(id) ON DELETE SET NULL,
    -- Its mail: a campaign (`add_type` 2) that never completes.
    task_id INT NOT NULL UNIQUE REFERENCES email_tasks(id)
);
CREATE INDEX IF NOT EXISTS idx_automation_steps ON automation_steps (automation_id, position);

CREATE TABLE IF NOT EXISTS automation_people (
    id BIGSERIAL PRIMARY KEY,
    automation_id INT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
    email TEXT NOT NULL,
    -- 'running', 'done' or 'left' (unsubscribed, blocked or removed).
    state TEXT NOT NULL DEFAULT 'running',
    -- The step they passed last; empty before the first.
    after_step INT REFERENCES automation_steps(id) ON DELETE SET NULL,
    -- When the next step is due.
    due_at INT NOT NULL,
    start_time INT NOT NULL,
    end_time INT NOT NULL DEFAULT 0
);
-- Everyone goes through a series once.
CREATE UNIQUE INDEX IF NOT EXISTS idx_automation_people_once
    ON automation_people (automation_id, lower(email));
CREATE INDEX IF NOT EXISTS idx_automation_people_due
    ON automation_people (due_at) WHERE state = 'running';

-- Starts the series of these contacts' groups for those who may be mailed.
-- `new_tags`: only the series that wait for one of these tags, which the
-- contacts just got. `only_one`: only this series.
CREATE OR REPLACE FUNCTION automation_enter(contacts INT[], new_tags INT[], only_one INT)
RETURNS BIGINT LANGUAGE sql AS $$
    WITH entered AS (
        INSERT INTO automation_people (automation_id, email, due_at, start_time)
        SELECT a.id, c.email, t.now + first.wait_minutes * 60, t.now
          FROM automations a
          JOIN bm_contacts c ON c.group_id = a.group_id
          CROSS JOIN (SELECT EXTRACT(epoch FROM now())::int AS now) t
          CROSS JOIN LATERAL (SELECT s.wait_minutes FROM automation_steps s
                               WHERE s.automation_id = a.id ORDER BY s.position LIMIT 1) first
         WHERE a.active AND (only_one IS NULL OR a.id = only_one)
           AND c.id = ANY(contacts) AND c.active = 1 AND c.status = 1
           AND CASE a.starts_on
               WHEN 'joined' THEN new_tags IS NULL
               ELSE (new_tags IS NULL OR a.tag_id = ANY(new_tags))
                    AND EXISTS (SELECT 1 FROM bm_contact_tags ct
                                 WHERE ct.contact_id = c.id AND ct.tag_id = a.tag_id)
               END
        ON CONFLICT DO NOTHING
        RETURNING 1)
    SELECT COUNT(*) FROM entered
$$;

-- Triggers, so that every way into a group counts: forms, imports, the API.
CREATE OR REPLACE FUNCTION automation_contacts_added() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM automations WHERE active) THEN
        PERFORM automation_enter(ARRAY(SELECT id FROM added WHERE active = 1 AND status = 1), NULL, NULL);
    END IF;
    RETURN NULL;
END $$;

-- Someone who confirmed, came back or moved enters; who unsubscribed leaves.
CREATE OR REPLACE FUNCTION automation_contacts_changed() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM automations) THEN
        RETURN NULL;
    END IF;
    PERFORM automation_enter(ARRAY(
        SELECT n.id FROM after n JOIN before o ON o.id = n.id
         WHERE n.active = 1 AND n.status = 1
           AND (o.active IS DISTINCT FROM 1 OR o.status IS DISTINCT FROM 1
                OR o.group_id IS DISTINCT FROM n.group_id)), NULL, NULL);
    UPDATE automation_people p
       SET state = 'left', end_time = EXTRACT(epoch FROM now())::int
      FROM after n JOIN before o ON o.id = n.id
      JOIN automations a ON a.group_id = n.group_id
     WHERE n.active = 0 AND o.active = 1
       AND p.automation_id = a.id AND lower(p.email) = lower(n.email) AND p.state = 'running';
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION automation_tags_added() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM automations WHERE active AND starts_on = 'tagged') THEN
        PERFORM automation_enter(ARRAY(SELECT DISTINCT contact_id FROM added),
                                 ARRAY(SELECT DISTINCT tag_id FROM added), NULL);
    END IF;
    RETURN NULL;
END $$;

CREATE OR REPLACE TRIGGER automation_contacts_added AFTER INSERT ON bm_contacts
    REFERENCING NEW TABLE AS added FOR EACH STATEMENT EXECUTE FUNCTION automation_contacts_added();
CREATE OR REPLACE TRIGGER automation_contacts_changed AFTER UPDATE ON bm_contacts
    REFERENCING OLD TABLE AS before NEW TABLE AS after
    FOR EACH STATEMENT EXECUTE FUNCTION automation_contacts_changed();
CREATE OR REPLACE TRIGGER automation_tags_added AFTER INSERT ON bm_contact_tags
    REFERENCING NEW TABLE AS added FOR EACH STATEMENT EXECUTE FUNCTION automation_tags_added();
