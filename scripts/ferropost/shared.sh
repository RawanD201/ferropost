#!/bin/bash
# What several commands use: the services, the database, .env and the core. Loaded by ferropost.sh.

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
