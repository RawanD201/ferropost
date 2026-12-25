-- The certificate of a relay is checked against its host name now, unless the
-- relay accepts any. One entered as an IP address has no name to check, so it
-- keeps working only with that setting.
UPDATE bm_relay_config SET skip_tls_verify = 1
 WHERE COALESCE(skip_tls_verify, 0) <> 1
   AND (relay_host ~ '^\s*[0-9]{1,3}(\.[0-9]{1,3}){3}\s*$' OR relay_host LIKE '%:%');
