#!/bin/bash
# What the services wrote down. Loaded by ferropost.sh.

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
