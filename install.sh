#!/bin/bash
PATH=/bin:/sbin:/usr/bin:/usr/sbin:/usr/local/bin:/usr/local/sbin:~/bin
export PATH

DBNAME=ferropost
DBUSER=ferropost
DBPASS=
BIND_ADDRESS=0.0.0.0
SMTP_PORT=25
SMTPS_PORT=465
SUBMISSION_PORT=587
IMAP_PORT=143
IMAPS_PORT=993
POP_PORT=110
POPS_PORT=995
REDIS_PORT=127.0.0.1:26379
SQL_PORT=127.0.0.1:25432
HTTP_PORT=80
HTTPS_PORT=443
# $1 random letters and digits
Random_String() {
    LC_ALL=C tr -dc A-Za-z0-9 < /dev/urandom 2> /dev/null | head -c "$1"
}
SafePath=$(Random_String 8)
REDISPASS=$(Random_String 32)
ADMIN_USERNAME=$(Random_String 8)
ADMIN_PASSWORD=$(Random_String 16)

# Everything below is relative to the checkout
cd "$(dirname "$(readlink -f "$0")")" || exit 1
PWD_d=$(pwd)

CPU_architecture=$(uname -m)

# List of supported architectures
SUPPORTED_ARCHS=("x86_64" "aarch64")

# Check whether the current architecture is supported
if [[ ! " ${SUPPORTED_ARCHS[*]} " =~ " ${CPU_architecture} " ]]; then
    echo -e "\033[31mSorry, not support the ${CPU_architecture} architecture for install. \nPlease use the x86_64, aarch64 server architecture. \033[0m"
    exit 1
fi

is64bit=$(getconf LONG_BIT)
if [ "${is64bit}" != '64' ];then
    echo -e "\033[31m Sorry, Ferropost does not support 32-bit systems \033[0m"
    exit 1
fi


if [ "$(whoami)" != "root" ];then
    echo -e "Non-root install, please try the following solutions: \n   1.Please switch to root user install \n   2.Try executing the following install commands: \n     sudo bash $0 $*"
    exit 1
fi

while [ ${#} -gt 0 ]; do
    case $1 in
        -h|--help)
            echo "Usage:  [options]"
            echo "Options:"
            echo "  -d, --domain          Set Mail Server domain. eg: example.com"
            echo "  -t, --TZ              Set Time Zone. eg: America/Chicago"
            echo "   Time Zone See https://en.wikipedia.org/wiki/List_of_tz_database_time_zones for a list of timezones"
            echo "   Use a column named \"TZ identifier\" + note the column named \"Notes\""
            echo "eg: bash install.sh --domain example.com --TZ America/Chicago"
            exit 0
            ;;
        -d|--domain)
            FERROPOST_HOSTNAME=$2
            shift 1
            ;;
        -t|--TZ)
            FERROPOST_TIME_ZONE=$2
            shift 1
            ;;
    esac
    shift 1
done

if [ -f "billionmail.conf" ] || grep -qs '^BILLIONMAIL_HOSTNAME=' .env; then
    echo "This server was installed while Ferropost was called BillionMail. Convert it with: bash update.sh"
    exit 1
fi

# The settings of an earlier run stay: the database has its password, and
# links in mail already sent have its ports. Only missing keys are added.
KEPT_ENV=""
if [ ! -s ".env" ] && [ -s "ferropost.conf" ]; then
    (umask 077; cp ferropost.conf .env)
fi
if [ -s ".env" ]; then
    KEPT_ENV=1
    chmod 600 .env
    echo "Ferropost was set up here before: the settings in .env are kept."
    if [ -n "${FERROPOST_HOSTNAME}${FERROPOST_TIME_ZONE}" ]; then
        echo "--domain and --TZ change nothing now. Use the console's settings, and: bash ferropost.sh change-tz"
    fi
    FERROPOST_HOSTNAME=""
    TZ=""
    . ./.env
    FERROPOST_TIME_ZONE=${TZ}
elif [ -n "${FERROPOST_TIME_ZONE}" ] && [ -f /usr/share/zoneinfo/Etc/UTC ] && [ ! -f "/usr/share/zoneinfo/${FERROPOST_TIME_ZONE}" ]; then
    echo "Not a time zone: ${FERROPOST_TIME_ZONE}. Use a name such as America/Chicago."
    exit 1
fi

if [ -z "${FERROPOST_HOSTNAME}" ]; then
    FERROPOST_HOSTNAME="example.com"
fi
FERROPOST_HOSTNAME=${FERROPOST_HOSTNAME,,}
# Both values go into .env, which root's shell reads
if [ -z "${KEPT_ENV}" ] && [[ ! "${FERROPOST_HOSTNAME}" =~ ^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]([a-z0-9-]{0,61}[a-z0-9])$ ]]; then
    echo "Not a domain name: ${FERROPOST_HOSTNAME}"
    exit 1
fi

# Count number of dots in the domain
DOT_COUNT=$(echo "${FERROPOST_HOSTNAME}" | tr -cd '.' | wc -c)

# If only one dot, prepend "mail."
ADD_MAIL_FERROPOST_HOSTNAME="${FERROPOST_HOSTNAME}"
if [ "${DOT_COUNT}" -eq 1 ]; then
    ADD_MAIL_FERROPOST_HOSTNAME="mail.${FERROPOST_HOSTNAME}"
fi
[ -n "${KEPT_ENV}" ] || echo "Postfix myhostname configuration use: ${ADD_MAIL_FERROPOST_HOSTNAME}"

if [ -a /etc/timezone ]; then
    SYSTEM_TIME_ZONE=$(cat /etc/timezone)
elif [ -a /etc/localtime ]; then
    SYSTEM_TIME_ZONE=$(readlink /etc/localtime|sed -n 's|^.*zoneinfo/||p')
fi

FERROPOST_TIME_ZONE=${FERROPOST_TIME_ZONE:-${SYSTEM_TIME_ZONE:-America/New_York}}
if [[ ! "${FERROPOST_TIME_ZONE}" =~ ^[A-Za-z0-9_+/-]+$ ]]; then
    echo "Not a time zone: ${FERROPOST_TIME_ZONE}"
    exit 1
fi

DBPASS_file=DBPASS_file.pl
if [ -z "${DBPASS}" ] && [ -s "${DBPASS_file}" ]; then
    DBPASS=$(cat ${DBPASS_file})
fi
DBPASS=${DBPASS:-$(Random_String 32)}
if [ ! -s "${DBPASS_file}" ]; then
    (umask 077; echo "${DBPASS}" > ${DBPASS_file})
fi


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



# Lists the programs on the ports Ferropost needs, its own containers left
# out. A new install picks free ports for the console later.
Used_Ports(){
    local list own port ports
    if Command_Exists ss ; then
        list="ss"
    elif Command_Exists netstat ; then
        list="netstat"
    else
        echo "Neither ss nor netstat is installed, cannot check whether the ports are used" >&2
        return
    fi
    ports="${SMTP_PORT} ${SMTPS_PORT} ${SUBMISSION_PORT} ${IMAP_PORT} ${IMAPS_PORT} ${POP_PORT} ${POPS_PORT}"
    [ -z "${KEPT_ENV}" ] || ports="${ports} ${HTTP_PORT} ${HTTPS_PORT}"
    own=$(docker ps -q --filter label=com.docker.compose.project=ferropost 2>/dev/null |
        xargs -r docker inspect --format '{{range .NetworkSettings.Ports}}{{range .}} {{.HostPort}} {{end}}{{end}}' 2>/dev/null)
    for port in ${ports}; do
        [[ "${own}" == *" ${port} "* ]] && continue
        # A program on another address than ours is in nobody's way
        ${list} -ltnp 2>/dev/null | awk -v port=":${port}" -v bind="${BIND_ADDRESS}" '
            {
                start = length($4) - length(port)
                if (start < 1 || substr($4, start + 1) != port) next
                address = substr($4, 1, start)
                if (address ~ /^(\[::1\]|::1)$/ && bind !~ /^\[/) next
                if (bind == "0.0.0.0" || bind == "[::]" || address == bind || address ~ /^(\*|0\.0\.0\.0|\[::\]|::)$/) print
            }'
    done
}

# Stops before anything is downloaded when a port is taken.
Check_Ports(){
    local used
    used=$(Used_Ports)
    [ -n "${used}" ] || return 0
    echo "${used}"
    echo -e "\033[1;31mOther programs use ports Ferropost needs, see above.\033[0m"
    echo "Stop them for good (for example: systemctl disable --now postfix exim4), then run install.sh again."
    [ -z "${KEPT_ENV}" ] || echo "Or set other ports in .env."
    exit 1
}


LXC_install_tips (){
    # Check if it is in the lxc container
    System_Info=$(hostnamectl)
    check_container=$(echo "$System_Info" |grep "Chassis"|awk -F":" '{print $2}')
    if [[ "$check_container" =~ "container" ]];then
        echo -e "\033[33mInstalling in an LXC container,May not install properly. \nDocker may not be able to correctly obtain the number of CPU cores, \nwhich may cause the system to crash and cause high load when nginx is running. \nRecommended use VPS or physical machine for install.\033[0m"
        echo -e ""
        echo -e "\033[33mMust be turned on \"Unprivileged container\", \"nesting\". Otherwise the container cannot be started.\033[0m"
        echo "Please confirm whether continue install?"
        while [ "$lxc" != 'y' ] && [ "$lxc" != 'n' ]; do
            read -p "Please confirm whether in LXC container continue install? (y/n): " lxc;
        done

        if [ "$lxc" == 'n' ];then
            echo "Install canceled."
            exit;
        fi

        LXC_install="yes"
    fi
}


Get_Pack_Manager(){
	if [ -f "/usr/bin/yum" ] && [ -d "/etc/yum.repos.d" ]; then
		PM="yum"
	elif [ -f "/usr/bin/apt-get" ] && [ -f "/usr/bin/dpkg" ]; then
		PM="apt-get"		
	fi
}


Install_RPM_Pack(){
	yumPacks="wget curl tar gzip git openssl firewalld ca-certificates";
	yum install -y ${yumPacks}

	for yumPack in ${yumPacks}
	do
		rpmPack=$(rpm -q ${yumPack})
		packCheck=$(echo ${rpmPack}|grep not)
		if [ "${packCheck}" ]; then
			yum install ${yumPack} -y
		fi
	done
}

Install_Deb_Pack(){
    debPacks="wget curl tar gzip git openssl lsb-release ufw ca-certificates";
	apt-get update -y
	DEBIAN_FRONTEND=noninteractive apt-get install -y $debPacks --allow-downgrades --allow-remove-essential --allow-change-held-packages

	for debPack in ${debPacks}
	do
		packCheck=$(dpkg -l ${debPack})
		if [ "$?" -ne "0" ] ;then
			apt-get install -y $debPack
		fi
	done
}

Command_Exists() {
    command -v "$@" >/dev/null 2>&1
}

# Docker's own server, else (it is blocked in some networks) the first mirror
# that answers. The packages and their signing key come from it.
Docker_Download_Url_Check() {
    local host
    echo -e "Selecting download docker address source, please wait..."
    Default_Download_Url="https://download.docker.com"
    for host in download.docker.com mirrors.aliyun.com/docker-ce mirrors.tuna.tsinghua.edu.cn/docker-ce mirrors.ustc.edu.cn/docker-ce; do
        if curl -fsS --connect-timeout 5 -m 15 -o /dev/null "https://${host}/linux/ubuntu/gpg"; then
            Default_Download_Url="https://${host}"
            break
        fi
    done
    echo "${Default_Download_Url}"
}

Get_Distribution() {
    lsb_dist=""
    lsb_name=""

    if [ -r /etc/os-release ]; then
        lsb_dist="$(. /etc/os-release && echo "$ID")"
        lsb_name="$(. /etc/os-release && echo "$NAME")"
    fi
    echo "$lsb_dist $lsb_name"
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


Is_Darwin() {
    case "$(uname -s)" in
    *darwin*) true ;;
    *Darwin*) true ;;
    *) false ;;
    esac
}

# The codename of a Debian release the lists here do not know; empty if
# /etc/os-release does not say.
Debian_Codename() {
    [ -r /etc/os-release ] || return
    (
        . /etc/os-release
        case "$ID" in
        debian | raspbian) echo "$VERSION_CODENAME" ;;
        *) echo "$DEBIAN_CODENAME" ;;
        esac
    )
}

Check_Forked() {
    if Command_Exists lsb_release; then
        set +e
        lsb_release -a -u >/dev/null 2>&1
        lsb_release_exit_code=$?

        if [ "$lsb_release_exit_code" = "0" ]; then
            cat <<-EOF
You're using '$lsb_dist' version '$dist_version'.
EOF
            lsb_dist=$(lsb_release -a -u 2>&1 | tr '[:upper:]' '[:lower:]' | grep -E 'id' | cut -d ':' -f 2 | tr -d '[:space:]')
            dist_version=$(lsb_release -a -u 2>&1 | tr '[:upper:]' '[:lower:]' | grep -E 'codename' | cut -d ':' -f 2 | tr -d '[:space:]')
            cat <<-EOF
Upstream release is '$lsb_dist' version '$dist_version'.
EOF
        else
            if [ -r /etc/debian_version ] && [ "$lsb_dist" != "ubuntu" ] && [ "$lsb_dist" != "raspbian" ]; then
                if [ "$lsb_dist" = "osmc" ]; then
                    lsb_dist=raspbian
                else
                    lsb_dist=debian
                fi
                dist_version="$(sed 's/\/.*//' /etc/debian_version | sed 's/\..*//')"
                case "$dist_version" in
                13)
                    dist_version="trixie"
                    ;;
                12)
	                dist_version="bookworm"
                    ;;
                11)
                    dist_version="bullseye"
                    ;;
                10)
                    dist_version="buster"
                    ;;
                9)
                    dist_version="stretch"
                    ;;
                8)
                    dist_version="jessie"
                    ;;
                *)
                    codename="$(Debian_Codename)"
                    [ -n "$codename" ] && dist_version="$codename"
                    ;;
                esac
            fi
        fi
    fi
}


Docker_Check(){

    is_docker="0"
    if Command_Exists docker ; then
        is_docker="1"
    fi
    echo "docker command: $is_docker"

}

create_docker_yum_repo() {
    cat <<EOF >/etc/yum.repos.d/docker-ce.repo
[docker-ce-stable]
name=Docker CE Stable - \$basearch
baseurl=https://download.docker.com/linux/centos/\$releasever/\$basearch/stable
enabled=1
gpgcheck=1
gpgkey=https://download.docker.com/linux/centos/gpg

EOF
}


Docker_Install() {
    lsb_dist=$(Get_Distribution|awk -F " " '{print $1}')
    lsb_dist="$(echo "$lsb_dist" | tr '[:upper:]' '[:lower:]')"

    case "$lsb_dist" in
    ubuntu)
        if Command_Exists lsb_release; then
            dist_version="$(lsb_release --codename | cut -f2)"
        fi
        if [ -z "$dist_version" ] && [ -r /etc/lsb-release ]; then
            dist_version="$(. /etc/lsb-release && echo "$DISTRIB_CODENAME")"
        fi
        ;;
    debian | raspbian)
        dist_version="$(sed 's/\/.*//' /etc/debian_version | sed 's/\..*//')"
        case "$dist_version" in
        13)
            dist_version="trixie"
            ;;
        12)
            dist_version="bookworm"
            ;;
        11)
            dist_version="bullseye"
            ;;
        10)
            dist_version="buster"
            ;;
        9)
            dist_version="stretch"
            ;;
        8)
            dist_version="jessie"
            ;;
        *)
            codename="$(Debian_Codename)"
            [ -n "$codename" ] && dist_version="$codename"
            ;;
        esac
        ;;
    centos | rhel | sles | ol | tencentos | alinux | anolis | rocky | euleros | almalinux | opencloudos |openeuler |hce | kylin |uos | kylinsecos |amzn )
        if [ -z "$dist_version" ] && [ -r /etc/os-release ]; then
            dist_version="$(. /etc/os-release && echo "$VERSION_ID")"
        fi
        ;;
    *)
        if Command_Exists lsb_release; then
            dist_version="$(lsb_release --release | cut -f2)"
        fi
        if [ -z "$dist_version" ] && [ -r /etc/os-release ]; then
            dist_version="$(. /etc/os-release && echo "$VERSION_ID")"
        fi
        ;;
    esac

    Check_Forked

    case "$lsb_dist" in
    ubuntu | debian | raspbian)
        docker_gpg="/usr/share/keyrings/docker-archive-keyring.gpg"
        apt_repo_file="/etc/apt/sources.list.d/docker.list"
        pre_reqs="apt-transport-https ca-certificates curl wget"

        if ! command -v gpg >/dev/null; then
            pre_reqs="$pre_reqs gnupg"
        fi

        apt_repo="deb [arch=$(dpkg --print-architecture) signed-by=$docker_gpg] $Default_Download_Url/linux/$lsb_dist $dist_version stable"
        (
            DEBIAN_FRONTEND=noninteractive apt-get install -y $pre_reqs
            if [ -f $docker_gpg ] && [ -f $apt_repo_file ]; then
                rm -rf $docker_gpg
                rm -rf $apt_repo_file
            fi

            wget -qO - -t 5 -T 10 $Default_Download_Url/linux/$lsb_dist/gpg | gpg --dearmor --yes -o $docker_gpg
            chmod a+r $docker_gpg

            echo "$apt_repo" > $apt_repo_file
            apt-get update -y
        )
        pkg_version=""

        (
            pkgs="$pkgs docker-ce${pkg_version%=}"
            DEBIAN_FRONTEND=noninteractive apt-get install -y $pkgs docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
        )
        ;;
    centos | fedora | rhel | ol | tencentos | alinux | anolis | rocky | almalinux | opencloudos |openeuler |hce |uos |amzn )
        pkg_version=""

        yum_repo="$Default_Download_Url/linux/$lsb_dist/docker-ce.repo"
        if [ "$lsb_dist" == "ol" ] || [ "$lsb_dist" == "tencentos" ] || [ "$lsb_dist" == "alinux" ] || [ "$lsb_dist" == "anolis" ] || [ "$lsb_dist" == "opencloudos" ] || [ "$lsb_dist" == "openeuler" ] || [ "$lsb_dist" == "hce" ] || [ "$lsb_dist" == "uos" ] || [ "$lsb_dist" == "amzn" ] ; then
            yum_repo="$Default_Download_Url/linux/centos/docker-ce.repo"
        fi
        if [ "$lsb_dist" == "rocky" ] || [ "$lsb_dist" == "almalinux" ]; then
            yum_repo="$Default_Download_Url/linux/centos/docker-ce.repo"
        fi
        if [ "$lsb_dist" = "fedora" ]; then
            pkg_manager="dnf"
            config_manager="dnf config-manager"
            enable_channel_flag="--set-enabled"
            disable_channel_flag="--set-disabled"
            pre_reqs="dnf-plugins-core"
            pkg_suffix="fc$dist_version"
        else
            pkg_manager="yum"
            config_manager="yum-config-manager"
            enable_channel_flag="--enable"
            disable_channel_flag="--disable"
            pre_reqs="yum-utils"
            pkg_suffix="el"
        fi
    
        wget -O /etc/yum.repos.d/docker-ce.repo $yum_repo -t 5 -T 10
        if [ $? -ne "0" ]; then
            create_docker_yum_repo
        fi
        
        if ! grep -q "docker" /etc/yum.repos.d/docker-ce.repo; then
            create_docker_yum_repo
        fi

        sed -i "s|https://download.docker.com|$Default_Download_Url|g" /etc/yum.repos.d/docker-ce.repo
       
        lsb_name=$(Get_Distribution|awk -F " " '{print $3}')
        echo $lsb_name
        echo $lsb_dist
        if [ "$lsb_name" = "Stream" ]; then
            conflicting="--allowerasing"
        fi
        if [ "$lsb_name" = "rocky" ] || [ "$lsb_dist" = "euleros" ] || [ "$lsb_dist" = "almalinux" ];then
            conflicting="--allowerasing"
        fi

        if [ "$lsb_dist" = "openeuler" ];then
            openeuler_v=$(cat /etc/os-release |grep "VERSION=")
            if [[ $openeuler_v =~ "23.0" ]]; then
                
                sed -i "s|\$releasever|8|g" /etc/yum.repos.d/docker-ce.repo
                $pkg_manager makecache
                
            elif [[ $openeuler_v =~ "22.0" ]]; then
                sed -i "s|\$releasever|7|g" /etc/yum.repos.d/docker-ce.repo
                $pkg_manager makecache
            else
                if [ -f "/etc/os-release" ]; then
                    cat /etc/os-release
                fi
                echo "ERROR: not support this system yum auto install docker"
            fi
        fi

        # Amazon Linux
        if [ "$lsb_dist" = "amzn" ];then
            sed -i "s|\$releasever|8|g" /etc/yum.repos.d/docker-ce.repo
            $pkg_manager makecache
        fi

        # Huawei Cloud EulerOS 
        if [ "$lsb_dist" = "hce" ];then
            hce_v=$(. /etc/os-release && echo "$VERSION_ID")
            if [[ $hce_v =~ "2.0" ]]; then
                sed -i "s|\$releasever|8|g" /etc/yum.repos.d/docker-ce.repo
                $pkg_manager makecache
            else
                if [ -f "/etc/os-release" ]; then
                    cat /etc/os-release
                fi
                echo "ERROR: not support this system yum auto install docker"
            fi
        fi

        # OpenCloudOS 9.0
        if [ "$lsb_dist" = "opencloudos" ];then
            pkg_manager="yum"
            opencloudos_v=$(. /etc/os-release && echo "$VERSION_ID")
            if [[ $opencloudos_v =~ "9.0" ]]; then

                sed -i "s|\$releasever|8|g" /etc/yum.repos.d/docker-ce.repo
                $pkg_manager makecache
            fi
        fi

        if [ "$lsb_dist" = "uos" ];then
            pkg_manager="yum"
            uos_v=$(. /etc/os-release && echo "$VERSION_ID")
            uos_NAME=$(. /etc/os-release && echo "$NAME")
            if [[ $uos_v =~ "20" ]] && [[ "$uos_NAME" == "UOS Server Euler" ]]; then
            # UOS Server Euler 20 Install using the default source
                if [ -f /etc/yum.repos.d/docker-ce.repo ]; then
                    rm -f /etc/yum.repos.d/docker-ce.repo
                fi
                # Define to install docker using other commands
                install_docker="1"
                $pkg_manager makecache

                $pkg_manager install -y docker* --skip-broken

            elif [[ $uos_v =~ "20" ]]; then
                sed -i "s|\$releasever|8|g" /etc/yum.repos.d/docker-ce.repo

                # Define to install docker using other commands
                install_docker="1"

                $pkg_manager makecache

                $pkg_manager install -y docker-ce$pkg_version docker-ce-cli docker-buildx-plugin docker-compose-plugin


            else
                if [ -f "/etc/os-release" ]; then
                    cat /etc/os-release
                fi
                echo "ERROR: not support this system yum auto install docker"
            fi
        fi

        if [[ "$install_docker" != "1" ]]; then
        # 1 When docker is installed using other commands
            $pkg_manager makecache

            $pkg_manager install -y docker-ce$pkg_version docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin $conflicting

        fi
        ;;

    *)
        if [ -z "$lsb_dist" ]; then
            if Is_Darwin; then
                echo
                echo "ERROR: Unsupported operating system 'macOS'"
                echo
                exit 1
            fi
        fi
        echo
        Red_Error "ERROR: not support '$lsb_dist' this system auto install docker"
        ;;
    esac

    if ! Command_Exists docker ; then
        # A package source that does not work would break every later apt-get update
        [ -n "$apt_repo_file" ] && rm -f "$apt_repo_file"
        Red_Error "ERROR: Docker could not be installed from the packages of ${Default_Download_Url}, see the messages above." "Install Docker Engine and the Compose plugin as described on https://docs.docker.com/engine/install/ and run install.sh again."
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

    is_docker_compose="0"
    DOCKER_COMPOSE=$(Compose_Command)
    if [ -n "${DOCKER_COMPOSE}" ]; then
        is_docker_compose="1"
    fi
}

# Docker is there without Compose v2: add the plugin (its name in Docker's and
# in Ubuntu's packages), the engine stays as it is.
Docker_Compose_Install() {
    local package
    for package in docker-compose-plugin docker-compose-v2; do
        DEBIAN_FRONTEND=noninteractive ${PM} install -y ${package}
        Docker_Compose_Check
        [ "$is_docker_compose" == "1" ] && return
    done
}


# The ports sshd listens on: with the firewall up and one of them closed,
# nobody could log in any more.
Ssh_Ports() {
    local ports
    ports=$(sshd -T 2>/dev/null | awk '$1 == "port" { print $2 }')
    if [ -z "${ports}" ]; then
        ports=$(cat /etc/ssh/sshd_config /etc/ssh/sshd_config.d/*.conf 2>/dev/null | awk 'tolower($1) == "port" { print $2 }')
    fi
    echo 22 ${ports}
}

Set_Firewall() {
    local port ports
    ports=$(printf '%s\n' $(Ssh_Ports) 80 443 "${SMTP_PORT}" "${SMTPS_PORT}" "${SUBMISSION_PORT}" "${IMAP_PORT}" "${IMAPS_PORT}" \
        "${POP_PORT}" "${POPS_PORT}" "${HTTP_PORT}" "${HTTPS_PORT}" | sort -nu)
    if [ "${PM}" = "apt-get" ]; then
        if ! Command_Exists "ufw"; then
            apt-get install -y ufw
        fi
        if [ -f "/usr/sbin/ufw" ]; then
            for port in ${ports}; do
                ufw allow "${port}/tcp" >/dev/null 2>&1
            done
            echo y | ufw enable >/dev/null 2>&1
            ufw default deny >/dev/null 2>&1
            ufw reload
        fi
    elif [ -f "/etc/init.d/iptables" ]; then
        for port in ${ports}; do
            iptables -I INPUT -p tcp -m state --state NEW -m tcp --dport "${port}" -j ACCEPT
        done
        iptables -A INPUT -p icmp --icmp-type any -j ACCEPT
        iptables -A INPUT -s localhost -d localhost -j ACCEPT
        iptables -A INPUT -m state --state ESTABLISHED,RELATED -j ACCEPT
        iptables -P INPUT DROP
        service iptables save
        sed -i "s#IPTABLES_MODULES=\"\"#IPTABLES_MODULES=\"ip_conntrack_netbios_ns ip_conntrack_ftp ip_nat_ftp\"#" /etc/sysconfig/iptables-config
        iptables_status=$(service iptables status | grep 'not running')
        if [ "${iptables_status}" == '' ]; then
            service iptables restart
        fi
    else
        AliyunCheck=$(grep "Aliyun Linux" /etc/redhat-release)
        [ "${AliyunCheck}" ] && return
        if ! Command_Exists "firewall-cmd"; then
            yum install firewalld -y
        fi
        systemctl enable firewalld
        systemctl start firewalld
        firewall-cmd --set-default-zone=public >/dev/null 2>&1
        for port in ${ports}; do
            firewall-cmd --permanent --zone=public --add-port="${port}/tcp" >/dev/null 2>&1
        done
        firewall-cmd --reload
    fi
}


# Free ports for the console of a new install.
Find_Console_Ports(){
    Check_Port=$(ss -tlnp | grep -E ":(${HTTP_PORT})\b")
    if [ ! -z "${Check_Port}" ]; then
        HTTP_PORT=5678
        Check_Port=$(ss -tlnp | grep -E ":(${HTTP_PORT})\b")
    fi
    if [ ! -z "${Check_Port}" ]; then
        echo -e "${HTTP_PORT} Already used, random ports are being used"
        while true; do
        HTTP_PORT=$((RANDOM % 55535 + 10000))
        if ! ss -tln | grep -q ":${HTTP_PORT} "; then
            echo "${HTTP_PORT}"
            break
        fi
        done
    fi

    Check_Port22=$(ss -tlnp | grep -E ":(${HTTPS_PORT})\b")
    if [ ! -z "${Check_Port22}" ]; then
        HTTPS_PORT=5679
        Check_Port22=$(ss -tlnp | grep -E ":(${HTTPS_PORT})\b")
    fi
    if [ ! -z "${Check_Port22}" ]; then
        echo -e "${HTTPS_PORT} Already used, random ports are being used"
        while true; do
        HTTPS_PORT=$((RANDOM % 55535 + 10000))
        if ! ss -tln | grep -q ":${HTTPS_PORT} "; then
            echo "${HTTPS_PORT}"
            break
        fi
        done
    fi
}

# Adds a key an older .env does not have.
Add_Setting(){
    grep -q "^$1=" .env || printf '\n%s=%s\n' "$1" "$2" >> .env
}

Add_Missing_Settings(){
    local key
    for key in ADMIN_USERNAME ADMIN_PASSWORD SafePath DBNAME DBUSER DBPASS REDISPASS \
        SMTP_PORT SMTPS_PORT SUBMISSION_PORT IMAP_PORT IMAPS_PORT POP_PORT POPS_PORT REDIS_PORT SQL_PORT \
        HTTP_PORT HTTPS_PORT; do
        Add_Setting "${key}" "${!key}"
    done
    Add_Setting FERROPOST_HOSTNAME "${ADD_MAIL_FERROPOST_HOSTNAME}"
    Add_Setting TZ "${FERROPOST_TIME_ZONE}"
    Add_Setting IPV4_NETWORK 172.66.1
    Add_Setting FAIL2BAN_INIT y
    Add_Setting RETENTION_DAYS 7
    if ! grep -q '^BIND_ADDRESS=' .env; then
        printf '\n%s\n' "$(Bind_Address_Setting)" >> .env
    fi
}

# The same text is in update.sh.
Bind_Address_Setting(){
    cat << EOF
# The server's address the mail and console ports are opened on. 0.0.0.0: all
# its IPv4 addresses. An IPv6 address in brackets, [::] for all, opens them on
# IPv6 only, and Docker then shows every client with one internal address:
# password guessing is not stopped, and SPF and the IP whitelist cannot work.
BIND_ADDRESS=0.0.0.0
EOF
}

# Roundcube's container writes the database password into files everyone can
# read. Now for root and its web server's group (82); a later start keeps that.
Protect_Webmail(){
    local file
    for _ in {1..30}; do
        [ -s webmail-data/config/config.inc.php ] && [ -s webmail-data/config/config.docker.inc.php ] && break
        sleep 2
    done
    for file in webmail-data/config/config.inc.php webmail-data/config/config.docker.inc.php; do
        if [ -f "${file}" ]; then
            chgrp 82 "${file}" && chmod 640 "${file}"
        fi
    done
}

# Writes the settings of a new install.
Write_Settings(){
    # Passwords: for root only, before anything is written to them
    touch ferropost.conf .env
    chmod 600 ferropost.conf .env
    cat << EOF > ferropost.conf
# Default Ferropost Username password
ADMIN_USERNAME=${ADMIN_USERNAME}
ADMIN_PASSWORD=${ADMIN_PASSWORD}

# Manage Safe entrance
SafePath=${SafePath}

# FERROPOST_HOSTNAME configuration, Postfix myhostname configuration
FERROPOST_HOSTNAME=${ADD_MAIL_FERROPOST_HOSTNAME}

# pgsql NAME and USER and PASSWORD configuration

DBNAME=${DBNAME}
DBUSER=${DBUSER}
DBPASS=${DBPASS}

# REDIS PASSWORD configuration
REDISPASS=${REDISPASS}


## MAIL Ports
SMTP_PORT=${SMTP_PORT}
SMTPS_PORT=${SMTPS_PORT}
SUBMISSION_PORT=${SUBMISSION_PORT}
IMAP_PORT=${IMAP_PORT}
IMAPS_PORT=${IMAPS_PORT}
POP_PORT=${POP_PORT}
POPS_PORT=${POPS_PORT}
REDIS_PORT=${REDIS_PORT}
SQL_PORT=${SQL_PORT}

## Manage Ports
HTTP_PORT=${HTTP_PORT}
HTTPS_PORT=${HTTPS_PORT}

$(Bind_Address_Setting)

# Web deployment base path. Keep empty for root deployment.
# Set to /ferropost when embedding behind aaPanel path proxy.
WEB_BASE_PATH=

# Shared secret used by aaPanel to request trusted Ferropost SSO tokens.
# Keep empty to disable aaPanel SSO.
AAPANEL_SSO_SECRET=

# Time zone, a "TZ identifier" of
# https://en.wikipedia.org/wiki/List_of_tz_database_time_zones

TZ=${FERROPOST_TIME_ZONE}

# Default containers IPV4 intranet segment
IPV4_NETWORK=172.66.1

# Enable fail2ban Access restrictions, specify that the IP exceeds the access limit
FAIL2BAN_INIT=y

# Number of days to keep log backup
RETENTION_DAYS=7

EOF
    \cp -f ferropost.conf .env || Red_Error "ERROR: Failed to create the .env file"
}


# The console's and the mail services' certificate, until there is a real one.
Make_Certificate(){
    # Without it Dovecot would wait for one
    Command_Exists openssl || Red_Error "ERROR: openssl is missing, install it and run this script again."
    mkdir -p ssl
    # openssl keeps the mode of a file that exists
    touch ssl/key.pem && chmod 600 ssl/key.pem
    openssl req -x509 -newkey rsa:2048 -nodes -keyout ssl/key.pem -out ssl/cert.pem -sha256 -days 3650 \
        -subj "/C=US/ST=State/L=City/O=${FERROPOST_HOSTNAME}/OU=${FERROPOST_HOSTNAME}/CN=*.${FERROPOST_HOSTNAME}" ||
        Red_Error "ERROR: The certificate could not be made, see the message above."
}


Ferropost(){
    if [ -n "${KEPT_ENV}" ]; then
        Add_Missing_Settings
    else
        Find_Console_Ports
        Write_Settings
    fi
    if [ ! -s "ssl/cert.pem" ] || [ ! -s "ssl/key.pem" ]; then
        Make_Certificate
    fi

    [ ! -d "/opt" ] && mkdir /opt
    echo "${PWD_d}" > /opt/ferropost-dir
    ln -sf "${PWD_d}/ferropost.sh" /usr/bin/ferropost
    chmod +x "${PWD_d}/ferropost.sh"

    echo -e "Execute ${DOCKER_COMPOSE} up -d"
    if  [ ! -s "docker-compose.yml" ]; then
        ls -al
        Red_Error "docker-compose.yml not found."
    fi
    # Nothing in here is for other users of the server: the sockets of the
    # services, logs, settings. The containers do not go through this folder.
    chmod o-rwx .
    # Ferropost's own images are on no registry Compose knows: images.sh gets them.
    if ! Compose_Pull pgsql redis webmail; then
        Red_Error "ERROR: Downloading the PostgreSQL, Redis and Roundcube images from Docker Hub failed, see the messages above. Run install.sh again later."
    fi
    if ! DOCKER_COMPOSE="${DOCKER_COMPOSE}" bash images.sh get; then
        Red_Error "ERROR: Getting the Ferropost images (core, postfix, dovecot, rspamd) failed, see the messages above. Building them downloads from Docker Hub, Debian, rspamd.com, npm and crates.io, and needs a few GB of free disk and about 3 GB of free memory (add swap on a small server)."
    fi
    if ! ${DOCKER_COMPOSE} up -d; then
        echo ""
        echo -e "--------------------------------------------------"
        Used_Ports
        bash ferropost.sh status
        echo -e "\e[1;31mFerropost did not start, see the messages above.\e[0m Solve the problem and run install.sh again: it keeps the settings."
        exit 1
    fi
    Protect_Webmail
    echo -e "Ferropost installation completed successfully!"
}


Install_Main(){
    LXC_install_tips

    Check_Ports

    Get_Pack_Manager
    if [ "$PM" == "yum" ]; then
        Install_RPM_Pack
    else
        Install_Deb_Pack
    fi

    set +e
    Docker_Check
    Docker_Compose_Check
    
    if [ "$is_docker" != "1" ]; then
        Docker_Download_Url_Check
        Docker_Install
        Docker_Compose_Check
    fi

    if [ "$is_docker_compose" != "1" ]; then
        Docker_Compose_Install
        Docker_Compose_Check
        if [ "$is_docker_compose" != "1" ]; then
            Red_Error "ERROR: Docker Compose v2 could not be installed (docker-compose 1.x is too old)." "Install the Compose plugin as described on https://docs.docker.com/compose/install/linux/ and run install.sh again."
        fi
    fi
   
    Docker_Start

    Ferropost
    
    Set_Firewall
    
}


Install_Main

IPV4_ADDRESS="YOUR_SERVER_IPV4_ADDRESS"
for url in https://ifconfig.me/ip https://api.ipify.org; do
    answer=$(curl -sSf -4 --connect-timeout 10 -m 20 "${url}")
    if [[ ${answer} =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}$ ]]; then
        IPV4_ADDRESS=${answer}
        break
    fi
done
internal_ip=$(ip addr | grep -E -o '[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}' | grep -E -v "^127\.|^255\.|^0\." | head -n 1)
if [ ${HTTPS_PORT} = "443" ]; then
    echo -e "Ferropost Internet address: \e[1;33mhttps://${IPV4_ADDRESS}/${SafePath}\e[0m"
    echo -e "Ferropost Internal address: \e[1;33mhttps://${internal_ip}/${SafePath}\e[0m"
else
    echo -e "Ferropost Internet address: \e[1;33mhttps://${IPV4_ADDRESS}:${HTTPS_PORT}/${SafePath}\e[0m"
    echo -e "Ferropost Internal address: \e[1;33mhttps://${internal_ip}:${HTTPS_PORT}/${SafePath}\e[0m"
fi
echo -e "Username: \e[1;33m${ADMIN_USERNAME}\e[0m"
echo -e "Password: \e[1;33m${ADMIN_PASSWORD}\e[0m"
echo -e ""
echo -e "Tip: Use \e[33m ferropost \e[0m or \e[33mbash ferropost.sh\e[0m to View login info etc."
