#!/bin/bash
# What install.sh, update.sh and ferropost.sh share. They load this file from
# the checkout they are in.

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

# Ends the script with a message. With REPORT_SYSTEM, which installing and
# updating set, it also shows what a report of the problem needs.
Red_Error(){
    echo '=================================================';
    printf '\033[1;31;40m%b\033[0m\n' "$@";
    [ -z "${REPORT_SYSTEM}" ] || GetSysInfo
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
}

Docker_Start() {
    if Command_Exists docker || [ -f /lib/systemd/system/docker.service ]; then
        if Command_Exists systemctl; then
            grep docker /etc/group >/dev/null 2>&1 || groupadd docker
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

# The lines about BIND_ADDRESS in .env.
Bind_Address_Setting(){
    cat << EOF
# The server's address the mail and console ports are opened on. 0.0.0.0: all
# its IPv4 addresses. An IPv6 address in brackets, [::] for all, opens them on
# IPv6 only, and Docker then shows every client with one internal address:
# password guessing is not stopped, and SPF and the IP whitelist cannot work.
BIND_ADDRESS=0.0.0.0
EOF
}

# This server's address on the internet; nothing when it cannot be found.
Public_IPv4(){
    local url answer
    for url in https://ifconfig.me/ip https://api.ipify.org; do
        answer=$(curl -4 -sSf --connect-timeout 10 -m 15 "${url}" 2>/dev/null)
        if [[ ${answer} =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}$ ]]; then
            echo "${answer}"
            return
        fi
    done
}

# Its address in the network it is in.
Local_IPv4(){
    ip addr | grep -E -o '[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}' | grep -E -v "^127\.|^255\.|^0\." | head -n 1
}

# Makes `ferropost` a command that works in every folder.
Link_Command(){
    mkdir -p /opt
    pwd > /opt/ferropost-dir
    ln -sf "$(pwd)/ferropost.sh" /usr/bin/ferropost
    chmod +x ferropost.sh
}
