#!/bin/bash
PATH=/bin:/sbin:/usr/bin:/usr/sbin:/usr/local/bin:/usr/local/sbin:~/bin
export PATH

CONTAINER_PROJECT_NAME=billionmail
PGSQL_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-pgsql-billionmail-1"
DOVECOT_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-dovecot-billionmail-1"
POSTFIX_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-postfix-billionmail-1"
RSPAMD_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-rspamd-billionmail-1"
TIME=$(date +%Y_%m_%d_%H_%M_%S)

PWD_d=`pwd`

if [ $(whoami) != "root" ];then
    echo -e "Non-root install, please try the following solutions: \n   1.Please switch to root user install \n   2.Try executing the following install commands: \n     sudo bash $0 $@"
    exit 1
fi

if [ ! -d ".git" ]; then
    ls -al
    echo "The .git does not exist, Cannot continue operation, Please operate in the project directory."
    exit 1
fi

if [ ! -s ".env" ]; then
    ls -al
    echo " The .env file does not exist. Please check whether BillionMail is installed? Please operate in the project directory."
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
            echo "  --ours       Use merge strategy option "ours" to resolve conflicts in favor of non-BillionMail code (local changes override remote changes)."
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
                        Red_Error "docker start failed" "Please try again later execute the restart docker command: systemctl restart docker.service (no content returns normal)" "Finally, re-execute install BillionMail"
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

# The full ID of the image the core container runs; without a container (the
# stack is down), of the image it would start with.
Core_Image_Id(){
    local container
    container=$(${DOCKER_COMPOSE} ps -aq core-billionmail 2>/dev/null | head -n 1)
    if [ -n "${container}" ]; then
        docker inspect --format '{{.Image}}' "${container}" 2>/dev/null
    else
        Image_Id ferropost/core:local
    fi
}

# Passwords and private keys are for root only (older installs left them
# readable by everyone). The containers read them as root. Git keeps a copy of
# the self-signed key, so its folder is closed too.
Protect_Secrets(){
    local file
    for file in .env billionmail.conf DBPASS_file.pl env_[0-9]* backup/env_* backup/billionmail.conf_* ssl-self-signed/key.pem; do
        if [ -f "${file}" ]; then
            chmod 600 "${file}"
        fi
    done
    if [ -d "ssl" ]; then
        find ssl -type f -name '*key*.pem' -exec chmod 600 {} +
    fi
    chmod go-rwx .git
}

Update_BillionMail(){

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
        git config user.name BillionMail
    fi
    if [[ -z "$(git config user.email)" ]]; then
        git config user.email BillionMail@BillionMail.com
    fi
    # Commit current changes
    git add -u
    git commit -am "Before update on ${TIME}"  > /dev/null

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
            git status --porcelain | grep -E "UD|DU" | awk '{print $2}' | xargs rm -v
            git add -A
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

    # Every image is fetched while the old containers keep serving: a failure
    # stops nothing. The core is left out here, only core-image.sh gets it.
    echo -e "Getting the latest images, please wait..."
    SERVICES=$(${DOCKER_COMPOSE} config --services | grep -vx core-billionmail)
    if [ -z "${SERVICES}" ] || ! ${DOCKER_COMPOSE} pull ${SERVICES}; then
        Red_Error "ERROR: Getting the mail service images failed, see the messages above. The running containers were left as they are, run the update again later."
    fi

    # The core image for the code just merged is downloaded if published, else
    # built.
    OLD_CORE_IMAGE=$(Core_Image_Id)
    if ! DOCKER_COMPOSE="${DOCKER_COMPOSE}" bash core-image.sh get; then
        Red_Error "ERROR: Getting the core image failed, see the messages above. The running version was left as it is. A build downloads from Docker Hub, npm and crates.io, and needs a few GB of free disk and about 2.5 GB of free memory (add swap on a small server)."
    fi

    # The core image this update replaces stays as ferropost/core:previous, so
    # going back is: docker tag ferropost/core:previous ferropost/core:local
    # && docker compose up -d. Tagged before anything stops, so that an update
    # cut short cannot lose it.
    NEW_CORE_IMAGE=$(Image_Id ferropost/core:local)
    KEPT_CORE_IMAGE=""
    if [ -n "${OLD_CORE_IMAGE}" ] && [ "${OLD_CORE_IMAGE}" != "${NEW_CORE_IMAGE}" ]; then
        KEPT_CORE_IMAGE=$(Image_Id ferropost/core:previous)
        docker tag "${OLD_CORE_IMAGE}" ferropost/core:previous
    fi

    echo -e "Stop BillionMail, please wait..."
    sleep 3
    ${DOCKER_COMPOSE} down

    echo -e "Starting BillionMail, please wait..."
    ${DOCKER_COMPOSE} up -d
    UP_RETURN=$?
    if [ ${UP_RETURN} -eq 0 ]; then
        echo -e "\033[32m✅ Started successfully, update completed.\033[0m"
        # The image kept by the update before is dropped.
        if [ -n "${KEPT_CORE_IMAGE}" ] && [ "${KEPT_CORE_IMAGE}" != "${OLD_CORE_IMAGE}" ] && [ "${KEPT_CORE_IMAGE}" != "${NEW_CORE_IMAGE}" ]; then
            docker image rm "${KEPT_CORE_IMAGE}" > /dev/null 2>&1
        fi
    else
        echo -e "\033[31m❌ The code was updated, but BillionMail did not start. Check the messages above and the container logs, then run: ${DOCKER_COMPOSE} up -d\033[0m"
    fi

    # Only the retired Go core kept this file up to date.
    rm -f core-data/billionmail_hostname.txt

    [ ! -d "/opt" ] && mkdir /opt
    echo "${PWD_d}" > /opt/PWD-Billion-Mail.txt
    ln -sf ${PWD_d}/bm.sh /usr/bin/bm
    chmod +x ${PWD_d}/bm.sh

}

Update_config() { 

    if ! grep -q "^RETENTION_DAYS=" .env; then
        echo "" >> .env
        echo "# Number of days to keep log backup" >> .env
        echo "RETENTION_DAYS=7" >> .env
    fi

}


echo "
+-----------------------------------------------------------------------------
| You are updating BillionMail. This operation will pull the latest code from 
| GitHub's main branch and rebuild the containers.
|
| If you have made any modifications, please back them up first. 
| This operation may overwrite your changes.
+-----------------------------------------------------------------------------
"

while [ "$go" != 'y' ] && [ "$go" != 'n' ]; do
	read -p "Are you sure want to update BillionMail. All containers will be stopped? (y/n): " go;
done

if [ "$go" == 'n' ];then
  exit;
fi

Docker_Compose_Check
    
Docker_Status_Check

Update_BillionMail

Update_config

exit ${UP_RETURN}
