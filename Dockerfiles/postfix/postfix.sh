#!/bin/bash

trap "postfix stop" EXIT

# cron does not pass the container's environment on: the time zone and the days
# to keep logs go into the line. One of an older start is replaced.
CRONTAB=/var/spool/cron/crontabs/root
ROTATE="00 00 * * * TZ=${TZ//[^A-Za-z0-9_+\/:-]/} RETENTION_DAYS=${RETENTION_DAYS//[^0-9]/} bash /rotate_log.sh >> /var/log/mail/rotate_log.log 2>&1"
if ! grep -qxF "${ROTATE}" "${CRONTAB}" 2>/dev/null; then
    chmod +x /rotate_log.sh
    OTHER_JOBS=$(grep -v "rotate_log.sh" "${CRONTAB}" 2>/dev/null)
    printf '%s\n' ${OTHER_JOBS:+"${OTHER_JOBS}"} "${ROTATE}" > "${CRONTAB}"
    chmod 600 "${CRONTAB}"
    chown root:crontab "${CRONTAB}"
    /usr/bin/supervisorctl restart cron
fi

# Writes one lookup map. The maps hold the database password: only root and
# Postfix's group, which proxymap runs in, may read them.
Write_Map() {
    local file="/etc/postfix/sql/$1"
    touch "${file}"
    chown root:postfix "${file}"
    chmod 640 "${file}"
    cat <<EOF > "${file}"
user = ${DBUSER}
password = ${DBPASS}
hosts = pgsql
dbname = ${DBNAME}

query = $2
EOF
}

Write_Map pgsql_virtual_alias_domain_catchall_maps.cf \
    "SELECT goto FROM alias,alias_domain WHERE alias_domain.alias_domain = '%d' and alias.address = '@' || alias_domain.target_domain AND alias.active = 1 AND alias_domain.active = 1"
Write_Map pgsql_virtual_alias_domain_mailbox_maps.cf \
    "SELECT maildir FROM mailbox,alias_domain WHERE alias_domain.alias_domain = '%d' and mailbox.username = '%u' || '@' || alias_domain.target_domain AND mailbox.active = 1 AND alias_domain.active = 1"
Write_Map pgsql_virtual_alias_domain_maps.cf \
    "SELECT goto FROM alias,alias_domain WHERE alias_domain.alias_domain = '%d' and alias.address = '%u' || '@' || alias_domain.target_domain AND alias.active = 1 AND alias_domain.active = 1"
# Not for a domain whose mail another server receives (receives_mail = 0): the
# addresses here are then only for sending, and Postfix looks up its MX.
# "=", not "like": _ and % in a recipient would match other people's addresses.
Write_Map pgsql_virtual_alias_maps.cf \
    "(select username from mailbox where username = '%s' and active = 1) union (select goto from alias where address = '%s' and active = 1 and not exists (select 1 from domain where domain = split_part('%s', '@', 2) and receives_mail = 0))"
Write_Map pgsql_virtual_domains_maps.cf \
    "SELECT domain FROM domain WHERE domain='%s' AND active = 1 AND receives_mail = 1"
Write_Map pgsql_virtual_mailbox_maps.cf \
    "SELECT maildir FROM mailbox WHERE username='%s' AND active = 1"

# Who may send as an address: its mailbox, the mailboxes an alias of that name
# (or the domain's catch-all) delivers to, and the same through an alias domain.
Write_Map pgsql_sender_login_maps.cf \
    "(select username from mailbox where username = '%s' and active = 1) union (select goto from alias where address = '%s' and active = 1)"
Write_Map pgsql_sender_login_alias_domain_maps.cf \
    "SELECT m.username FROM mailbox m, alias_domain d WHERE d.alias_domain = '%d' AND m.username = '%u' || '@' || d.target_domain AND m.active = 1 AND d.active = 1 UNION SELECT a.goto FROM alias a, alias_domain d WHERE d.alias_domain = '%d' AND a.address = '%u' || '@' || d.target_domain AND a.active = 1 AND d.active = 1"

# Forwarded mail (functions of the core's database schema): whether it takes the
# detour, its return address, and where bounces to that address go.
SERVER_NAME="${FERROPOST_HOSTNAME:-mail.example.com}"
Write_Map pgsql_forward_transport_maps.cf \
    "SELECT 'forward:[127.0.0.1]:10025' WHERE forward_domain('%s', '${SERVER_NAME}') IS NOT NULL"
Write_Map pgsql_forward_sender_maps.cf \
    "SELECT r FROM forward_sender('%s', '${SERVER_NAME}') r WHERE r IS NOT NULL"
Write_Map pgsql_forward_bounce_maps.cf \
    "SELECT f.sender FROM forwarded_senders f WHERE f.token = '%u' AND EXISTS (SELECT 1 FROM domain WHERE domain = '%d')"

# The maps the core writes (relays) hold the password too.
chown root:postfix /etc/postfix/sql/*.cf
chmod 640 /etc/postfix/sql/*.cf

# Append myhostname and User configuration
if [ -z "${FERROPOST_HOSTNAME}" ]; then
  FERROPOST_HOSTNAME=mail.example.com
fi


if [ -f "/etc/postfix/conf/extra.cf" ]; then
  # Delete all contents of Overrides-configuration matching line to the end of the file
  MAIN_TMP=$(mktemp)
  sed '/Overrides-configuration/q' /etc/postfix/main.cf > "${MAIN_TMP}"

  if [ -s "${MAIN_TMP}" ]; then
      cat "${MAIN_TMP}" > /etc/postfix/main.cf
      echo >> /etc/postfix/main.cf
      echo -e "\n# User Overrides-configuration" >> /etc/postfix/main.cf
      # Append User configuration
      sed -i '/\$myhostname/! { /myhostname/d }' /etc/postfix/conf/extra.cf
      echo -e "myhostname = ${FERROPOST_HOSTNAME}\n$(cat /etc/postfix/conf/extra.cf)" > /etc/postfix/conf/extra.cf
      cat /etc/postfix/conf/extra.cf >> /etc/postfix/main.cf
      rm -f /etc/postfix/conf/extra.cf
  else
      echo "Rewriting /etc/postfix/main.cf failed, its copy is empty."
  fi
  rm -f "${MAIN_TMP}"
fi

CHECK_MYHOSTNAME=$(grep "myhostname" /etc/postfix/main.cf | grep -v '$myhostname')
if [ -z "${CHECK_MYHOSTNAME}" ]; then
  echo >> /etc/postfix/main.cf
  echo -e "\n# User Overrides-configuration" >> /etc/postfix/main.cf
  echo "myhostname = ${FERROPOST_HOSTNAME}" >> /etc/postfix/main.cf
fi

# Lines of older versions (relays, dedicated IPs, own settings) looked the SQL
# maps up without proxymap. In place: the file is mounted by itself.
if grep -Eq '(^|[^:])pgsql:/etc/postfix/sql/' /etc/postfix/main.cf; then
  MAIN_TMP=$(mktemp)
  sed -E 's#(^|[^:])pgsql:/etc/postfix/sql/#\1proxy:pgsql:/etc/postfix/sql/#g' /etc/postfix/main.cf > "${MAIN_TMP}"
  [ -s "${MAIN_TMP}" ] && cat "${MAIN_TMP}" > /etc/postfix/main.cf
  rm -f "${MAIN_TMP}"
fi

# Rules for the headers of mail that leaves: the address of the computer it was
# written on stays here. Own rules in the file are kept. It must be there
# before Postfix starts: a delivery process that misses it puts off all mail.
CHECKS=/etc/postfix/conf/header_checks
if ! grep -qsF "by localhost (Mailerdaemon) with \$3" "${CHECKS}"; then
  cat /header_checks >> "${CHECKS}"
fi
# Rules written when "mail_name" was another one
sed -i 's/\\(PostBillionMail\\)/\\((?:PostBillionMail|Ferropost)\\)/g' "${CHECKS}"
chmod 644 "${CHECKS}"

if [ ! -f "/etc/postfix/conf/vmail_ssl.map" ]; then
  touch /etc/postfix/conf/vmail_ssl.map
fi
# "postmap -F" copies the private keys into the compiled map: owner only.
chmod 600 /etc/postfix/conf/vmail_ssl.map
if [ -f "/etc/postfix/conf/vmail_ssl.map.db" ]; then
  chmod 600 /etc/postfix/conf/vmail_ssl.map.db
fi
postmap -F hash:/etc/postfix/conf/vmail_ssl.map


# Fix Postfix permissions
chgrp -R postdrop /var/spool/postfix/public
chgrp -R postdrop /var/spool/postfix/maildrop

if [ -e "/var/spool/postfix/pid/master.pid" ]; then
  rm -rf /var/spool/postfix/pid/master.pid
fi

if [ -d "/var/spool/postfix/" ]; then
  [ ! -d "/var/spool/postfix/dev/" ] && mkdir /var/spool/postfix/dev
fi

# Check Postfix configuration
postconf -c /etc/postfix/ > /dev/null

if [[ $? != 0 ]]; then
  echo "Postfix configuration error, Startup failed."
  exit 1
else
  postfix start-fg
fi
