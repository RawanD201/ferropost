#!/bin/bash
# Domains with their DNS records, and mailboxes. Loaded by ferropost.sh.

Init_Email() {
    input="$2"

    # Regular expression verification email address format
    if [[ "$input" =~ ^[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}$ ]]; then
        mailbox=$(echo "$input" | cut -d '@' -f 1 | tr '[:upper:]' '[:lower:]')
        FERROPOST_HOSTNAME=$(echo "$input" | cut -d '@' -f 2 | tr '[:upper:]' '[:lower:]')

    else
        echo "Enter an email address that is not a legal one: $input"
        echo "Example: user@example.com"
        exit 1
    fi
}

Init_Domain() {
    FERROPOST_HOSTNAME="$2"

    # Regular expression check domain name format
    if [[ ! "${FERROPOST_HOSTNAME}" =~ ^([a-zA-Z0-9]([a-zA-Z0-9-]{0,62}[a-zA-Z0-9])?\.)+[a-zA-Z]{2,}$ ]]; then
        echo -e "\e[31m(${FERROPOST_HOSTNAME}) is not a FQDN!\e[0m"
        echo "Please change it to a FQDN"
        exit 1
    fi

    # Convert to lowercase
    FERROPOST_HOSTNAME=$(echo "${FERROPOST_HOSTNAME}" | tr '[:upper:]' '[:lower:]')

}

Domain_Exists() {
    [ "$(Psql -tA -v domain="${FERROPOST_HOSTNAME}" <<< "SELECT count(*) FROM domain WHERE domain = :'domain';")" = "1" ]
}

Mailbox_Exists() {
    [ "$(Psql -tA -v username="${mailbox}@${FERROPOST_HOSTNAME}" <<< "SELECT count(*) FROM mailbox WHERE username = :'username';")" = "1" ]
}

# The value of the domain's DKIM record: the quoted parts of its .pub file.
DKIM_Record() {
    docker exec "${RSPAMD_CONTAINER_NAME}" cat "/var/lib/rspamd/dkim/${FERROPOST_HOSTNAME}/default.pub" 2>/dev/null |
        awk -F'"' '{ for (i = 2; i <= NF; i += 2) printf "%s", $i }'
}

# The core makes missing DKIM keys, and has rspamd sign with them, when it starts.
Make_DKIM_Key() {
    [ -n "$(DKIM_Record)" ] && return
    Restart_Core
    echo "Waiting for the DKIM key..."
    for _ in {1..30}; do
        sleep 2
        [ -n "$(DKIM_Record)" ] && return
    done
}

Domain_record() {
    local record ip mail_host
    Domain_Exists || Red_Error "Domain ${FERROPOST_HOSTNAME} does not exist."
    mail_host=$(Psql -tA -v domain="${FERROPOST_HOSTNAME}" <<'SQL'
SELECT COALESCE(NULLIF(a_record, ''), 'mail.' || regexp_replace(domain, '^mail\.', '')) FROM domain WHERE domain = :'domain';
SQL
    )
    [ -n "${mail_host}" ] || Red_Error "The mail host of ${FERROPOST_HOSTNAME} could not be read."

    ip=$(Public_IPv4)
    ip=${ip:-YOUR_SERVER_IPV4_ADDRESS}
    echo -e ""
    echo -e "\e[31mPlease add the following record to your domain name\e[0m"
    echo -e "==========================================================="
    echo -e " Type | Host record    |    IPv4 address   |"
    echo -e "  \e[1;33mA\e[0m   | \e[1;33m${mail_host}\e[0m | \e[1;33m${ip}\e[0m |"
    echo -e "==========================================================="
    echo -e " Type | Host record | MX priority |  Record value    "
    echo -e "  \e[1;33mMX\e[0m  |     \e[1;33m@\e[0m       |      \e[1;33m10\e[0m     | \e[1;33m${mail_host}\e[0m "
    echo -e "==========================================================="
    echo -e " Type | Host record |    Record value   |"
    echo -e "  \e[1;33mTXT\e[0m |     \e[1;33m@\e[0m       | \e[1;33mv=spf1 +a +mx +ip4:${ip} -all\e[0m |"
    echo -e "==========================================================="
    echo -e " Type | Host record |    Record value     |"
    echo -e "  \e[1;33mTXT\e[0m |   \e[1;33m_dmarc\e[0m    | \e[1;33mv=DMARC1;p=quarantine;rua=mailto:admin@${FERROPOST_HOSTNAME}\e[0m |"
    echo -e "==========================================================="

    Make_DKIM_Key
    record=$(DKIM_Record)
    if [ -z "${record}" ]; then
        Red_Error "There is no DKIM key for ${FERROPOST_HOSTNAME} yet, see: bash ferropost.sh log-container core"
    fi
    echo -e " Type |  Host record       |    Record value     |"
    echo -e "  \e[1;33mTXT\e[0m | \e[1;33mdefault._domainkey\e[0m | \e[1;33m${record}\e[0m |<-- Start from \"v=DKIM1\" end, A single line."
    echo -e "==========================================================="
}

# Ends the open IMAP and POP3 sessions of a mailbox, or of a domain (*@domain).
End_Sessions() {
    GET_CONTAINER_ID dovecot
    [ -z "${CONTAINER_ID}" ] || docker exec "${CONTAINER_ID}" doveadm kick "$1" > /dev/null 2>&1
}

Select_Domain_data(){
    Psql <<< "SELECT domain FROM domain;"
}

Select_Email_data(){
    Psql <<< "SELECT username FROM mailbox;"
}

Add_Domain() {
    echo "Creating domain..."
    if Domain_Exists; then
        echo "${FERROPOST_HOSTNAME} Domain already exists!"
        return
    fi
    Psql -v domain="${FERROPOST_HOSTNAME}" -v now="$(date +%s)" <<'SQL' || Red_Error "Domain creation failed!"
INSERT INTO domain (domain, a_record, mailboxes, mailbox_quota, quota, rate_limit, create_time, active)
VALUES (:'domain', 'mail.' || regexp_replace(:'domain', '^mail\.', ''), 500, 5368709120, 5368709120, 12, :'now', 1);
SQL
    echo "${FERROPOST_HOSTNAME} Domain creation was successful!"
    Domain_record
}

Del_Domain() {
    echo "Deleting domain..."
    if ! Domain_Exists; then
        echo "Domain '${FERROPOST_HOSTNAME}' does not exist!"
        return
    fi
    # The same rows the console deletes with a domain (delete in
    # core-rs/crates/store/src/domains.rs).
    Psql -q -1 -v domain="${FERROPOST_HOSTNAME}" <<'SQL' || Red_Error "Failed to delete domain '${FERROPOST_HOSTNAME}'!"
DELETE FROM domain WHERE domain = :'domain';
DELETE FROM mailbox WHERE lower(domain) = lower(:'domain');
DELETE FROM alias WHERE lower(domain) = lower(:'domain');
DELETE FROM bm_bcc WHERE lower(domain) = lower(:'domain');
DELETE FROM bm_relay_domain_mapping WHERE lower(ltrim(sender_domain, '@')) = lower(:'domain');
DELETE FROM bm_multi_ip_domain WHERE lower(domain) = lower(:'domain');
DELETE FROM bm_domain_smtp_transport WHERE lower(domain) IN (lower(:'domain'), '@' || lower(:'domain'));
DELETE FROM bm_options WHERE name = 'default_sender_domain' AND lower(btrim(value, ' "')) = lower(:'domain');
SQL
    End_Sessions "*@${FERROPOST_HOSTNAME}"
    # The core rewrites Postfix's BCC and relay files when it finds these notes,
    # which it looks for every five minutes.
    mkdir -p core-data
    touch core-data/ferropost_reload_bcc.pending core-data/ferropost_reload_relay.pending
    echo "Domain '${FERROPOST_HOSTNAME}' deleted successfully! Its BCC, relay and DKIM settings go within five minutes."
}

# 16 random letters and digits in PASSWORD, and as the core stores a password:
# its hash, and the reversible copy (hex of base64) it signs in to Postfix with.
Make_Password() {
    PASSWORD=$(LC_ALL=C tr -dc A-Za-z0-9 < /dev/urandom 2> /dev/null | head -c 16)
    PASSWORD_HASH=$(openssl passwd -6 -stdin <<< "${PASSWORD}")
    PASSWORD_ENCODED=$(printf '%s' "${PASSWORD}" | base64 | tr -d '\n' | od -A n -v -t x1 | tr -d ' \n')
    if [ "${#PASSWORD}" -ne 16 ] || [[ "${PASSWORD_HASH}" != '$6$'* ]] || [ -z "${PASSWORD_ENCODED}" ]; then
        Red_Error "No password could be made for the mailbox, is openssl installed?"
    fi
}

Add_Email() {
    echo "Creating mailbox..."
    Domain_Exists || Red_Error "Domain '${FERROPOST_HOSTNAME}' does not exist, please create it first!"
    if Mailbox_Exists; then
        echo "${mailbox}@${FERROPOST_HOSTNAME} Mailbox already exists!"
        return
    fi
    Make_Password
    { printf '\\set hash %s\n\\set encoded %s\n' "'{SHA512-CRYPT}${PASSWORD_HASH}'" "'${PASSWORD_ENCODED}'"; cat <<'SQL'; } |
INSERT INTO mailbox (username, password, password_encode, full_name, is_admin, maildir, quota, local_part, domain, create_time, update_time, active)
VALUES (:'name' || '@' || :'domain', :'hash', :'encoded', :'name', 0, :'name' || '@' || :'domain' || '/',
        5368709120, :'name', :'domain', :'now', :'now', 1);
SQL
    Psql -v name="${mailbox}" -v domain="${FERROPOST_HOSTNAME}" -v now="$(date +%s)" || Red_Error "Mailbox creation failed!"
    echo "Mailbox creation was successful!"
    echo -e "\e[31mPlease save the following information:\e[0m"
    echo -e "Mailbox (e-mail): \e[33m${mailbox}@${FERROPOST_HOSTNAME}\e[0m \nPassword: \e[33m${PASSWORD}\e[0m"
}

Del_Email() {
    echo "Deleting mailbox..."
    if ! Mailbox_Exists; then
        echo "Mailbox '${mailbox}@${FERROPOST_HOSTNAME}' does not exist!"
        return
    fi
    Psql -v username="${mailbox}@${FERROPOST_HOSTNAME}" <<< "DELETE FROM mailbox WHERE username = :'username';" ||
        Red_Error "Failed to delete mailbox '${mailbox}@${FERROPOST_HOSTNAME}'!"
    End_Sessions "${mailbox}@${FERROPOST_HOSTNAME}"
    echo "Mailbox '${mailbox}@${FERROPOST_HOSTNAME}' deleted successfully!"
}
