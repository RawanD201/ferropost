#!/bin/bash
# The administrator's login. Loaded by ferropost.sh.

Default_info() {

    local ipv4_address ipv6_address rest
    ipv4_address=$(Public_IPv4)
    # The ports are opened on IPv6 only with an IPv6 address in BIND_ADDRESS
    if [[ "${BIND_ADDRESS}" == "["* ]]; then
        ipv6_address=$(curl -6 -sSf --connect-timeout 10 -m 15 https://ifconfig.me 2>/dev/null)
        [[ $ipv6_address =~ ^([0-9a-fA-F]{0,4}:){1,7}[0-9a-fA-F]{0,4}$ ]] || ipv6_address=""
    fi
    if [ -z "${ipv4_address}${ipv6_address}" ]; then
        ipv4_address="SERVER_IP"
        echo -e "\033[33mFailed to obtain Internet IP, please use the server Internet IP+PORT to access.\033[0m"
    fi

    echo -e "=================================================================="
    echo -e "\033[32mFerropost default info!\033[0m"
    echo -e "=================================================================="
    rest="/${SafePath:-}"
    [ "${HTTPS_PORT}" = "443" ] || rest=":${HTTPS_PORT}${rest}"
    if [ -n "${FERROPOST_HOSTNAME}" ] && [ "${FERROPOST_HOSTNAME}" != "mail.example.com" ]; then
        echo "Ferropost Domain Address:        https://${FERROPOST_HOSTNAME}${rest}"
    fi
    [ -z "${ipv6_address}" ] || echo "Ferropost Internet IPv6 Address: https://[${ipv6_address}]${rest}"
    [ -z "${ipv4_address}" ] || echo "Ferropost Internet IPv4 Address: https://${ipv4_address}${rest}"
    echo "Ferropost Internal Address:      https://$(Local_IPv4)${rest}"

    echo -e "Username: ${ADMIN_USERNAME} \nPassword: ${ADMIN_PASSWORD}"
    echo -e "\033[33mWarning:\033[0m"
    echo -e "\033[33mIf you cannot access the Ferropost, \033[0m"
    echo -e "\033[33mrelease the following port ${SMTP_PORT}|${SMTPS_PORT}|${SUBMISSION_PORT}|${POP_PORT}|${IMAP_PORT}|${IMAPS_PORT}|${POPS_PORT}|${HTTP_PORT}|${HTTPS_PORT} in the security group\033[0m"
    echo -e "=================================================================="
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
