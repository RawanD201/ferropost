#!/bin/bash
PATH=/bin:/sbin:/usr/bin:/usr/sbin:/usr/local/bin:/usr/local/sbin:~/bin
export PATH

CONTAINER_PROJECT_NAME=ferropost
PGSQL_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-pgsql-1"
DOVECOT_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-dovecot-1"
POSTFIX_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-postfix-1"
RSPAMD_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-rspamd-1"
TIME=$(date +%Y_%m_%d_%H_%M_%S)
# The commit and the images to go back to, while an update has not succeeded
ROLLBACK_FILE=backup/.rollback

PWD_d=$(pwd)

if [ $(whoami) != "root" ];then
    echo -e "Non-root install, please try the following solutions: \n   1.Please switch to root user install \n   2.Try executing the following install commands: \n     sudo bash $0 $*"
    exit 1
fi

if [ ! -d ".git" ]; then
    ls -al
    echo "The .git does not exist, Cannot continue operation, Please operate in the project directory."
    exit 1
fi

if [ ! -s ".env" ]; then
    ls -al
    echo " The .env file does not exist. Please check whether Ferropost is installed? Please operate in the project directory."
    exit 1
fi

. .env
if [ -z "${DBUSER}" ] || [ -z "${DBNAME}" ] || [ -z "${DBPASS}" ]; then
    echo "The obtained .env configuration exception is empty."   
    exit 1
fi


while [ ${#} -gt 0 ]; do
    case $1 in
        -h|--help)
            echo "Usage:  [options]"
            echo "Options:"
            echo "  --ours       Use merge strategy option "ours" to resolve conflicts in favor of non-Ferropost code (local changes override remote changes)."
            exit 0
            ;;
        --ours)
            GIT_MERGE_STRATEGY=ours
            shift 1
            ;;

    esac
    shift 1
done


Command_Exists() {
    command -v "$@" >/dev/null 2>&1
}

GetSysInfo(){
    if [ -s "/etc/redhat-release" ];then
        SYS_VERSION=$(cat /etc/redhat-release)
    elif [ -s "/etc/issue" ]; then
        SYS_VERSION=$(cat /etc/issue)
    fi
    SYS_INFO=$(uname -a)
    SYS_BIT=$(getconf LONG_BIT)
    MEM_TOTAL=$(free -m|grep Mem|awk '{print $2}')
    CPU_INFO=$(getconf _NPROCESSORS_ONLN)

    echo -e ${SYS_VERSION}
    echo -e Bit:${SYS_BIT} Mem:${MEM_TOTAL}M Core:${CPU_INFO}
    echo -e ${SYS_INFO}
    echo -e "Please screenshot the above error message and post to the https://github.com/RawanD201/ferropost/issues for help"

}


Red_Error(){
    echo '=================================================';
    printf '\033[1;31;40m%b\033[0m\n' "$@";
    GetSysInfo
    exit 1;
}

Bored_waiting(){
    w_time="$wait_time"
    msg="$wait_msg"
    progress="."
    for ((i=0; i<${w_time}; i++))
    do
        printf "$msg %-10s %d\r" "$progress" "$((i+1))"
        sleep 1

        if [ "$progress" == ".........." ]; then
            progress="."
        else
            progress+="."
        fi
    done
    printf "$msg %-10s %d\r" ".........." "$w_time"
    #echo ""
}

Docker_Start() {
    if Command_Exists docker || [ -f /lib/systemd/system/docker.service ]; then
        if Command_Exists systemctl; then
            # systemctl mask getty@tty1.service
            systemctl enable docker
            systemctl reset-failed docker.service
            systemctl start docker.service
            if [ "$?" != "0" ];then
                systemctl reset-failed docker.service
                systemctl restart docker.socket
                systemctl restart docker.service                
                if [ "$?" != "0" ];then
                    docker_status=$(systemctl status docker.service)
                    echo "$docker_status"
                    if [ -f /etc/docker/daemon.json ]; then
                        echo "/etc/docker/daemon.json file content:"
                        cat /etc/docker/daemon.json
                        echo -e "\033[33mRecommended check the above /etc/docker/daemon.json Are the file contents correct?\033[0m"
                    fi
                    # Wait for 100 seconds of animation
                    echo -e "\033[31m start docker service failed, maybe too fast to start\033[0m"
                    wait_msg="waiting 100 seconds to start docker service"
                    wait_time="100"
                    Bored_waiting
                    systemctl reset-failed docker.service
                    systemctl restart docker.service
                    if [ "$?" != "0" ];then
                        docker_status=$(systemctl status docker.service)
                        echo "$docker_status"
                        Red_Error "docker start failed" "Please try again later execute the restart docker command: systemctl restart docker.service (no content returns normal)" "Finally, re-execute install Ferropost"
                    fi
                fi
            fi
        else
            chkconfig --add docker
            chkconfig --level 2345 docker on
            service docker start
            if [ "$?" != "0" ];then
                service docker.service status
                cat /etc/docker/daemon.json
                Red_Error "docker start failed"
            fi
        fi
    else
        
        Red_Error "Docker is not installed"

    fi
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

# Downloads the images of the services named, again after a network failure.
Compose_Pull(){
    local try
    for try in 1 2 3 4; do
        ${DOCKER_COMPOSE} pull "$@" && return 0
        [ "${try}" -lt 4 ] || return 1
        echo "The download failed, trying again in $((try * 10)) seconds..."
        sleep $((try * 10))
    done
}

Docker_Compose_Check(){

    DOCKER_COMPOSE=$(Compose_Command)
    if [ -z "${DOCKER_COMPOSE}" ]; then
        Red_Error "ERROR: Docker Compose v2 does not exist (docker-compose 1.x is too old). Install the docker-compose-plugin package: https://docs.docker.com/compose/install/linux/"
    fi
}

Docker_Status_Check(){
    if Command_Exists docker ; then
        if Command_Exists systemctl; then
            docker_status=$(systemctl is-active docker)
            # Determine the running status of docker
            if [ "$docker_status" = "active" ]; then
                echo -e "\033[32m Docker is running \033[0m"
            else
                echo -e "\033[31m Docker Not running, starting... \033[0m"
                Docker_Start
            fi
        fi
    else
        Red_Error "The docker command does not exist, please check whether docker is installed."
    fi
}

# The full ID of the image a tag names; empty when there is none.
Image_Id(){
    docker image inspect --format '{{.Id}}' "$1" 2>/dev/null
}

# The full ID of the image a service's container runs; without a container
# (the stack is down), of the image it would start with.
Used_Image_Id(){
    local container
    container=$(${DOCKER_COMPOSE} ps -aq "$1" 2>/dev/null | head -n 1)
    # The core's name in installs made while the platform was called BillionMail.
    if [ -z "${container}" ] && [ "$1" = core ]; then
        container=$(docker ps -aq --filter label=com.docker.compose.service=core-billionmail | head -n 1)
    fi
    if [ -n "${container}" ]; then
        docker inspect --format '{{.Image}}' "${container}" 2>/dev/null
    else
        Image_Id "ferropost/$1:local"
    fi
}

# A dump of the database as the update finds it, in backup/. The last three
# are kept.
Dump_Database(){
    local container file
    container=$(${DOCKER_COMPOSE} ps -q pgsql 2>/dev/null | head -n 1)
    [ -n "${container}" ] || container=$(docker ps -q --filter label=com.docker.compose.service=pgsql-billionmail | head -n 1)
    if [ -z "${container}" ]; then
        echo -e "\033[33mThe database is not running: updating without a dump of it.\033[0m"
        return
    fi
    echo -e "Saving the database..."
    mkdir -p backup
    chmod 700 backup
    file="backup/database-${TIME}.dump"
    if ! (umask 077; PGPASSWORD="${DBPASS}" docker exec -e PGPASSWORD "${container}" pg_dump -Fc -U "${DBUSER}" -d "${DBNAME}" > "${file}"); then
        rm -f "${file}"
        Red_Error "ERROR: The database could not be saved, see the message above (is the disk full?). The running containers were left as they are, run the update again later."
    fi
    DUMP="${PWD_d}/${file}"
    ls -1 backup/database-*.dump | sort -r | tail -n +4 | xargs -r rm -f --
}

# Redis writes its data in the form of its own version, which an older one
# cannot read. When the update brings another version, the data as the old one
# left it stays in backup/, named after the commit to go back to.
Keep_Redis_Data(){
    local container file old new
    old=$(git show "${OLD_COMMIT}:docker-compose.yml" 2>/dev/null | sed -n 's/^ *image: *redis://p')
    new=$(sed -n 's/^ *image: *redis://p' docker-compose.yml)
    if [ -z "${old}" ] || [ "${old}" = "${new}" ]; then
        return
    fi
    file="backup/redis-${OLD_COMMIT:0:12}.rdb"
    # After an update that failed, the data may be the new version's already
    if [ -z "${UNFINISHED}" ] || [ ! -f "${file}" ]; then
        container=$(${DOCKER_COMPOSE} ps -q redis 2>/dev/null | head -n 1)
        if [ -n "${container}" ]; then
            REDISCLI_AUTH="${REDISPASS}" docker exec -e REDISCLI_AUTH "${container}" redis-cli SAVE > /dev/null ||
                echo -e "\033[33mRedis does not answer: keeping the data it saved last.\033[0m"
        fi
        [ -f redis-data/dump.rdb ] || return
        mkdir -p backup
        chmod 700 backup
        if ! (umask 077; cp redis-data/dump.rdb "${file}"); then
            rm -f "${file}"
            Red_Error "ERROR: The data of Redis could not be saved, see the message above (is the disk full?). The running containers were left as they are, run the update again later."
        fi
        ls -1 backup/redis-*.rdb | grep -vxF "${file}" | xargs -r rm -f --
    fi
    REDIS_COPY="${file}"
}

# Whether a service's container has been running for 30 seconds: one that
# fails at its start is restarted over and over.
Runs_Steadily(){
    local container status started
    container=$(${DOCKER_COMPOSE} ps -aq "$1" | head -n 1)
    [ -n "${container}" ] || return 1
    read -r status started <<< "$(docker inspect --format '{{.State.Status}} {{.State.StartedAt}}' "${container}")"
    [ "${status}" = "running" ] || return 1
    started=$(date -d "${started}" +%s) || return 1
    [ $(($(date +%s) - started)) -ge 30 ]
}

# Waits for the core to answer (at most 5 minutes, it may have to convert
# large tables first), then for every container to stay up (at most 3).
# FAILED names those that do not.
Check_Started(){
    local port container service limit
    FAILED=""
    port=$(sed -n 's/^HTTP_PORT=//p' .env | head -n 1 | tr -dc 0-9)
    limit=$((SECONDS + 300))
    while :; do
        container=$(${DOCKER_COMPOSE} ps -q core | head -n 1)
        if [ -n "${container}" ] && timeout 15 docker exec "${container}" curl -s -o /dev/null -m 10 "http://127.0.0.1:${port:-80}/api/languages/get" 2>/dev/null; then
            break
        fi
        if [ ${SECONDS} -ge ${limit} ]; then
            FAILED="core"
            break
        fi
        sleep 5
    done
    limit=$((SECONDS + 180))
    for service in $(${DOCKER_COMPOSE} config --services); do
        [ "${service}" != "${FAILED}" ] || continue
        until Runs_Steadily "${service}"; do
            if [ ${SECONDS} -ge ${limit} ]; then
                FAILED="${FAILED} ${service}"
                break
            fi
            sleep 5
        done
    done
    [ -z "${FAILED}" ]
}

# The commands that bring back the version before this update.
Show_Rollback(){
    local name
    if [ -n "${CONVERTED}" ]; then
        echo "This update converted the install from BillionMail, it cannot be undone with a few commands."
    else
        echo "To go back to the version before this update, run as root:"
        echo "  cd '${PWD_d}'"
        echo "  git reset --hard ${OLD_COMMIT}"
        for name in ${REPLACED}; do
            echo "  docker tag ferropost/${name}:previous ferropost/${name}:local"
        done
        if [ -n "${REDIS_COPY}" ]; then
            echo "  ${DOCKER_COMPOSE} stop redis && cp ${REDIS_COPY} redis-data/dump.rdb"
        fi
        echo "  ${DOCKER_COMPOSE} up -d --force-recreate && rm -f ${ROLLBACK_FILE}"
        if [ -n "${REDIS_COPY}" ]; then
            echo "The older Redis cannot read the data of the newer one, so it gets back its own. What the spam filter learned since the update is lost with that."
        fi
    fi
    if [ -n "${DUMP}" ]; then
        echo "The older version works with the database as it is now. Its state before the update is in"
        echo "  ${DUMP}"
        echo "and comes back with \"ferropost restore\" and this file name, without what happened since."
    fi
}

# Passwords and private keys are for root only (older installs left them
# readable by everyone). The containers read them as root. Git keeps a copy of
# the self-signed key that was in ssl-self-signed, so its folder is closed too.
Protect_Secrets(){
    local file
    for file in .env ferropost.conf billionmail.conf DBPASS_file.pl env_[0-9]* backup/env_* backup/*.conf_* ssl-self-signed/key.pem; do
        if [ -f "${file}" ]; then
            chmod 600 "${file}"
        fi
    done
    if [ -d "ssl" ]; then
        find ssl -type f -name '*key*.pem' -exec chmod 600 {} +
    fi
    # Roundcube's container writes the database password into these, readable
    # by everyone. Its web server's group (82) needs them.
    for file in webmail-data/config/config.inc.php webmail-data/config/config.docker.inc.php; do
        if [ -f "${file}" ]; then
            chgrp 82 "${file}" && chmod 640 "${file}"
        fi
    done
    # Nothing in here is for other users of the server: the sockets of the
    # services, logs, settings. The containers do not go through this folder.
    chmod o-rwx .
    chmod go-rwx .git
    # Mail, and logs with visitors' and contacts' data, should the main folder
    # be opened again.
    for file in vmail-data logs/core; do
        [ ! -d "${file}" ] || chmod o-rwx "${file}"
    done
}

# Installs made while the platform was still called BillionMail: the new
# compose file reads the host name under its new key. The old key stays until
# the old containers are gone, they still read it.
Rename_Settings(){
    local value
    if ! grep -q '^FERROPOST_HOSTNAME=' .env && value=$(grep '^BILLIONMAIL_HOSTNAME=' .env); then
        [ -z "$(tail -c 1 .env)" ] || echo >> .env
        echo "FERROPOST_HOSTNAME=${value#*=}" >> .env
    fi
}

# Removes the containers and networks of such an install and renames what the
# new ones look for. Data folders, the database and its login stay as they are.
Rename_Install(){
    local containers networks rule
    containers=$(docker ps -aq --filter label=com.docker.compose.project=billionmail)
    [ -n "${containers}" ] || grep -q '^BILLIONMAIL_HOSTNAME=' .env || return 0
    echo -e "Renaming the containers to Ferropost..."
    CONVERTED=1
    if [ -n "${containers}" ]; then
        docker stop -t 30 ${containers} > /dev/null
        docker rm ${containers} > /dev/null
    fi
    networks=$(docker network ls -q --filter label=com.docker.compose.project=billionmail)
    [ -z "${networks}" ] || docker network rm ${networks} > /dev/null

    sed -i '/^BILLIONMAIL_HOSTNAME=/d; s/^# BILLIONMAIL_HOSTNAME/# FERROPOST_HOSTNAME/' .env
    [ ! -f billionmail.conf ] || mv billionmail.conf ferropost.conf
    # The core finds its own blocks in master.cf by these markers.
    sed -i -E 's/^(# (BEGIN|END)) BILLIONMAIL /\1 FERROPOST /' conf/postfix/master.cf
    if [ -d conf/core/fail2ban ]; then
        find conf/core/fail2ban -type f -exec sed -i 's#/opt/billionmail/#/opt/ferropost/#g' {} +
    fi
    # The core adds its own again, under the new name.
    if Command_Exists iptables; then
        iptables -t nat -S POSTROUTING 2>/dev/null | grep -- '--comment billionmail-outbound' | sed 's/^-A /-D /' |
        while read -r rule; do
            iptables -t nat ${rule}
        done
    fi
    if [ "$(readlink /usr/bin/bm)" = "${PWD_d}/bm.sh" ]; then
        rm -f /usr/bin/bm
    fi
    rm -f /opt/PWD-Billion-Mail.txt core-data/billionmail_hostname.txt
}

Update_Ferropost(){

    if ! Command_Exists git ; then
        Red_Error "ERROR: git Command does not exist"
    fi

    BRANCH="main"

    if [ -f "update.sh" ]; then
        echo -e "Checking for update.sh script..."
        MD5_1="$(md5sum update.sh)"
        git fetch origin || Red_Error "ERROR: git fetch failed, see the message above. Nothing was updated and the running version was left as it is."
        git checkout "origin/${BRANCH}" update.sh
        MD5_2=$(md5sum update.sh)
        if [[ "${MD5_1}" != "${MD5_2}" ]]; then
            echo -e "\033[33m update.sh is changed, please run update.sh script again.\033[0m"
            chmod +x update.sh
            exit 1
        fi
    fi
    
    Protect_Secrets

    echo -e "\033[34m🚀 Committing current changes...\033[0m"
    # Set user.name and user.email if they are not set
    if [[ -z "$(git config user.name)" ]]; then
        git config user.name Ferropost
    fi
    if [[ -z "$(git config user.email)" ]]; then
        git config user.email ferropost@localhost
    fi
    # Commit current changes
    git add -u
    git commit -am "Before update on ${TIME}"  > /dev/null
    OLD_COMMIT=$(git rev-parse HEAD)

    # The database, Redis and webmail images in use, to drop those replaced.
    local image images_before
    images_before=$(${DOCKER_COMPOSE} config --images 2>/dev/null | grep -v '^ferropost/')

    # Fetch remote updates
    echo -e "\033[34m🔍 Fetching remote updates...\033[0m"
    git fetch origin || Red_Error "ERROR: git fetch failed, see the message above. Nothing was updated and the running version was left as it is."

    # Merge changes
    echo -e "\033[34m🔄 Merging changes (strategy: ${GIT_MERGE_STRATEGY:-theirs}, options: patience)...\033[0m"
    git config merge.defaultToUpstream true
    git merge -X"${GIT_MERGE_STRATEGY:-theirs}" -Xpatience -m "After update on ${TIME}"

    GIT_MERGE_RETURN=$?
    case ${GIT_MERGE_RETURN} in
        128)
            echo -e "\033[31m❌ Critical Error: Detected local files conflicting with upstream repository\033[0m"
            echo -e "Please move these files to another location before updating:"
            git status
            exit 1
            ;;
        1)
            echo -e "\033[33m⚠️ Detected file conflicts, attempting automatic resolution...\033[0m"
            # Deleted on one side: the state is the first column, not part of a name.
            git diff --name-only --diff-filter=U -z | while IFS= read -r -d '' file; do
                git status --porcelain -- "${file}" | grep -qE '^(UD|DU) ' && rm -v -- "${file}"
            done
            git add -u
            git commit -m "After update on ${TIME}"  > /dev/null
            git checkout . 
            echo -e "\033[33m✅ Conflicts resolved automatically, If necessary, delete and recreate the file.\033[0m"
            ;;
        0)
            echo -e "\033[32m✅ Code update completed successfully.\033[0m"
            ;;
        *)
            echo -e "\033[31m❌ Unknown merge error encountered (code: ${GIT_MERGE_RETURN})\033[0m"
            echo -e "Please check the error message above and try again after resolving issues."
            exit 1
            ;;
    esac

    if  [ ! -s "docker-compose.yml" ]; then
        ls -al
        Red_Error "docker-compose.yml not found."
    fi

    Rename_Settings

    # Every image is fetched while the old containers keep serving: a failure
    # stops nothing. Those made from this code are left out here, images.sh
    # gets them.
    echo -e "Getting the latest images, please wait..."
    SERVICES=$(${DOCKER_COMPOSE} config --services | grep -vxF "$(bash images.sh names)")
    if [ -z "${SERVICES}" ] || ! Compose_Pull ${SERVICES}; then
        Red_Error "ERROR: Getting the database and webmail images failed, see the messages above. The running containers were left as they are, run the update again later."
    fi

    # The images for the code just merged are downloaded if published, else built.
    local name new_id kept_id
    local -A OLD_IMAGES=() KEPT_IMAGES=()
    for name in $(bash images.sh names); do
        OLD_IMAGES[${name}]=$(Used_Image_Id "${name}")
    done
    if ! DOCKER_COMPOSE="${DOCKER_COMPOSE}" bash images.sh get; then
        Red_Error "ERROR: Getting the Ferropost images failed, see the messages above. The running version was left as it is. A build downloads from Docker Hub, npm and crates.io, and needs a few GB of free disk and about 3 GB of free memory (add swap on a small server)."
    fi

    # The images this update replaces stay as ferropost/<name>:previous, to go
    # back to (Show_Rollback). Tagged before anything stops, so that an update
    # cut short cannot lose them. When the update before this one failed, what
    # worked last is from before that one: it wrote down what to go back to.
    REPLACED=""
    UNFINISHED=""
    REDIS_COPY=""
    if [ -s "${ROLLBACK_FILE}" ]; then
        UNFINISHED=1
        read -r OLD_COMMIT REPLACED < "${ROLLBACK_FILE}"
    fi
    for name in "${!OLD_IMAGES[@]}"; do
        new_id=$(Image_Id "ferropost/${name}:local")
        if [ -n "${OLD_IMAGES[${name}]}" ] && [ "${OLD_IMAGES[${name}]}" != "${new_id}" ]; then
            kept_id=$(Image_Id "ferropost/${name}:previous")
            if [[ " ${REPLACED} " == *" ${name} "* ]] && [ -n "${kept_id}" ]; then
                [ "${kept_id}" = "${OLD_IMAGES[${name}]}" ] || KEPT_IMAGES[${name}]=${OLD_IMAGES[${name}]}
                continue
            fi
            if [ "${kept_id}" != "${OLD_IMAGES[${name}]}" ] && [ "${kept_id}" != "${new_id}" ]; then
                KEPT_IMAGES[${name}]=${kept_id}
            fi
            docker tag "${OLD_IMAGES[${name}]}" "ferropost/${name}:previous"
            REPLACED="${REPLACED} ${name}"
        fi
    done

    ${DOCKER_COMPOSE} config -q || Red_Error "ERROR: docker-compose.yml or .env is not valid, see the message above. The running containers were left as they are."
    Dump_Database
    Keep_Redis_Data
    (umask 077; mkdir -p backup; echo "${OLD_COMMIT} ${REPLACED}" > "${ROLLBACK_FILE}")

    echo -e "Stop Ferropost, please wait..."
    sleep 3
    ${DOCKER_COMPOSE} down
    Rename_Install
    # Dovecot 2.3's copy of the database password.
    rm -f conf/dovecot/conf.d/dovecot-sql.conf.ext
    # Its files left with the merge, nothing uses it any more.
    rmdir ssl-self-signed 2> /dev/null

    echo -e "Starting Ferropost, please wait..."
    ${DOCKER_COMPOSE} up -d
    UP_RETURN=$?
    if [ ${UP_RETURN} -eq 0 ]; then
        echo -e "Checking that everything runs, this can take a few minutes..."
        Check_Started || UP_RETURN=1
    fi
    if [ ${UP_RETURN} -eq 0 ]; then
        echo -e "\033[32m✅ Started successfully, update completed.\033[0m"
        rm -f "${ROLLBACK_FILE}"
        # The images kept by the update before are dropped.
        for name in "${!KEPT_IMAGES[@]}"; do
            [ -z "${KEPT_IMAGES[${name}]}" ] || docker image rm "${KEPT_IMAGES[${name}]}" > /dev/null 2>&1
        done
        for image in $(comm -23 <(sort -u <<< "${images_before}") <(${DOCKER_COMPOSE} config --images | sort -u)); do
            docker image rm "${image}" > /dev/null 2>&1
        done
    else
        echo -e "\033[31m❌ The code was updated, but Ferropost does not run as it should.${FAILED:+ Not working: ${FAILED# }.}\033[0m"
        echo "See why with: ${DOCKER_COMPOSE} logs --tail 50 ${FAILED# }"
        echo "Start it again after solving the problem with: ${DOCKER_COMPOSE} up -d"
        Show_Rollback
    fi

    [ ! -d "/opt" ] && mkdir /opt
    echo "${PWD_d}" > /opt/ferropost-dir
    ln -sf "${PWD_d}/ferropost.sh" /usr/bin/ferropost
    chmod +x "${PWD_d}/ferropost.sh"

}

Update_config() { 

    if ! grep -q "^RETENTION_DAYS=" .env; then
        echo "" >> .env
        echo "# Number of days to keep log backup" >> .env
        echo "RETENTION_DAYS=7" >> .env
    fi
    # The same text is in install.sh.
    if ! grep -q "^BIND_ADDRESS=" .env; then
        cat << EOF >> .env

# The server's address the mail and console ports are opened on. 0.0.0.0: all
# its IPv4 addresses. An IPv6 address in brackets, [::] for all, opens them on
# IPv6 only, and Docker then shows every client with one internal address:
# password guessing is not stopped, and SPF and the IP whitelist cannot work.
BIND_ADDRESS=0.0.0.0
EOF
    fi

}


echo "
+-----------------------------------------------------------------------------
| You are updating Ferropost. This operation will pull the latest code from 
| GitHub's main branch and rebuild the containers.
|
| The database is saved in backup/ first. For a full backup: ferropost backup
| If you have made any modifications, please back them up first. 
| This operation may overwrite your changes.
+-----------------------------------------------------------------------------
"

while [ "$go" != 'y' ] && [ "$go" != 'n' ]; do
	read -p "Are you sure want to update Ferropost. All containers will be stopped? (y/n): " go;
done

if [ "$go" == 'n' ];then
  exit;
fi

Docker_Compose_Check
    
Docker_Status_Check

Update_Ferropost

Update_config

exit ${UP_RETURN}
