#!/bin/bash


id vmail || useradd -r -u 150 -g mail -d /var/vmail -s /sbin/nologin -c "Virtual Mail User" vmail
chown -R vmail:mail /var/vmail

# Dovecot does not start without a certificate. Where install.sh's is gone, the
# core makes one as soon as it runs.
until [ -s /etc/ssl/mail/cert.pem ] && [ -s /etc/ssl/mail/key.pem ]; do
    echo "Waiting for the core to make ssl/cert.pem and ssl/key.pem"
    sleep 2
done

# cron does not pass the container's environment on: the time zone and the days
# to keep logs go into the line. One of an older start is replaced.
CRONTAB=/var/spool/cron/crontabs/root
ROTATE="05 00 * * * TZ=${TZ//[^A-Za-z0-9_+\/:-]/} RETENTION_DAYS=${RETENTION_DAYS//[^0-9]/} bash /rotate_log.sh >> /var/log/mail/rotate_log.log 2>&1"
if ! grep -qxF "${ROTATE}" "${CRONTAB}" 2>/dev/null; then
    chmod +x /rotate_log.sh
    OTHER_JOBS=$(grep -v "rotate_log.sh" "${CRONTAB}" 2>/dev/null)
    printf '%s\n' ${OTHER_JOBS:+"${OTHER_JOBS}"} "${ROTATE}" > "${CRONTAB}"
    chmod 600 "${CRONTAB}"
    chown root:crontab "${CRONTAB}"
    /usr/bin/supervisorctl restart cron
fi

CONF_DIR=/etc/dovecot/conf.d/ferropost
mkdir -p "${CONF_DIR}"

# These hold passwords and keys: for root only, which is how Dovecot reads its
# configuration.
umask 077

# A value between double quotes in Dovecot's configuration.
Quote() {
    local value=${1//\\/\\\\}
    printf '"%s"' "${value//\"/\\\"}"
}

# "%{user}" is escaped by the driver before it goes into a query.
cat <<EOF > "${CONF_DIR}/database.conf"
sql_driver = pgsql
pgsql pgsql {
  parameters {
    dbname = $(Quote "${DBNAME}")
    user = $(Quote "${DBUSER}")
    password = $(Quote "${DBPASS}")
  }
}
passdb sql {
  default_password_scheme = MD5-CRYPT
  query = SELECT username AS user, password FROM mailbox WHERE username = '%{user}' AND active = 1
}
userdb sql {
  query = SELECT 150 AS uid, 8 AS gid, CASE WHEN COALESCE(quota_active, 1) = 1 AND quota > 0 THEN quota || 'B' ELSE 'unlimited' END AS quota_storage_size FROM mailbox WHERE username = '%{user}' AND active = 1
  iterate_query = SELECT username AS user FROM mailbox WHERE active = 1
}
EOF

# Before each login (Postfix's too) Dovecot asks the core whether the client
# tried too many wrong passwords. When the core does not answer, logins go on.
if [ -n "${REDISPASS}" ]; then
    KEY=$(printf '%s' "ferropost login policy:${REDISPASS}" | sha256sum | cut -d' ' -f1)
    NONCE=$(printf '%s' "ferropost login nonce:${REDISPASS}" | sha256sum | cut -c1-32)
    cat <<EOF > "${CONF_DIR}/login-policy.conf"
auth_policy_server_url = http://core:${HTTP_PORT:-80}/__ferropost/login-policy
auth_policy_server_api_header = "Authorization: Bearer ${KEY}"
auth_policy_hash_nonce = ${NONCE}
auth_policy_check_after_auth = no
auth_policy_request_attributes {
  login = %{requested_username}
  pwhash = %{hashed_password}
  remote = %{remote_ip}
  protocol = %{protocol}
}
EOF
else
    : > "${CONF_DIR}/login-policy.conf"
fi

# Automatic replies are sent by send-reply.sh, which signs in to Postfix as the
# mailbox's owner with this password instead of theirs.
if [ -n "${REDISPASS}" ]; then
    KEY=$(printf '%s' "ferropost auto-reply:${REDISPASS}" | sha256sum | cut -d' ' -f1)
    cat <<EOF > "${CONF_DIR}/auto-reply.conf"
auth_master_user_separator = *
passdb auto-reply {
  driver = static
  master = yes
  passdb_static_password = "{PLAIN}${KEY}"
}
EOF
    mkdir -p /run/dovecot
    printf '%s' "${KEY}" > /run/dovecot/auto-reply.key
    chown vmail:mail /run/dovecot/auto-reply.key
    chmod 400 /run/dovecot/auto-reply.key
else
    : > "${CONF_DIR}/auto-reply.conf"
fi

# The core fills this one.
[ -f "${CONF_DIR}/tls-hosts.conf" ] || : > "${CONF_DIR}/tls-hosts.conf"

umask 022

chmod +x /usr/lib/dovecot/sieve/sa-learn-spam.sh
chmod +x /usr/lib/dovecot/sieve/sa-learn-ham.sh
sievec /usr/lib/dovecot/sieve/spam-to-folder.sieve
sievec /usr/lib/dovecot/sieve/report-spam.sieve
sievec /usr/lib/dovecot/sieve/report-ham.sieve

exec "$@"
