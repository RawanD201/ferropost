#!/bin/bash
PATH=/bin:/sbin:/usr/bin:/usr/sbin:/usr/local/bin:/usr/local/sbin:~/bin
export PATH

# The admin command (/usr/bin/ferropost)

CONTAINER_PROJECT_NAME=ferropost
PGSQL_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-pgsql-1"
RSPAMD_CONTAINER_NAME="${CONTAINER_PROJECT_NAME}-rspamd-1"

if [ "$(whoami)" != "root" ];then
    echo -e "Non-root install, please try the following solutions: \n   1.Please switch to root user install \n   2.Try executing the following install commands: \n     sudo bash $0 $*"
    exit 1
fi

START_DIR=$(pwd)
# Always this script's own checkout (/usr/bin/ferropost links here): .env is
# run as root below, so never one that happens to lie in the current folder.
cd "$(dirname "$(readlink -f "$0")")" || exit 1

if [ ! -s ".env" ]; then
    ls -al
    echo " There is no .env file in ${PWD}: run install.sh first."
    exit 1
fi

source ./.env
if [ -z "${DBUSER}" ] || [ -z "${DBNAME}" ] || [ -z "${DBPASS}" ]; then
    echo "The obtained .env configuration exception is empty."
    exit 1
fi

. scripts/common.sh
. scripts/ferropost/shared.sh
. scripts/ferropost/services.sh
. scripts/ferropost/logs.sh
. scripts/ferropost/mail.sh
. scripts/ferropost/console.sh
. scripts/ferropost/account.sh
. scripts/ferropost/dedicated-ips.sh
. scripts/ferropost/backup.sh

Docker_Compose_Check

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