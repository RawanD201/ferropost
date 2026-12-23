-- Mail from outside that is forwarded to another server gets a return
-- address on a domain of this server: the next server checks SPF against it.
-- Postfix calls these functions through its SQL maps.

CREATE TABLE IF NOT EXISTS forwarded_senders (
    -- Local part of the return address; bounces to it go to `sender`.
    token TEXT PRIMARY KEY DEFAULT 'bounce-' || replace(gen_random_uuid()::text, '-', ''),
    sender TEXT NOT NULL UNIQUE,
    used_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_forwarded_senders_used ON forwarded_senders (used_at);

-- The domain for the return address of mail from `address`; NULL when the
-- address stays: it is one of this server's, or no domain receives mail here.
CREATE OR REPLACE FUNCTION forward_domain(address TEXT, server_name TEXT) RETURNS TEXT
LANGUAGE sql STABLE AS $$
    WITH s AS (SELECT lower(substring(address FROM '^.+@([^@]+)$')) AS host)
    SELECT d.domain FROM s, domain d
     WHERE s.host IS NOT NULL
       AND s.host NOT IN (lower(server_name), 'localhost', 'localhost.localdomain')
       AND NOT EXISTS (SELECT 1 FROM domain o WHERE s.host IN (lower(o.domain), lower(o.a_record)))
       AND NOT EXISTS (SELECT 1 FROM alias_domain o WHERE lower(o.alias_domain) = s.host)
       AND d.active = 1 AND d.receives_mail = 1
     -- Domains that forward first, then the oldest.
     ORDER BY EXISTS (SELECT 1 FROM alias a
                       WHERE a.domain = d.domain AND a.active = 1 AND a.goto <> a.address) DESC,
              d.create_time, d.domain
     LIMIT 1
$$;

-- The return address for mail from `address`; NULL when it stays.
CREATE OR REPLACE FUNCTION forward_sender(address TEXT, server_name TEXT) RETURNS TEXT
LANGUAGE plpgsql VOLATILE AS $$
DECLARE
    host TEXT := forward_domain(address, server_name);
    found_token TEXT;
BEGIN
    IF host IS NULL THEN
        RETURN NULL;
    END IF;
    -- One write a day for each sender is enough.
    INSERT INTO forwarded_senders AS f (sender) VALUES (address)
        ON CONFLICT (sender) DO UPDATE SET used_at = now()
        WHERE f.used_at < now() - interval '1 day';
    SELECT f.token INTO found_token FROM forwarded_senders f WHERE f.sender = address;
    RETURN found_token || '@' || host;
END
$$;
