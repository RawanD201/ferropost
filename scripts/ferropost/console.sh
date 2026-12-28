#!/bin/bash
# The console's address: its ports, its path, who may open it, and the time zone. Loaded by ferropost.sh.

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

# Turn off IP access whitelist restrictions
CANCEL_IP_WHITELIST_LIMIT() {

    Set_Env IP_WHITELIST_ENABLE false
    echo -e "The Ferropost IP access whitelist Restrictions: Closed \n Restart the container, please wait..."
    sleep 3
    Restart_Core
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
        cp -af postgresql-data/postgresql.conf "postgresql-data/postgresql.conf_$(date +%Y_%m_%d_%H_%M_%S)"
        sed -i "s|^log_timezone = .*|log_timezone = \'${NEW_TZ}\'|" postgresql-data/postgresql.conf
        sed -i "s|^timezone = .*|timezone = \'${NEW_TZ}\'|" postgresql-data/postgresql.conf
    fi

    echo -e "The Ferropost time zone has been modified to: ${NEW_TZ} \n Rebuild the container, please wait..."
    sleep 3
    ${DOCKER_COMPOSE} down
    ${DOCKER_COMPOSE} up -d

}
