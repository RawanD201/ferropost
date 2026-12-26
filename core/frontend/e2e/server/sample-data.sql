-- What two shops could have on their server. All of it is invented.
-- Domains and mailboxes come from the API (sample-data.ts).
\set now 'extract(epoch from now())::int'

-- Newest first: hello@ is the sender a new campaign starts with, whichever second each was made in
UPDATE mailbox SET create_time = :now - 86400 * CASE local_part
    WHEN 'hello' THEN 1 WHEN 'billing' THEN 2 WHEN 'news' THEN 3 ELSE 4 END;

INSERT INTO bm_contact_groups (name, description, create_time, update_time, token)
SELECT name, description, :now - 700000, :now, left(md5(name), 30)
  FROM (VALUES
    ('Newsletter', 'Weekly product letter'),
    ('Customers', 'Bought at least once'),
    ('Trial users', 'Signed up, not paying yet')
  ) AS groups (name, description);

-- 420 people, 140 in each group; every tenth has unsubscribed
INSERT INTO bm_contacts (email, group_id, active, create_time, status, attribs)
SELECT 'reader' || i || '@readers.test', groups.id, (i % 10 <> 0)::int, :now - i * 7000, 1, '{}'
  FROM generate_series(1, 420) AS i
  JOIN (SELECT id, row_number() OVER (ORDER BY name) - 1 AS place FROM bm_contact_groups
         WHERE name IN ('Newsletter', 'Customers', 'Trial users')) AS groups ON groups.place = i % 3;

INSERT INTO bm_tags (group_id, name, create_time)
SELECT id, 'Berlin', :now FROM bm_contact_groups WHERE name = 'Newsletter';

INSERT INTO email_templates (temp_name, add_type, content, render, create_time, update_time)
SELECT name, 0, '<h1>' || name || '</h1><p>Hello {{ .Subscriber.Email }}</p>', '', :now - 300000, :now
  FROM unnest(ARRAY['December letter', 'Welcome', 'Order receipt', 'Win back']) AS name;

-- Three campaigns that ended
INSERT INTO email_tasks (task_name, addresser, subject, full_name, recipient_count, task_process, template_id,
    unsubscribe, threads, start_time, create_time, update_time, active,
    sends_count, delivered_count, bounced_count, deferred_count, group_id)
SELECT name, 'news@northwind.test', subject, 'Northwind', count, 2, templates.id,
       1, 5, :now - 86400 * days, :now - 86400 * days, :now, 1,
       count, (count * 0.96)::int, (count * 0.03)::int, (count * 0.01)::int, groups.id
  FROM (VALUES
    ('December letter', 'What we shipped this month', 1240, 1),
    ('Black Friday', 'Four days, one price', 3980, 24),
    ('Autumn survey', 'Two questions for you', 860, 60)
  ) AS campaigns (name, subject, count, days),
  (SELECT id FROM email_templates WHERE temp_name = 'December letter') AS templates,
  (SELECT id FROM bm_contact_groups WHERE name = 'Newsletter') AS groups;

-- Mail of the last six days: 640 sent; every third was opened, every ninth clicked
CREATE TEMP TABLE sent AS
SELECT i, 'Q' || lpad(i::text, 8, '0') AS id, 'reader' || i || '@readers.test' AS reader,
       (:now - 200 - (i * 3700) % 518400)::bigint * 1000 AS millis,
       (SELECT id FROM email_tasks WHERE task_name = 'December letter') AS campaign
  FROM generate_series(1, 640) AS i;

INSERT INTO mailstat_senders (postfix_message_id, log_time_millis, sender, size)
SELECT id, millis, 'news@northwind.test', 2048 FROM sent;

INSERT INTO mailstat_message_ids (postfix_message_id, log_time_millis, message_id)
SELECT id, millis, '<' || id || '@northwind.test>' FROM sent;

INSERT INTO mailstat_send_mails (postfix_message_id, log_time_millis, status, recipient, mail_provider,
    delay, delays, dsn, relay, description)
SELECT id, millis, CASE WHEN i % 23 = 0 THEN 'bounced' WHEN i % 41 = 0 THEN 'deferred' ELSE 'sent' END, reader,
       (ARRAY['google', 'outlook', 'yahoo', 'other'])[1 + i % 4],
       1.2, '0/0/0.4/0.8', '2.0.0', 'mx.readers.test[203.0.113.4]:25', '250 OK'
  FROM sent;

INSERT INTO mailstat_opened (campaign_id, log_time_millis, recipient, postfix_message_id, message_id)
SELECT campaign, millis + 90000, reader, id, '<' || id || '@northwind.test>' FROM sent WHERE i % 3 = 0;

INSERT INTO mailstat_clicked (campaign_id, log_time_millis, recipient, url, postfix_message_id, message_id)
SELECT campaign, millis + 140000, reader, 'https://northwind.test', id, '<' || id || '@northwind.test>'
  FROM sent WHERE i % 9 = 0;
