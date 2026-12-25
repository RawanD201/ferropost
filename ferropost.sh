#!/bin/bash
PATH=/bin:/sbin:/usr/bin:/usr/sbin:/usr/local/bin:/usr/local/sbin:~/bin
export PATH

# The admin command (/usr/bin/ferropost)

CONTAINER_PROJECT_NAME=ferropost
PGSQL_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-pgsql-1"
RSPAMD_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-rspamd-1"
create_time=$(date +%s)
time=$(date +%Y_%m_%d_%H_%M_%S)

if [ "$(whoami)" != "root" ];then
    echo -e "Non-root install, please try the following solutions: \n   1.Please switch to root user install \n   2.Try executing the following install commands: \n     sudo bash $0 $*"
    exit 1
fi

START_DIR=$(pwd)
# Always this script's own checkout (/usr/bin/ferropost links here): .env is
# run as root below, so never one that happens to lie in the current folder.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
PWD_d=$(pwd)

if [ ! -s ".env" ]; then
    ls -al
    echo " There is no .env file in ${PWD_d}: run install.sh first."
    exit 1
fi

source ./.env
SafePath=${SafePath:-}
if [ -z "${DBUSER}" ] || [ -z "${DBNAME}" ] || [ -z "${DBPASS}" ]; then
    echo "The obtained .env configuration exception is empty."   
    exit 1
fi

Red_Error(){
    echo '=================================================';
    printf '\033[1;31;40m%b\033[0m\n' "$@";
    exit 1;
}

Command_Exists() {
    command -v "$@" >/dev/null 2>&1
}


# The Compose v2 plugin, else a standalone docker-compose that is v2: version 1
# cannot read docker-compose.yml.
Compose_Command(){
    if docker compose version >/dev/null 2>&1; then
        echo "docker compose"
    elif docker-compose version --short 2>/dev/null | grep -qE '^v?([2-9]|[1-9][0-9]+)\.'; then
        echo "docker-compose"
    fi
}

Docker_Compose_Check(){

    DOCKER_COMPOSE=$(Compose_Command)
    if [ -z "${DOCKER_COMPOSE}" ]; then
        Red_Error "ERROR: Docker Compose v2 does not exist (docker-compose 1.x is too old). Install the docker-compose-plugin package: https://docs.docker.com/compose/install/linux/"
    fi
}
Docker_Compose_Check

# The Compose service of a name the commands accept.
GET_SERVICE_NAME() {
    case "$1" in
        core|manage) SERVICE_NAME="core" ;;
        pgsql|postgres) SERVICE_NAME="pgsql" ;;
        webmail|roundcube) SERVICE_NAME="webmail" ;;
        postfix|dovecot|rspamd|redis) SERVICE_NAME="$1" ;;
        *)
            echo "Please use: core|postfix|dovecot|rspamd|pgsql|redis|webmail"
            Red_Error "ERROR: The $1 service does not exist"
            ;;
    esac
}

# Empty when the service has no container.
GET_CONTAINER_ID() {
    GET_SERVICE_NAME "$1"
    CONTAINER_ID=$(${DOCKER_COMPOSE} ps -aq "${SERVICE_NAME}" | head -n 1)
}

# psql in the database container, reading statements from stdin. Values go in
# with -v name=value and are used as :'name', which quotes them. Secrets never
# do, every user can list arguments: the password travels in the environment,
# others go in as "\set" lines on stdin.
Psql() {
    PGPASSWORD="${DBPASS}" docker exec -i -e PGPASSWORD "${PGSQL_CONTAINER_NAME}" \
        psql -v ON_ERROR_STOP=1 -U "${DBUSER}" -d "${DBNAME}" "$@"
}

# Sets a key of .env.
Set_Env() {
    if grep -q "^$1=" .env; then
        sed -i "s|^$1=.*|$1=$2|" .env
    else
        printf '\n%s=%s\n' "$1" "$2" >> .env
    fi || Red_Error "ERROR: $1 could not be changed in .env"
}

# After a change the running core reads at its start.
Restart_Core() {
    GET_CONTAINER_ID core
    if [ -n "${CONTAINER_ID}" ]; then
        echo "Restarting Manage Container..."
        docker restart "${CONTAINER_ID}"
    else
        echo "The core container does not exist"
        echo "Starting Ferropost..."
        ${DOCKER_COMPOSE} up -d
    fi
}

# After a change of the ports docker-compose.yml publishes.
Recreate_Core() {
    GET_CONTAINER_ID core
    if [ -n "${CONTAINER_ID}" ]; then
        echo "Rebuilding Manage Container..."
        docker stop "${CONTAINER_ID}"
        docker rm -f "${CONTAINER_ID}"
    fi
    ${DOCKER_COMPOSE} up -d
}

# Exits unless $1 is a free port.
Check_New_Port() {
    if [[ ! "$1" =~ ^[1-9][0-9]{0,4}$ ]] || [ "$1" -gt 65535 ]; then
        echo -e "\033[31m Error: The port number must be a number between 1-65535 \033[0m"
        exit 1
    fi
    if ss -tlnp | grep -E ":$1\b"; then
        echo -e "\033[31m Error: The $1 port is already in use. \033[0m"
        exit 1
    fi
}

Open_Port() {
    if [ -f "/usr/sbin/ufw" ]; then
        /usr/sbin/ufw allow "$1/tcp" >/dev/null 2>&1
        /usr/sbin/ufw reload
    elif [ -f "/usr/sbin/firewall-cmd" ]; then
        /usr/sbin/firewall-cmd --permanent --zone=public --add-port="$1/tcp" >/dev/null 2>&1
        /usr/sbin/firewall-cmd --reload
    elif [ -f "/etc/sysconfig/iptables" ]; then
        iptables -I INPUT -p tcp -m state --state NEW -m tcp --dport "$1" -j ACCEPT
        service iptables save
    fi
}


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
    local record ip url mail_host
    Domain_Exists || Red_Error "Domain ${FERROPOST_HOSTNAME} does not exist."
    mail_host=$(Psql -tA -v domain="${FERROPOST_HOSTNAME}" <<'SQL'
SELECT COALESCE(NULLIF(a_record, ''), 'mail.' || regexp_replace(domain, '^mail\.', '')) FROM domain WHERE domain = :'domain';
SQL
    )
    [ -n "${mail_host}" ] || Red_Error "The mail host of ${FERROPOST_HOSTNAME} could not be read."

    for url in https://ifconfig.me/ip https://api.ipify.org; do
        ip=$(curl -sSf -4 --connect-timeout 10 -m 20 "${url}")
        [[ ${ip} =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}$ ]] && break
        ip="YOUR_SERVER_IPV4_ADDRESS"
    done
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
    Psql -v domain="${FERROPOST_HOSTNAME}" -v now="${create_time}" <<'SQL' || Red_Error "Domain creation failed!"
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
    Psql -v name="${mailbox}" -v domain="${FERROPOST_HOSTNAME}" -v now="${create_time}" || Red_Error "Mailbox creation failed!"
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

Update_Ferropost() {
    [ -f "update.sh" ] || Red_Error "Error: update.sh script does not exist!"
    # The newest update.sh first: it asks to be started again when it changes.
    git fetch origin || Red_Error "ERROR: git fetch failed, see the message above. Nothing was updated."
    git checkout origin/main update.sh || Red_Error "ERROR: update.sh could not be updated, see the message above. Nothing was updated."
    echo y | bash update.sh
}


Default_info() {

    ipv4_address=""
    ipv6_address=""
    if [ "$address" = "" ];then
            
        for url in https://ifconfig.me/ip https://api.ipify.org; do
            ipv4_address=$(curl -4 -sSf --connect-timeout 10 -m 15 "${url}" 2>/dev/null)
            [[ $ipv4_address =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}$ ]] && break
            ipv4_address=""
        done

        ipv6_address=$(curl -6 -sSf --connect-timeout 10 -m 15 https://ifconfig.me 2>&1)
        IPV6_REGEX="^([0-9a-fA-F]{0,4}:){1,7}[0-9a-fA-F]{0,4}$"
        if ! [[ $ipv6_address =~ $IPV6_REGEX ]]; then
                ipv6_address=""
        else
            if [[ ! $ipv6_address =~ ^\[ ]]; then
                ipv6_address="[$ipv6_address]"
            fi
        fi

        if [ "$address" = "" ] && [ "$ipv4_address" = "" ] && [ "$ipv6_address" = "" ];then
            address="SERVER_IP"
            echo -e "\033[33mFailed to obtain Internet IP, please use the server Internet IP+PORT to access.\033[0m"
        fi
    fi

    LOCAL_IP=$(ip addr | grep -E -o '[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}' | grep -E -v "^127\.|^255\.|^0\." | head -n 1)
    echo -e "=================================================================="
    echo -e "\033[32mFerropost default info!\033[0m"
    echo -e "=================================================================="
    pool=https

    if [ -n "${FERROPOST_HOSTNAME}" ] && [ "${FERROPOST_HOSTNAME}" != "mail.example.com" ];then
        FERROPOST_Domain=${FERROPOST_HOSTNAME}
        if [ "${HTTPS_PORT}" = "443" ];then
            echo  "Ferropost Domain Address:        ${pool}://${FERROPOST_Domain}/${SafePath}"
        else
            echo  "Ferropost Domain Address:        ${pool}://${FERROPOST_Domain}:${HTTPS_PORT}/${SafePath}"
        fi
    fi
    
    # The ports are opened on IPv6 only with an IPv6 address in BIND_ADDRESS
    if [ "${ipv6_address}" ] && [[ "${BIND_ADDRESS}" == "["* ]];then
        if [ "${HTTPS_PORT}" = "443" ];then
            echo  "Ferropost Internet IPv6 Address: ${pool}://${ipv6_address}/${SafePath}"
        else
            echo  "Ferropost Internet IPv6 Address: ${pool}://${ipv6_address}:${HTTPS_PORT}/${SafePath}"
        fi
    fi
    if [ "${ipv4_address}" ];then
        if [ "${HTTPS_PORT}" = "443" ];then
            echo  "Ferropost Internet IPv4 Address: ${pool}://${ipv4_address}/${SafePath}"
        else
            echo  "Ferropost Internet IPv4 Address: ${pool}://${ipv4_address}:${HTTPS_PORT}/${SafePath}"
        fi
    fi
    if [ "${address}" ];then
        if [ "${HTTPS_PORT}" = "443" ];then
            echo  "Ferropost Internet Address:      ${pool}://${address}/${SafePath}"
        else
            echo  "Ferropost Internet Address:      ${pool}://${address}:${HTTPS_PORT}/${SafePath}"
        fi

    fi

    if [ "${HTTPS_PORT}" = "443" ];then
        echo  "Ferropost Internal Address:      ${pool}://${LOCAL_IP}/${SafePath}"
    else
        echo  "Ferropost Internal Address:      ${pool}://${LOCAL_IP}:${HTTPS_PORT}/${SafePath}"
    fi
    
    echo -e "Username: ${ADMIN_USERNAME} \nPassword: ${ADMIN_PASSWORD}"
    echo -e "\033[33mWarning:\033[0m"
    echo -e "\033[33mIf you cannot access the Ferropost, \033[0m"
    echo -e "\033[33mrelease the following port ${SMTP_PORT}|${SMTPS_PORT}|${SUBMISSION_PORT}|${POP_PORT}|${IMAP_PORT}|${IMAPS_PORT}|${POPS_PORT}|${HTTP_PORT}|${HTTPS_PORT} in the security group\033[0m"
    echo -e "=================================================================="
}

# Modify the apply SSL interface access port
MODIFY_HTTP_SSL_PORT() { 

    NEW_PORT="$2"
    if [ -z "${NEW_PORT}" ]; then
        echo -e "\033[31m Let's Encrypt SSL certificate can only be applied using port 80, other ports cannot be applied.\033[0m"
        read -p "Please enter the new apply SSL port: " NEW_PORT
    fi

    Check_New_Port "${NEW_PORT}"

    Set_Env HTTP_PORT "${NEW_PORT}"
    echo -e "The Ferropost apply SSL port has been modified to: ${NEW_PORT} \n Rebuild the container, please wait..."

    sleep 3
    Recreate_Core
    Open_Port "${NEW_PORT}"

    if [[ ${NEW_PORT} != "80" ]]; then 
        echo -e "\033[31m Let's Encrypt SSL certificate can only be applied using port 80, other ports cannot be applied.\033[0m"
    fi
}

# Modify the management interface access port
MODIFY_HTTPS_PORT() { 

    NEW_PORT="$2"
    if [ -z "${NEW_PORT}" ]; then
        read -p "Please enter the new Ferropost management port: " NEW_PORT
    fi

    Check_New_Port "${NEW_PORT}"

    Set_Env HTTPS_PORT "${NEW_PORT}"
    echo -e "The Ferropost management port has been modified to: ${NEW_PORT} \n Rebuild the container, please wait..."
    sleep 3
    Recreate_Core
    Open_Port "${NEW_PORT}"

    # Display login information
    bash ferropost.sh default
}

# Modify time zone
MODIFY_TZ() { 
    if [ -a /etc/timezone ]; then
        SYSTEM_TIME_ZONE=$(cat /etc/timezone)
    elif [ -a /etc/localtime ]; then
        SYSTEM_TIME_ZONE=$(readlink /etc/localtime|sed -n 's|^.*zoneinfo/||p')
    fi
    NEW_TZ="$2"
    echo -e ""
    echo -e "See https://en.wikipedia.org/wiki/List_of_tz_database_time_zones for a list of timezones"
    echo -e "Use a name of the column \"TZ identifier\""
    echo -e "Please enter your time zone"
    echo -e ""
    if [ -n "${NEW_TZ}" ]; then
        echo "Timezone: ${NEW_TZ}"
    elif [ -z "${SYSTEM_TIME_ZONE}" ]; then
        read -p "Timezone: " -e NEW_TZ
    else
        read -p "Timezone [${SYSTEM_TIME_ZONE}]: " -e NEW_TZ
        [ -z "${NEW_TZ}" ] && NEW_TZ=${SYSTEM_TIME_ZONE}
    fi

    if [ -z "${NEW_TZ}" ]; then
        echo -e "\033[31m Error: Please enter the time zone \033[0m"
        exit 1
    fi

    if [[ ! "${NEW_TZ}" =~ ^[A-Za-z0-9_+/-]+$ ]]; then
        echo -e "\033[31m Error: Not a time zone: ${NEW_TZ} \033[0m"
        exit 1
    fi
    if [ "${NEW_TZ}" != "${SYSTEM_TIME_ZONE}" ] && [ -f /usr/share/zoneinfo/Etc/UTC ] && [ ! -f "/usr/share/zoneinfo/${NEW_TZ}" ]; then
        echo -e "\033[31m Error: Not a time zone: ${NEW_TZ}. Use a name such as America/Chicago. \033[0m"
        exit 1
    fi
    Set_Env TZ "${NEW_TZ}"

    if [ -f "postgresql-data/postgresql.conf" ]; then
        cp -af postgresql-data/postgresql.conf "postgresql-data/postgresql.conf_${time}"
        sed -i "s|^log_timezone = .*|log_timezone = \'${NEW_TZ}\'|" postgresql-data/postgresql.conf
        sed -i "s|^timezone = .*|timezone = \'${NEW_TZ}\'|" postgresql-data/postgresql.conf
    fi

    echo -e "The Ferropost time zone has been modified to: ${NEW_TZ} \n Rebuild the container, please wait..."
    sleep 3
    ${DOCKER_COMPOSE} down
    ${DOCKER_COMPOSE} up -d

}


# Modify Admin Username
MODIFY_ADMIN_USERNAME() { 

    NEW_ADMIN="$2"
    if [ -z "${NEW_ADMIN}" ]; then
        read -p "Please enter the new Ferropost administrator username (minimum 5 characters): " NEW_ADMIN
    fi
    if [ -z "${NEW_ADMIN}" ]; then
        echo -e "\033[31mError: Administrator username is required!\033[0m"
        exit 1
    fi
    if [ ${#NEW_ADMIN} -lt 5 ]; then
        echo -e "\033[31mError: Username must be at least 5 characters long!\033[0m"
        exit 1
    fi
    if ! [[ "${NEW_ADMIN}" =~ ^[a-zA-Z0-9@#_.!+-]+$ ]]; then
        echo -e "\033[31mError: Username can only contain letters, numbers, symbols: @ # _ - + . !\033[0m"
        exit 1
    fi
    Set_Env ADMIN_USERNAME "${NEW_ADMIN}"
    echo -e "Ferropost administrator username has been updated. Restarting container, please wait..."
    sleep 3
    Restart_Core
    # Display login information
    bash ferropost.sh default
}


# Modify Admin Password
MODIFY_ADMIN_PASSWORD() { 

    if [ -n "$2" ]; then
        Red_Error "Enter the password when asked for it: every user of this server can see a command's arguments."
    fi
    read -p "Please enter the new Ferropost administrator password (minimum 5 characters): " NEW_PASSWORD
    if [ -z "${NEW_PASSWORD}" ]; then
        echo -e "\033[31mError: Administrator password is required!\033[0m"
        exit 1
    fi
    if [ ${#NEW_PASSWORD} -lt 5 ]; then
        echo -e "\033[31mError: Password must be at least 5 characters long!\033[0m"
        exit 1
    fi
    if ! [[ "${NEW_PASSWORD}" =~ ^[a-zA-Z0-9@#_.!+-]+$ ]]; then
        echo -e "\033[31mError: Password can only contain letters, numbers, symbols: @ # _ - + . !\033[0m"
        exit 1
    fi
    Set_Env ADMIN_PASSWORD "${NEW_PASSWORD}"
    echo -e "Ferropost administrator password has been updated. Restarting container, please wait..."
    sleep 3
    Restart_Core
    # Display login information
    bash ferropost.sh default

}


# Turn two-step sign-in to the console off: the phone and the recovery codes
# are gone. Whoever can run this has the server anyway.
TWO_STEP_OFF() {
    local answer
    read -r -p "Sign in to the console with the password only from now on? (yes/no): " answer
    [ "${answer}" = "yes" ] || { echo "Cancelled!"; exit 1; }
    echo "DELETE FROM account_two_step;" | Psql -q >/dev/null || Red_Error "Two-step sign-in is still on, see the message above."
    echo -e "\033[32mTwo-step sign-in is off.\033[0m Turn it on again in the console under its settings."
}


# Modify Safe entrance
MODIFY_SAFE_ENTRANCE() { 

    NEW_ENTRANCE="$2"
    if [ -z "${NEW_ENTRANCE}" ]; then
        read -p "Please enter the new Ferropost security entrance path (minimum 5 characters): " NEW_ENTRANCE
    fi
    if [ -z "${NEW_ENTRANCE}" ]; then
        echo -e "\033[31mError: Security entrance path is required!\033[0m"
        exit 1
    fi
    if [ ${#NEW_ENTRANCE} -lt 5 ]; then
        echo -e "\033[31mError: Security entrance path must be at least 5 characters long!\033[0m"
        exit 1
    fi
    if ! [[ "${NEW_ENTRANCE}" =~ ^[a-zA-Z0-9]+$ ]]; then
        echo -e "\033[31mError: Security entrance path can only contain letters and numbers!\033[0m"
        exit 1
    fi
    Set_Env SafePath "${NEW_ENTRANCE}"
    echo -e "Ferropost security entrance path has been updated. Restarting container, please wait..."
    sleep 3
    Restart_Core
    # Display login information
    bash ferropost.sh default
}

# Rebuild the Ferropost project
 REBUILD_PROJECT() {
    echo "Rebuilding Ferropost..."
    echo -e "\033[31mWarning: This operation will rebuild all containers, service will be unavailable during the rebuild process. \033[0m"
    read -p "Are you sure you want to continue? (yes/no): " NEW_REBUILD
    if [[ "$NEW_REBUILD" =~ ^(yes|y|Y)$ ]]; then
        sleep 3
        ${DOCKER_COMPOSE} down
        ${DOCKER_COMPOSE} up -d
        echo "Rebuild completed."
    else
        echo "Rebuild cancel."
    fi
 }

# Restart the Ferropost project
RESTART_PROJECT() {
    echo "Restarting Ferropost..."
    sleep 1
    ${DOCKER_COMPOSE} restart
}

# Stop the Ferropost project
STOP_PROJECT() {
    echo "Stop Ferropost..."
    sleep 1
    ${DOCKER_COMPOSE} stop
}

START_PROJECT() {
    echo "Start Ferropost..."
    sleep 1
    ${DOCKER_COMPOSE} up -d
}

DOWN_PROJECT() {
    echo "Stop all Ferropost services and delete all Ferropost containers..."
    sleep 3
    ${DOCKER_COMPOSE} down
}

# Restart the specified service
RESTART_SERVICE() { 
    SERVICE="$2"
    if [ -z "${SERVICE}" ]; then
        echo ""
        echo "Support input: postfix|core|dovecot|rspamd|redis|webmail|pgsql"
        read -p "Please enter service: " SERVICE
    fi

    GET_SERVICE_NAME "${SERVICE}"
    echo "Restarting ${SERVICE} service..."
    sleep 3
    ${DOCKER_COMPOSE} restart ${SERVICE_NAME}
}

RESTART_SERVICE_ADMIN() { 
    SERVICE="core"
    GET_SERVICE_NAME "${SERVICE}"
    echo "Restarting ${SERVICE} service..."
    sleep 3
    ${DOCKER_COMPOSE} restart ${SERVICE_NAME}
}

# Get container log 
GET_CONTAINER_LOG() { 
    CONTAINER="$2"
    if [ -z "${CONTAINER}" ]; then
        echo ""
        echo "Support input: postfix|core|dovecot|rspamd|redis|webmail|pgsql"
        read -p "Please enter container: " CONTAINER
    fi

    log_num="$3"
    follow=""

    if [ "$log_num" == "-f" ]; then
        follow="-f"
        log_num="$4"
    elif [ "$4" == "-f" ]; then
        follow="-f"
    fi

    if [[ "$log_num" =~ ^[0-9]+$ ]]; then
        log_num="${log_num}"
    else
        log_num=25
    fi

    GET_CONTAINER_ID "${CONTAINER}"
    if [ -z "${CONTAINER_ID}" ]; then
        Red_Error "ERROR: The ${CONTAINER} container does not exist, Please execute '${DOCKER_COMPOSE} up -d' to start Ferropost"
    fi
    docker logs ${follow} --tail="${log_num}" ${CONTAINER_ID}
}

# Get file log
GET_FILE_LOG() {
    NAME_FILE="$2"
    
    if [ -z "${NAME_FILE}" ]; then
        echo ""
        echo "Support input: postfix|core|core-access|core-error|dovecot|rspamd|fail2ban"
        read -p "Please enter name: " NAME_FILE
    fi

    log_num="$3"
    follow=""

    if [ "$log_num" == "-f" ]; then
        follow="-f"
        log_num="$4"
    elif [ "$4" == "-f" ]; then
        follow="-f"
    fi

    if [[ "$log_num" =~ ^[0-9]+$ ]]; then
        log_num="${log_num}"
    else
        log_num=25
    fi

    # Define log files
    declare -A LOG_FILES=(
        ["core"]="$(date +%Y-%m-%d).log"
        ["core-access"]="access-$(date +%Y%m%d).log"
        ["core-error"]="error-$(date +%Y%m%d).log"
        ["postfix"]="mail.log"
        ["dovecot"]="mail.log"
        ["rspamd"]="rspamd.log"
        ["fail2ban"]="fail2ban.log"
    )

    # Define log directory mapping 
    declare -A LOG_DIRS=(
        ["core"]="core"
        ["core-access"]="core"
        ["core-error"]="core"
        ["postfix"]="postfix"
        ["dovecot"]="dovecot"
        ["rspamd"]="rspamd"
        ["fail2ban"]="fail2ban"
    )

    # Check whether the service name is valid
    if [[ " ${!LOG_FILES[*]} " != *" ${NAME_FILE} "* ]]; then
        echo "How to use: $0 log_file core 100"
        Red_Error "Error: Invalid name. Please enter name: (postfix|core|core-access|core-error|dovecot|rspamd|fail2ban) "
    fi

    # Get log file name and directory
    LOG_FILE="${LOG_FILES[$NAME_FILE]}"
    LOG_DIR="${LOG_DIRS[$NAME_FILE]}"

    # The Ferropost core writes one daily log, logs/core/out/<date>.log
    # (named by UTC date); errors are its WARN and ERROR lines.
    if [[ "${NAME_FILE}" == "core" || "${NAME_FILE}" == "core-error" ]]; then
        CORE_LOG=$(ls -t logs/core/out/*.log 2>/dev/null | head -n 1)
        if [ -n "${CORE_LOG}" ] && [ ! -f "logs/${LOG_DIR}/${LOG_FILE}" ]; then
            if [ "${NAME_FILE}" == "core" ]; then
                tail ${follow} -n ${log_num} "${CORE_LOG}"
            elif [ -n "${follow}" ]; then
                tail -f -n 0 "${CORE_LOG}" | grep --line-buffered -E ' (WARN|ERROR) '
            else
                grep -E ' (WARN|ERROR) ' "${CORE_LOG}" | tail -n ${log_num}
            fi
            return
        fi
    fi

    # Check and display log files
    if [ -f "logs/${LOG_DIR}/${LOG_FILE}" ]; then
        tail ${follow} -n ${log_num} "logs/${LOG_DIR}/${LOG_FILE}"
    elif [ -f "data/logs/${LOG_DIR}/${LOG_FILE}" ]; then
        tail ${follow} -n ${log_num} "data/logs/${LOG_DIR}/${LOG_FILE}"
    else
        Red_Error "logs file does not exist!"
    fi
}

# Get service TOP 
GET_SERVICE_TOP() {

    SERVICE="$2"
    if [ -z "${SERVICE}" ]; then
        read -p "Please enter service: " SERVICE
    fi

    GET_SERVICE_NAME "${SERVICE}"
    ${DOCKER_COMPOSE} top ${SERVICE_NAME}
}

GET_SERVICE_TOP_ALL() {

    ${DOCKER_COMPOSE} top

}

GET_SERVICE_PS() {

    ${DOCKER_COMPOSE} ps

}

# Get containers status
GET_CONTAINER_STATUS() {
    CONTAINERS=("core" "postfix" "dovecot" "rspamd" "pgsql" "redis" "webmail")
        
    for cc in "${CONTAINERS[@]}"; do
        
        CONTAINER="${cc}"
        GET_CONTAINER_ID "${CONTAINER}"
                
        status=$(docker inspect --format='{{.State.Status}}' "${CONTAINER_ID}" 2>/dev/null)
        if [ "$status" = "running" ]; then
            echo -e "\033[32m ${CONTAINER} container is running\033[0m"
        else
            echo -e "\033[31m ${CONTAINER} container is not running. Status: ${status} \033[0m"
        fi
        
    done
}

CLEAR_OLD_IMAGE() {
    # Remove only outdated versions of images defined in docker-compose.yml

    # Check if docker-compose.yml exists
    if [ ! -f "docker-compose.yml" ]; then
        Red_Error "Error: docker-compose.yml file not found"      
    fi

    # Extract complete image names (including tags) defined in compose file
    COMPOSE_IMAGES=$(grep -oP 'image:\s*\Kferropost/[^"\s]+' docker-compose.yml | sort -u)

    # Check if any images were found
    if [ -z "${COMPOSE_IMAGES}" ]; then
        echo "Warning: No image definitions found in docker-compose.yml"
        exit 1
    fi

    # Get all local Docker images (excluding <none> images)
    ALL_IMAGES=$(docker images --format "{{.Repository}}:{{.Tag}}" | grep -v "<none>:<none>")

    # Find outdated images to remove
    IMAGES_TO_REMOVE=""

    while IFS= read -r compose_image; do
        # Extract image name (without tag)
        image_name=$(echo "${compose_image}" | awk -F: '{print $1}')
        
        # Extract tag defined in compose file
        compose_tag=$(echo "${compose_image}" | awk -F: '{print $2}')
        
        # Find all local images with the same name
        local_images=$(echo "${ALL_IMAGES}" | grep "^${image_name}:")
        
        # Filter images with different tags
        for local_image in ${local_images}; do
            local_tag=$(echo "${local_image}" | awk -F: '{print $2}')
            
            # If local tag differs from compose tag, add to removal list.
            # update.sh keeps the replaced core as "previous", to go back to.
            if [ "${local_tag}" != "${compose_tag}" ] && [ "${local_tag}" != "previous" ]; then
                IMAGES_TO_REMOVE="${IMAGES_TO_REMOVE} ${local_image}"
            fi
        done
    done <<< "${COMPOSE_IMAGES}"

    # Display results
    if [ -z "${IMAGES_TO_REMOVE}" ]; then
        echo ""
        echo "No outdated images found to remove"
        exit 0
    fi

    echo -e "\n--- Outdated images to remove ---"
    echo "${IMAGES_TO_REMOVE}" | tr ' ' '\n' | grep -v '^$'
    IMAGE_COUNT=$(echo "${IMAGES_TO_REMOVE}" | wc -w)
    echo -e "\nTotal: ${IMAGE_COUNT} outdated images to remove"

    # Ask for confirmation
    read -p "Remove these outdated images? (y/n): " confirm
    if [ "${confirm}" = "y" ] || [ "${confirm}" = "Y" ]; then
        sleep 5
        for image in ${IMAGES_TO_REMOVE}; do
            echo "Removing image: ${image}"
            docker rmi "${image}" || echo "Warning: Failed to remove ${image}"
        done
        echo "Outdated images removed successfully"
        echo -e "For deeper Docker system cleanup, ensure all containers to keep are running before executing:\n docker system prune"
    else
        echo "Operation cancelled"
    fi
}

# Turn off IP access whitelist restrictions
CANCEL_IP_WHITELIST_LIMIT() { 

    Set_Env IP_WHITELIST_ENABLE false
    echo -e "The Ferropost IP access whitelist Restrictions: Closed \n Restart the container, please wait..."
    sleep 3
    Restart_Core
}


# docker-compose.yml without the networks of the dedicated IPs. Postfix keeps
# its fixed address on the main network, main.cf sends from it.
Compose_Without_Multi_IP() {
    awk '
        { match($0, /^ */); indent = RLENGTH }
        skip && (NF == 0 || indent > depth) { next }
        { skip = 0 }
        /^ +[a-z]+-net-[0-9]+: *$/ { skip = 1; depth = indent; next }
        { print }
    ' "$1"
}

# What "Apply" in the console copies unchanged: everything but the networks at
# the end of the file and those of Postfix.
Compose_Without_Networks() {
    awk '
        NF == 0 { next }
        { match($0, /^ */); indent = RLENGTH }
        skip && indent > depth { next }
        { skip = 0 }
        /^networks:/ { skip = 1; depth = 0; next }
        /^ +postfix: *$/ && !postfix { postfix = 1; service = indent; print; next }
        postfix && indent <= service { postfix = 0 }
        postfix && /^ +networks: *$/ { skip = 1; depth = indent; next }
        { print }
    ' "$1"
}

APPLY_MULTI_IP() {
    echo "🚀 Starting multi-IP configuration application..."

    echo "📁 Current directory: $PWD_d"

    BACKUP_COMPOSE="docker-compose.yml.bak.$(date +%Y%m%d-%H%M%S)"
    ORIGINAL_COMPOSE="docker-compose.yml"
    ADDNETWORK_COMPOSE="docker-compose_addnetwork.yml"

    # ============ 1. Check if new compose file exists ============
    echo "🔍 Checking if docker-compose_addnetwork.yml exists..."
    if [ ! -f "${ADDNETWORK_COMPOSE}" ]; then
        Red_Error "❌ Error: ${ADDNETWORK_COMPOSE} file does not exist, please verify"
    fi
    # Written before an update, it would bring back the old services and images
    if [ "$(Compose_Without_Networks "${ORIGINAL_COMPOSE}")" != "$(Compose_Without_Networks "${ADDNETWORK_COMPOSE}")" ]; then
        Red_Error "❌ ${ADDNETWORK_COMPOSE} was made from another version of ${ORIGINAL_COMPOSE}. Apply the dedicated IPs in the console again, then rerun this command"
    fi

    # ============ 2. Backup and replace docker-compose.yml ============
    echo "🔄 Backing up and replacing docker-compose.yml"
    cp "$ORIGINAL_COMPOSE" "$BACKUP_COMPOSE" || Red_Error "❌ Failed to back up docker-compose.yml"
    echo "✅ Backup created as: $BACKUP_COMPOSE"
    # Until the database is changed too, any way out puts the old file back
    trap 'echo "⚠️ Rolling back docker-compose.yml..."; cp "$BACKUP_COMPOSE" "$ORIGINAL_COMPOSE"' EXIT
    # Copied, not moved: the command can be run again
    cp "$ADDNETWORK_COMPOSE" "$ORIGINAL_COMPOSE" || Red_Error "❌ Failed to replace docker-compose.yml"
    ${DOCKER_COMPOSE} config -q || Red_Error "❌ ${ADDNETWORK_COMPOSE} is not valid, see the message above"
    echo "✅ docker-compose.yml has been updated"

    # ============ 3. Send each domain through its own transport ============
    echo "🔄 Writing the sender rules of the dedicated IPs..."
    Psql -1 <<'SQL' || Red_Error "❌ The sender rules could not be written, please check the database container"
INSERT INTO bm_domain_smtp_transport (atype, domain, smtp_name)
SELECT DISTINCT ON (domain) 'dedicated_ip', '@' || domain, smtp_server_name
  FROM bm_multi_ip_domain
 WHERE active = 1 AND domain <> '' AND smtp_server_name <> ''
 ORDER BY domain, id DESC
ON CONFLICT (domain) DO UPDATE SET atype = EXCLUDED.atype, smtp_name = EXCLUDED.smtp_name;
UPDATE bm_multi_ip_domain SET status = 'applied' WHERE status <> 'applied';
SQL
    trap - EXIT
    echo "✅ Sender rules written"

    # ============ 4. Restart services ============
    echo "🔄 Restarting Ferropost services"
    if ! ${DOCKER_COMPOSE} down; then
        Red_Error "❌ docker-compose down failed"
    fi

    if ! ${DOCKER_COMPOSE} up -d; then
        Red_Error "❌ docker-compose up -d failed: docker-compose.yml has errors, please check"
    fi

    # Wait for services to start and check health status
    echo "🔄 Waiting for services to start..."
    sleep 5

    echo "📊 Checking service status..."
    ${DOCKER_COMPOSE} ps

    # Check if critical services are running properly
    CORE_STATUS=$(${DOCKER_COMPOSE} ps core --format "{{.State}}" 2>/dev/null || echo "missing")
    POSTFIX_STATUS=$(${DOCKER_COMPOSE} ps postfix --format "{{.State}}" 2>/dev/null || echo "missing")

    if [[ "$CORE_STATUS" != "running" || "$POSTFIX_STATUS" != "running" ]]; then
        echo "⚠️ Warning: Some critical services may not have started properly"
        echo "   Core status: $CORE_STATUS"
        echo "   Postfix status: $POSTFIX_STATUS"
        echo "💡 Please check 'docker compose logs' for details"
    fi

    # ============ 5. Execution Summary ============
    echo ""
    echo "🎉 =============== Execution Summary ==============="
    echo "✅ All operations completed! Services have been successfully restarted"
    echo "📁 Original configuration backed up as: $BACKUP_COMPOSE"
    echo "🔄 New configuration applied: $ORIGINAL_COMPOSE"
    echo "📋 Source configuration file preserved: $ADDNETWORK_COMPOSE"
    echo "🕐 Completion time: $(date '+%Y-%m-%d %H:%M:%S')"

    # Optional: Clean up old backups (keep latest 3)
    OLD_BACKUPS=$(find . -name 'docker-compose.yml.bak.*' -type f | wc -l)
    if [[ $OLD_BACKUPS -gt 3 ]]; then
        echo "🧹 Cleaning up old backup files (keeping latest 3)..."
        find . -name 'docker-compose.yml.bak.*' -type f | sort -r | tail -n +4 | xargs rm -f 2>/dev/null || true
    fi

    echo "========================================="
}


FIX_MULTI_IP() {
    echo "🔧 Starting multi-IP configuration fix..."

    echo "📁 Project directory: ${PWD_d}"

    # ============ 1. Remove the dedicated IP networks ============
    # Taken out of the current file: a backup can be older than the last
    # update and would bring back its services and images.
    CLEAN_COMPOSE=$(Compose_Without_Multi_IP docker-compose.yml)
    if [ -z "${CLEAN_COMPOSE}" ]; then
        Red_Error "❌ Failed to read docker-compose.yml"
    fi
    BEFORE_FIX=""
    if [ "${CLEAN_COMPOSE}" == "$(cat docker-compose.yml)" ]; then
        echo "⚠️ No dedicated IP networks found in docker-compose.yml"

        read -p "Proceed with database cleanup operation? (y/n): " continue_cleanup
        if [[ "$continue_cleanup" != "y" && "$continue_cleanup" != "Y" ]]; then
            echo "❌ Operation cancelled"
            exit 1
        fi
    else
        echo "🔄 Removing the dedicated IP networks from docker-compose.yml..."
        BEFORE_FIX="docker-compose.yml.before-fix.$(date +%Y%m%d-%H%M%S)"
        cp docker-compose.yml "${BEFORE_FIX}" || Red_Error "❌ Failed to back up docker-compose.yml"
        echo "${CLEAN_COMPOSE}" > docker-compose.yml
        if ${DOCKER_COMPOSE} config -q; then
            echo "✅ docker-compose.yml has been cleaned"
        else
            cp "${BEFORE_FIX}" docker-compose.yml
            Red_Error "❌ The cleaned docker-compose.yml is not valid, the file was left as it was"
        fi
    fi

    # ============ 2. Clean up multi-IP configurations in database ============
    echo "🗄️ Removing the sender rules of the dedicated IPs..."
    Psql -1 <<'SQL' || Red_Error "❌ The sender rules could not be removed, please check the database container. Run this command again to finish"
DELETE FROM bm_domain_smtp_transport WHERE atype = 'dedicated_ip';
UPDATE bm_multi_ip_domain SET status = 'pending' WHERE status <> 'pending';
SQL
    echo "✅ Sender rules removed, all dedicated IPs are pending again"

    # ============ 3. Restart services ============
    echo "🔄 Restarting Ferropost services..."

    echo "🛑 Stopping services..."
    if ! ${DOCKER_COMPOSE} down; then
        echo "⚠️ Warning during service stop, continuing execution..."
    fi

    echo "🚀 Starting services..."
    if ! ${DOCKER_COMPOSE} up -d; then
        Red_Error "❌ Failed to start services, please check docker-compose.yml configuration"
    fi

    # Wait for services to start
    echo "⏳ Waiting for services to start..."
    sleep 5

    # Check service status
    echo "📊 Checking service status..."
    ${DOCKER_COMPOSE} ps

    # ============ 4. Execution Summary ============
    echo ""
    echo "🎉 =============== Fix Summary ==============="
    echo "✅ Multi-IP configuration fix completed!"
    if [ -n "${BEFORE_FIX}" ]; then
        echo "📁 Previous docker-compose.yml saved as: ${BEFORE_FIX}"
    fi
    echo "🚀 Services restarted"
    echo "🕐 Completion time: $(date '+%Y-%m-%d %H:%M:%S')"
    echo "========================================="

    echo ""
    echo "💡 Tips:"
    echo "   1. To reconfigure multi-IP, please re-run: ferropost.sh multi_ip"
    echo "   2. Suggest checking email sending functionality"
    echo "   3. If issues occur, check container logs: ferropost.sh l-c core"
}



# What a backup holds besides the database. Not the mail Postfix has still to
# send: putting it back would send it twice.
BACKUP_FILES=(.env ferropost.conf DBPASS_file.pl docker-compose.yml)
BACKUP_FOLDERS=(conf ssl core-data rspamd-data redis-data webmail-data vmail-data)

# The project's commit this checkout is made from, without local commits.
Upstream_Commit() {
    git -c safe.directory="${PWD_d}" merge-base HEAD origin/main 2>/dev/null ||
        git -c safe.directory="${PWD_d}" rev-parse HEAD
}

Free_KB() {
    df -Pk "$1" | awk 'NR == 2 { print $4 }'
}

# A path given on the command line, as seen from where the command was started.
Full_Path() {
    case "$1" in
        /*) echo "${1%/}" ;;
        *) echo "${START_DIR%/}/${1%/}" ;;
    esac
}

# Everything keeps running. The dump is the database at one moment; mail that
# comes in or is moved while the folders are read may be missing.
Backup() {
    local target folder folders=() database need

    umask 077
    if [ -n "$2" ]; then
        target=$(Full_Path "$2")
        mkdir -p "${target}" || Red_Error "ERROR: ${target} could not be made"
    else
        target="${PWD_d}/backup"
        mkdir -p "${target}" && chmod 700 "${target}" || Red_Error "ERROR: ${target} could not be made"
    fi

    database=$(Psql -tA <<< "SELECT pg_database_size(current_database()) / 1024;")
    [[ "${database}" =~ ^[0-9]+$ ]] || Red_Error "ERROR: The database does not answer. Start Ferropost first: ferropost start"
    for folder in "${BACKUP_FOLDERS[@]}"; do
        [ ! -d "${folder}/" ] || folders+=("${folder}")
    done
    # The size before compression: the backup is never larger
    need=$(($(du -skc "${folders[@]/%//}" 2>/dev/null | tail -n 1 | cut -f 1) + database))
    if [ "$(Free_KB "${target}")" -lt "${need}" ]; then
        Red_Error "ERROR: ${target} needs $((need / 1024 + 1)) MB of free space. Name a folder on another disk: ferropost backup /path/to/folder"
    fi

    # Named at the end: a folder ferropost-... is always complete
    BACKUP_TMP="${target}/.unfinished-${time}"
    mkdir "${BACKUP_TMP}" || Red_Error "ERROR: ${target} cannot be written to"
    trap 'rm -rf "${BACKUP_TMP}"' EXIT

    echo "Saving the database..."
    PGPASSWORD="${DBPASS}" docker exec -e PGPASSWORD "${PGSQL_CONTAINER_NAME}" \
        pg_dump -Fc -U "${DBUSER}" -d "${DBNAME}" > "${BACKUP_TMP}/database.dump" || Red_Error "ERROR: The database could not be saved"
    # What Redis holds only in memory so far
    GET_CONTAINER_ID redis
    REDISCLI_AUTH="${REDISPASS}" docker exec -e REDISCLI_AUTH "${CONTAINER_ID}" redis-cli SAVE > /dev/null 2>&1 ||
        echo "Redis did not save its data now, its last copy is used"
    for folder in "${folders[@]}"; do
        echo "Saving ${folder}..."
        tar --numeric-owner -czf "${BACKUP_TMP}/${folder}.tar.gz" -C "${folder}" .
        # 1: a file changed or went away while it was read, as mail does
        [ $? -le 1 ] || Red_Error "ERROR: ${folder} could not be saved"
    done
    for folder in "${BACKUP_FILES[@]}"; do
        [ ! -f "${folder}" ] || cp -p "${folder}" "${BACKUP_TMP}/" || Red_Error "ERROR: ${folder} could not be saved"
    done
    printf 'version=%s\nsize=%s\n' "$(Upstream_Commit)" "${need}" > "${BACKUP_TMP}/info" &&
        mv "${BACKUP_TMP}" "${target}/ferropost-${time}" || Red_Error "ERROR: The backup could not be finished"
    trap - EXIT

    echo -e "\033[32mBackup made: ${target}/ferropost-${time}\033[0m ($(du -sh "${target}/ferropost-${time}" | cut -f 1))"
    echo "It holds passwords, private keys and mail. Keep a copy on another machine, where nobody else can read it."
}

Restore_Failed() {
    Red_Error "ERROR: $1" "What was here before is in ${SAVED}." "Solve the problem and run the same command again."
}

# Moves what a folder holds into the folder SAVED. Its content only, the
# folder itself can be a link or a disk of its own.
Set_Aside() {
    [ -d "$1/" ] || return 0
    mkdir -p "${SAVED}/$1" && find "$1/" -mindepth 1 -maxdepth 1 -exec mv -t "${SAVED}/$1" -- {} +
}

Restore() {
    local backup dump folder="" file archive need version answer

    [ -n "$2" ] || Red_Error "How to use: ferropost restore <folder of a backup, or .dump file>"
    backup=$(Full_Path "$2")
    if [ -f "${backup}" ]; then
        dump="${backup}"
        need=$(du -sk postgresql-data | cut -f 1)
    elif [ -f "${backup}/database.dump" ] && [ -f "${backup}/info" ]; then
        folder="${backup}"
        dump="${folder}/database.dump"
        need=$(sed -n 's/^size=//p' "${folder}/info" | tr -dc 0-9)
    else
        Red_Error "ERROR: ${backup} is no backup"
    fi

    echo "Checking the backup..."
    [ "$(head -c 5 "${dump}")" = "PGDMP" ] || Red_Error "ERROR: ${dump} is no database dump"
    if [ -n "${folder}" ]; then
        for archive in "${folder}"/*.tar.gz; do
            gzip -t "${archive}" || Red_Error "ERROR: ${archive} is damaged"
        done
        version=$(sed -n 's/^version=//p' "${folder}/info" | tr -dc 0-9a-f)
        if [ "${version}" != "$(Upstream_Commit)" ]; then
            echo -e "\033[33mThe backup is from another version of Ferropost, its configuration may not fit this one.\033[0m"
            echo "Better answer n, change to that version, restore, and update afterwards (ferropost update):"
            echo "  cd '${PWD_d}' && git reset --hard ${version} && bash images.sh get"
            read -r -p "Restore into this version all the same? (y/n): " answer
            [ "${answer}" = "y" ] || exit 1
        fi
    fi
    # What is here now is kept, so both have to fit
    if [ "$(Free_KB .)" -lt "${need:-0}" ]; then
        Red_Error "ERROR: ${PWD_d} needs $((need / 1024 + 1)) MB of free space"
    fi

    SAVED="${PWD_d}/backup/before-restore-${time}"
    if [ -n "${folder}" ]; then
        echo "The database, mail, keys and settings of this server are replaced with those of the backup."
    else
        echo "The database is replaced with ${dump}."
    fi
    echo "What is here now is moved to ${SAVED}. All services stop meanwhile."
    read -r -p "Continue? (yes/no): " answer
    [ "${answer}" = "yes" ] || { echo "Cancelled!"; exit 1; }

    umask 077
    mkdir -p "${SAVED}" && chmod 700 backup || Red_Error "ERROR: ${SAVED} could not be made"
    ${DOCKER_COMPOSE} down || Red_Error "ERROR: The containers could not be stopped"

    if [ -n "${folder}" ]; then
        for archive in "${BACKUP_FOLDERS[@]}"; do
            [ -f "${folder}/${archive}.tar.gz" ] || continue
            echo "Restoring ${archive}..."
            Set_Aside "${archive}" || Restore_Failed "${archive} could not be moved away"
            mkdir -p "${archive}" && tar --numeric-owner -xpzf "${folder}/${archive}.tar.gz" -C "${archive}" ||
                Restore_Failed "${archive} could not be restored"
        done
        for file in .env ferropost.conf DBPASS_file.pl; do
            [ -f "${folder}/${file}" ] || continue
            [ ! -f "${file}" ] || cp -p "${file}" "${SAVED}/"
            cp -p "${folder}/${file}" "${file}" || Restore_Failed "${file} could not be restored"
        done
        # The database below is made with the names and password of the backup
        source ./.env
    fi

    echo "Restoring the database..."
    Set_Aside postgresql-data || Restore_Failed "The database could not be moved away"
    ${DOCKER_COMPOSE} up -d pgsql || Restore_Failed "The database did not start"
    # While it sets itself up, it does not answer on the network yet
    for _ in {1..90}; do
        docker exec "${PGSQL_CONTAINER_NAME}" pg_isready -q -h 127.0.0.1 && break
        sleep 2
    done
    PGPASSWORD="${DBPASS}" docker exec -i -e PGPASSWORD "${PGSQL_CONTAINER_NAME}" \
        pg_restore --single-transaction --no-owner -U "${DBUSER}" -d "${DBNAME}" < "${dump}" ||
        Restore_Failed "The database could not be restored"
    # Mail sent after the backup was made counts as waiting in it, and would
    # go out a second time.
    Psql -q -1 <<'SQL' || Restore_Failed "Waiting campaigns could not be paused"
UPDATE email_tasks SET pause = 1, task_process = 3 WHERE task_process IN (0, 1) AND pause = 0;
UPDATE api_mail_logs SET status = 3, error_message = 'Not sent: waiting when the backup was made' WHERE status IN (0, 1);
SQL

    if ! ${DOCKER_COMPOSE} up -d; then
        Red_Error "Everything is restored, but not every service started, see the messages above. On another server, check BIND_ADDRESS and the ports in ${PWD_d}/.env, then run: ferropost start"
    fi
    echo -e "\033[32mRestored.\033[0m See whether everything runs with: ferropost status"
    echo "Campaigns that were waiting or sending are paused: check who got them before you resume them."
    if [ -n "${folder}" ] && grep -qs 'ferropost-net-[0-9]' "${folder}/docker-compose.yml" && ! grep -q 'ferropost-net-[0-9]' docker-compose.yml; then
        echo "The backup used dedicated IPs: apply them in the console again, or remove them with: ferropost fix_multi_ip"
    fi
    echo "Delete ${SAVED} when you do not need it any more."
}


SHOW_HELP() {
        echo "Help Information:"
        echo "  default                   - Show Ferropost login default info: $0 default"
        echo "  update                    - Update Ferropost: $0 update"
        echo "  backup [folder]           - Save the database, mail, keys and settings, by default in backup/: $0 backup"
        echo "  restore <backup>          - Put a backup, or a database dump of an update, back: $0 restore backup/ferropost-..."
        echo "  change-port               - Modify Ferropost access management port: $0 change-port"
        echo "  change-tz                 - Modify Ferropost time zone: $0 change-tz"
        echo "  change-user               - Modify Ferropost Administrator user: $0 change-user"
        echo "  change-password           - Modify Ferropost Administrator password: $0 change-password"
        echo "  two-step-off              - Turn two-step sign-in off when the phone is lost: $0 two-step-off"
        echo "  change-safe-path          - Modify Ferropost security entrance path: $0 change-safe-path"
        echo "  change-apply-ssl-port     - Modify Ferropost apply ssl port: $0 change-apply-ssl-port"
        echo "  start                     - Start Ferropost: $0 start"
        echo "  stop                      - Stop Ferropost: $0 stop"
        echo "  restart                   - Restart Ferropost: $0 restart"
        echo "  status                    - Show Ferropost containers running status : $0 status"
        echo "  down                      - Stop and remove containers, networks: $0 down"
        echo "  rebuild                   - Rebuild all Ferropost containers: $0 rebuild"
        echo "  top                       - Show all Ferropost processes: $0 top"
        echo "  ps                        - Show all Ferropost containers: $0 ps"
        echo "  service-top               - Show processes of a specific Ferropost service: $0 s-t postfix"
        echo "  log-file <service>            - View logs of a specific service: $0 l-f postfix"
        echo "  log-container <container>     - View logs of a specific container: $0 l-c postfix"
        echo "  restart-service <service>     - Restart a specific service and its container: $0 r-s postfix"
        echo "  clear                     - Clear Ferropost old images: $0 clear"
        echo "  cancel-ip-limit           - Cancel IP access limit : $0 c-i-l"
        echo "  show-domain               - Show domain data."
        echo "  show-email                - Show email data."
        
        exit
}


case "$1" in
    h | -h | help | --help | -help)
        SHOW_HELP
        ;;
    default | info)
        Default_info
        ;;
    update)
        Update_Ferropost
        ;;
    backup)
        Backup "$@"
        ;;
    restore)
        Restore "$@"
        ;;
    add-domain)
        Init_Domain "$@"
        Add_Domain
        ;;
    del-domain)
        Init_Domain "$@"
        Del_Domain
        ;;
    add-email)
        Init_Email "$@"
        Add_Email
        ;;
    del-email)
        Init_Email "$@"
        Del_Email
        ;;
    show-domain)
        Select_Domain_data
        ;;
    show-email)
        Select_Email_data
        ;;
    show-record|show_dns_record)
        Init_Domain "$@"
        Domain_record
        ;;
    MODIFY_HTTP_PORT|modify_http_port|change-apply-ssl-port)
        MODIFY_HTTP_SSL_PORT "$@"
        ;;
    MODIFY_HTTPS_PORT|modify_https_port|change-port)
        MODIFY_HTTPS_PORT "$@"
        ;;
    MODIFY_TZ|modify_tz|change-tz)
        MODIFY_TZ "$@"
        ;;
    MODIFY_ADMIN_USERNAME|modify_user|change-user)
        MODIFY_ADMIN_USERNAME "$@"
        ;;
    MODIFY_ADMIN_PASSWORD|modify_password|change-password)
        MODIFY_ADMIN_PASSWORD "$@"
        ;;
    TWO_STEP_OFF|two-step-off)
        TWO_STEP_OFF
        ;;
    MODIFY_SAFE_ENTRANCE|modify_safe_path|change-safe-path)
        MODIFY_SAFE_ENTRANCE "$@"
        ;;
    REBUILD_PROJECT|rebuild_project|rebuild)
        REBUILD_PROJECT
        ;;
    RESTART_PROJECT|restart_project|restart)
        RESTART_PROJECT
        ;;
    START_PROJECT|start_project|start)
        START_PROJECT
        ;;
    STOP_PROJECT|stop_project|stop)
        STOP_PROJECT
        ;;
    GET_CONTAINER_STATUS|get_container_status|status)
        GET_CONTAINER_STATUS
        ;;
    DOWN_PROJECT|down_project|down)
        DOWN_PROJECT
        ;;
    RESTART_SERVICE|restart_service|restart-service|r-s)
        RESTART_SERVICE "$@"
        ;;
    GET_CONTAINER_LOG|log_container|log-container|l-c)
        GET_CONTAINER_LOG "$@"
        ;;
    GET_FILE_LOG|log_file|log-file|l-f)
        GET_FILE_LOG "$@"
        ;;
    GET_SERVICE_TOP|service_top|service-top|s-t)
        GET_SERVICE_TOP "$@"
        ;;
    GET_SERVICE_TOP_ALL|service_top_all|service-top-all|top)
        GET_SERVICE_TOP_ALL
        ;;    
    GET_SERVICE_PS|service-ps|ps)
        GET_SERVICE_PS
        ;;  
    RESTART_SERVICE_ADMIN|restart_service_admin|restart-service-admin|restart-admin)
        RESTART_SERVICE_ADMIN
        ;;
    clear)
    CLEAR_OLD_IMAGE
    ;;    
    cancel-ip-limit|c-i-l)
    CANCEL_IP_WHITELIST_LIMIT
    ;;  


    Domain_multi_send_IP|apply_multi_ip|multi_ip)
        APPLY_MULTI_IP
        ;;

    fix_multi_ip|fix-multi-ip)
        FIX_MULTI_IP
        ;;


    *)
        echo "=============== Ferropost CLI =================="
        echo "1) Restart Ferropost          2) View login info"
        echo ""
        echo "3) View running status          4) Stop Ferropost"
        echo ""
        echo "5) Start Ferropost            6) Restart manage only (mail unaffected)"
        echo ""
        echo "7) Change manage password       8) Change manage username"
        echo ""
        echo "9) Change secure entry          10) Change manage access port"
        echo ""
        echo "11) View all processes          12) Update Ferropost"
        echo ""
        echo "13) Cancel IP access limit          "
        echo ""
        echo "0) Exit      For more commands: help"
        echo "=================================================="
        read -p "Enter number to execute command [0-13]: " input  
        case ${input} in
        1)
            RESTART_PROJECT
            ;;
        2)
            Default_info
            ;;
        3)
            GET_CONTAINER_STATUS
            ;;
        4)
            STOP_PROJECT
            ;;
        5)
            START_PROJECT
            ;;
        6)
            RESTART_SERVICE_ADMIN
            ;;
        7)
            MODIFY_ADMIN_PASSWORD
            ;;
        8)
            MODIFY_ADMIN_USERNAME
            ;;
        9)
            MODIFY_SAFE_ENTRANCE
            ;;
        10)
            MODIFY_HTTPS_PORT
            ;;
        11)
            GET_SERVICE_TOP_ALL
            ;;
        12)
            Update_Ferropost
            ;;
        13)
            CANCEL_IP_WHITELIST_LIMIT
            ;;            
        help)
            SHOW_HELP
            ;;
        0 | * )
            echo "Cancelled!"
            exit
            ;;
        esac
        ;;
esac