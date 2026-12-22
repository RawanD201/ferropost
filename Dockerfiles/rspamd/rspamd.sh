#!/bin/bash


# cron does not pass the container's environment on: the time zone and the days
# to keep logs go into the line. One of an older start is replaced.
CRONTAB=/var/spool/cron/crontabs/root
ROTATE="10 00 * * * TZ=${TZ//[^A-Za-z0-9_+\/:-]/} RETENTION_DAYS=${RETENTION_DAYS//[^0-9]/} bash /rotate_log.sh >> /var/log/rspamd/rotate_log.log 2>&1"
if ! grep -qxF "${ROTATE}" "${CRONTAB}" 2>/dev/null; then
    chmod +x /rotate_log.sh
    OTHER_JOBS=$(grep -v "rotate_log.sh" "${CRONTAB}" 2>/dev/null)
    printf '%s\n' ${OTHER_JOBS:+"${OTHER_JOBS}"} "${ROTATE}" > "${CRONTAB}"
    chmod 600 "${CRONTAB}"
    chown root:crontab "${CRONTAB}"
    /usr/bin/supervisorctl restart cron
fi


chmod 755 /var/lib/rspamd
chown -R _rspamd:_rspamd /var/lib/rspamd

# The Redis password: for root only, rspamd's main process reads its
# configuration before the workers change to _rspamd.
REDIS_CONF=/etc/rspamd/local.d/redis.conf
touch "${REDIS_CONF}"
chmod 600 "${REDIS_CONF}"
cat <<EOF > "${REDIS_CONF}"
servers = "redis:6379"; # Read servers (unless write_servers are unspecified)
write_servers = "redis:6379"; # Servers to write data
disabled_modules = ["ratelimit"]; # List of modules that should not use redis from this section
timeout = 10s;
db = "0";
password = "${REDISPASS}";
EOF

# Docker shows visitors it cannot name (IPv6) with an address of its own
# network, which is not a private one: SPF would be checked against it.
NETWORK=${IPV4_NETWORK:-172.66.1}
if ! grep -qs '^[[:space:]]*local_addrs' /etc/rspamd/local.d/options.inc; then
    mkdir -p /etc/rspamd/override.d
    echo "local_addrs = [192.168.0.0/16, 10.0.0.0/8, 172.16.0.0/12, fd00::/8, 169.254.0.0/16, fe80::/10, ${NETWORK}.0/24];" > /etc/rspamd/override.d/options.inc
fi

exec "$@"
