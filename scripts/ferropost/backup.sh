#!/bin/bash
# Saving everything and putting it back. Loaded by ferropost.sh.

# What a backup holds besides the database. Not the mail Postfix has still to
# send: putting it back would send it twice.
BACKUP_FILES=(.env ferropost.conf DBPASS_file.pl docker-compose.yml)
BACKUP_FOLDERS=(conf ssl core-data rspamd-data redis-data webmail-data vmail-data)

# The project's commit this checkout is made from, without local commits.
Upstream_Commit() {
    git -c safe.directory="${PWD}" merge-base HEAD origin/main 2>/dev/null ||
        git -c safe.directory="${PWD}" rev-parse HEAD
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
    local target folder folders=() database need time
    time=$(date +%Y_%m_%d_%H_%M_%S)

    umask 077
    if [ -n "$2" ]; then
        target=$(Full_Path "$2")
        mkdir -p "${target}" || Red_Error "ERROR: ${target} could not be made"
    else
        target="${PWD}/backup"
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
            echo "  cd '${PWD}' && git reset --hard ${version} && bash images.sh get"
            read -r -p "Restore into this version all the same? (y/n): " answer
            [ "${answer}" = "y" ] || exit 1
        fi
    fi
    # What is here now is kept, so both have to fit
    if [ "$(Free_KB .)" -lt "${need:-0}" ]; then
        Red_Error "ERROR: ${PWD} needs $((need / 1024 + 1)) MB of free space"
    fi

    SAVED="${PWD}/backup/before-restore-$(date +%Y_%m_%d_%H_%M_%S)"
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
        Red_Error "Everything is restored, but not every service started, see the messages above. On another server, check BIND_ADDRESS and the ports in ${PWD}/.env, then run: ferropost start"
    fi
    echo -e "\033[32mRestored.\033[0m See whether everything runs with: ferropost status"
    echo "Campaigns that were waiting or sending are paused: check who got them before you resume them."
    if [ -n "${folder}" ] && grep -qs 'ferropost-net-[0-9]' "${folder}/docker-compose.yml" && ! grep -q 'ferropost-net-[0-9]' docker-compose.yml; then
        echo "The backup used dedicated IPs: apply them in the console again, or remove them with: ferropost fix_multi_ip"
    fi
    echo "Delete ${SAVED} when you do not need it any more."
}
