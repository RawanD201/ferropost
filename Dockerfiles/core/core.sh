#!/bin/bash

# An administrator for installs whose .env has none
ENV_FILE=/opt/ferropost/.env
Add_Random() {
    if ! grep -q "^$1=" "${ENV_FILE}"; then
        printf '\n%s=%s\n' "$1" "$(LC_ALL=C tr -dc A-Za-z0-9 < /dev/urandom 2> /dev/null | head -c "$2")" >> "${ENV_FILE}"
    fi
}
if [ -f "${ENV_FILE}" ]; then
    Add_Random ADMIN_USERNAME 8
    Add_Random ADMIN_PASSWORD 16
fi

# The self-signed certificate and the DH parameters, where there are none
if [ ! -f "/etc/ssl/mail/dh.pem" ]; then
    cp -d -n /etc/ssl/ssl-self-signed/* /etc/ssl/mail/
fi

# Remove defaults-debian.conf
if [ -f "/etc/fail2ban/jail.d/defaults-debian.conf" ]; then
    rm -f /etc/fail2ban/jail.d/defaults-debian.conf
fi


## Initialize fail2ban when y, otherwise delete the rule
# Enable fail2ban Access restrictions, specify that the IP exceeds the access limit
if [[ ${FAIL2BAN_INIT} == "y" ]]; then
    ## Copy fail2ban Jail
    cp -rf /opt/ferropost/conf/core/fail2ban_init/jail.d/*-accesslimit.conf /etc/fail2ban/jail.d/
    # A ban has to cover the ports the core listens on
    Env_Port() {
        local port
        port=$(sed -n "s/^$1=//p" "${ENV_FILE}" | tail -n 1 | tr -dc 0-9)
        echo "${port:-$2}"
    }
    sed -i "s/^port = .*/port = $(Env_Port HTTP_PORT 80),$(Env_Port HTTPS_PORT 443)/" /etc/fail2ban/jail.d/*-accesslimit.conf

    if ! grep -q "restart_fail2ban.sh" /var/spool/cron/crontabs/root; then
        chmod +x /restart_fail2ban.sh
        echo "02 0,12 * * * bash /restart_fail2ban.sh" >> /var/spool/cron/crontabs/root
        # root-owned and private, as busybox crond wants (Alpine has no crontab group)
        chmod 600 /var/spool/cron/crontabs/root
        pkill -9 crond
    fi
    bash /restart_fail2ban.sh

else
    rm -f /etc/fail2ban/jail.d/*-accesslimit.conf
    echo -e "fail2ban: delete the rule"
fi

## Copy fail2ban Filter
cp -rf /opt/ferropost/conf/core/fail2ban_init/filter.d/*.conf /etc/fail2ban/filter.d/

if [ ! -d "/opt/ferropost/conf/askai/" ]; then
    mkdir -p /opt/ferropost/conf/askai
fi

if [ ! -d "/opt/ferropost/core/template/" ]; then
    mkdir /opt/ferropost/core/template
fi

if [ ! -d "/opt/ferropost/core/logs/" ]; then
    mkdir /opt/ferropost/core/logs
fi

if [ ! -f "/opt/ferropost/core/logs/access-$(date -u +"%Y%m%d").log" ]; then
    touch /opt/ferropost/core/logs/access-$(date -u +"%Y%m%d").log
fi

cd /opt/ferropost/core/
chmod +x ferropost


exec "$@"
