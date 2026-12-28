#!/bin/bash
# Sending from dedicated IP addresses. Loaded by ferropost.sh.

# docker-compose.yml without the networks of the dedicated IPs. Postfix keeps
# its fixed address on the main network, main.cf sends from it.
Compose_Without_Multi_IP() {
    awk '
        { match($0, /^ */); indent = RLENGTH }
        skip && (NF == 0 || indent > depth) { next }
        { skip = 0 }
        /^ +[a-z]+-net-[0-9]+: *$/ { skip = 1; depth = indent; next }
        { print }
    ' "$1"
}

# What "Apply" in the console copies unchanged: everything but the networks at
# the end of the file and those of Postfix.
Compose_Without_Networks() {
    awk '
        NF == 0 { next }
        { match($0, /^ */); indent = RLENGTH }
        skip && indent > depth { next }
        { skip = 0 }
        /^networks:/ { skip = 1; depth = 0; next }
        /^ +postfix: *$/ && !postfix { postfix = 1; service = indent; print; next }
        postfix && indent <= service { postfix = 0 }
        postfix && /^ +networks: *$/ { skip = 1; depth = indent; next }
        { print }
    ' "$1"
}

APPLY_MULTI_IP() {
    echo "🚀 Starting multi-IP configuration application..."

    echo "📁 Current directory: ${PWD}"

    BACKUP_COMPOSE="docker-compose.yml.bak.$(date +%Y%m%d-%H%M%S)"
    ORIGINAL_COMPOSE="docker-compose.yml"
    ADDNETWORK_COMPOSE="docker-compose_addnetwork.yml"

    # ============ 1. Check if new compose file exists ============
    echo "🔍 Checking if docker-compose_addnetwork.yml exists..."
    if [ ! -f "${ADDNETWORK_COMPOSE}" ]; then
        Red_Error "❌ Error: ${ADDNETWORK_COMPOSE} file does not exist, please verify"
    fi
    # Written before an update, it would bring back the old services and images
    if [ "$(Compose_Without_Networks "${ORIGINAL_COMPOSE}")" != "$(Compose_Without_Networks "${ADDNETWORK_COMPOSE}")" ]; then
        Red_Error "❌ ${ADDNETWORK_COMPOSE} was made from another version of ${ORIGINAL_COMPOSE}. Apply the dedicated IPs in the console again, then rerun this command"
    fi

    # ============ 2. Backup and replace docker-compose.yml ============
    echo "🔄 Backing up and replacing docker-compose.yml"
    cp "$ORIGINAL_COMPOSE" "$BACKUP_COMPOSE" || Red_Error "❌ Failed to back up docker-compose.yml"
    echo "✅ Backup created as: $BACKUP_COMPOSE"
    # Until the database is changed too, any way out puts the old file back
    trap 'echo "⚠️ Rolling back docker-compose.yml..."; cp "$BACKUP_COMPOSE" "$ORIGINAL_COMPOSE"' EXIT
    # Copied, not moved: the command can be run again
    cp "$ADDNETWORK_COMPOSE" "$ORIGINAL_COMPOSE" || Red_Error "❌ Failed to replace docker-compose.yml"
    ${DOCKER_COMPOSE} config -q || Red_Error "❌ ${ADDNETWORK_COMPOSE} is not valid, see the message above"
    echo "✅ docker-compose.yml has been updated"

    # ============ 3. Send each domain through its own transport ============
    echo "🔄 Writing the sender rules of the dedicated IPs..."
    Psql -1 <<'SQL' || Red_Error "❌ The sender rules could not be written, please check the database container"
INSERT INTO bm_domain_smtp_transport (atype, domain, smtp_name)
SELECT DISTINCT ON (domain) 'dedicated_ip', '@' || domain, smtp_server_name
  FROM bm_multi_ip_domain
 WHERE active = 1 AND domain <> '' AND smtp_server_name <> ''
 ORDER BY domain, id DESC
ON CONFLICT (domain) DO UPDATE SET atype = EXCLUDED.atype, smtp_name = EXCLUDED.smtp_name;
UPDATE bm_multi_ip_domain SET status = 'applied' WHERE status <> 'applied';
SQL
    trap - EXIT
    echo "✅ Sender rules written"

    # ============ 4. Restart services ============
    echo "🔄 Restarting Ferropost services"
    if ! ${DOCKER_COMPOSE} down; then
        Red_Error "❌ docker-compose down failed"
    fi

    if ! ${DOCKER_COMPOSE} up -d; then
        Red_Error "❌ docker-compose up -d failed: docker-compose.yml has errors, please check"
    fi

    # Wait for services to start and check health status
    echo "🔄 Waiting for services to start..."
    sleep 5

    echo "📊 Checking service status..."
    ${DOCKER_COMPOSE} ps

    # Check if critical services are running properly
    CORE_STATUS=$(${DOCKER_COMPOSE} ps core --format "{{.State}}" 2>/dev/null || echo "missing")
    POSTFIX_STATUS=$(${DOCKER_COMPOSE} ps postfix --format "{{.State}}" 2>/dev/null || echo "missing")

    if [[ "$CORE_STATUS" != "running" || "$POSTFIX_STATUS" != "running" ]]; then
        echo "⚠️ Warning: Some critical services may not have started properly"
        echo "   Core status: $CORE_STATUS"
        echo "   Postfix status: $POSTFIX_STATUS"
        echo "💡 Please check 'docker compose logs' for details"
    fi

    # ============ 5. Execution Summary ============
    echo ""
    echo "🎉 =============== Execution Summary ==============="
    echo "✅ All operations completed! Services have been successfully restarted"
    echo "📁 Original configuration backed up as: $BACKUP_COMPOSE"
    echo "🔄 New configuration applied: $ORIGINAL_COMPOSE"
    echo "📋 Source configuration file preserved: $ADDNETWORK_COMPOSE"
    echo "🕐 Completion time: $(date '+%Y-%m-%d %H:%M:%S')"

    # Optional: Clean up old backups (keep latest 3)
    OLD_BACKUPS=$(find . -name 'docker-compose.yml.bak.*' -type f | wc -l)
    if [[ $OLD_BACKUPS -gt 3 ]]; then
        echo "🧹 Cleaning up old backup files (keeping latest 3)..."
        find . -name 'docker-compose.yml.bak.*' -type f | sort -r | tail -n +4 | xargs rm -f 2>/dev/null || true
    fi

    echo "========================================="
}

FIX_MULTI_IP() {
    echo "🔧 Starting multi-IP configuration fix..."

    echo "📁 Project directory: ${PWD}"

    # ============ 1. Remove the dedicated IP networks ============
    # Taken out of the current file: a backup can be older than the last
    # update and would bring back its services and images.
    CLEAN_COMPOSE=$(Compose_Without_Multi_IP docker-compose.yml)
    if [ -z "${CLEAN_COMPOSE}" ]; then
        Red_Error "❌ Failed to read docker-compose.yml"
    fi
    BEFORE_FIX=""
    if [ "${CLEAN_COMPOSE}" == "$(cat docker-compose.yml)" ]; then
        echo "⚠️ No dedicated IP networks found in docker-compose.yml"

        read -p "Proceed with database cleanup operation? (y/n): " continue_cleanup
        if [[ "$continue_cleanup" != "y" && "$continue_cleanup" != "Y" ]]; then
            echo "❌ Operation cancelled"
            exit 1
        fi
    else
        echo "🔄 Removing the dedicated IP networks from docker-compose.yml..."
        BEFORE_FIX="docker-compose.yml.before-fix.$(date +%Y%m%d-%H%M%S)"
        cp docker-compose.yml "${BEFORE_FIX}" || Red_Error "❌ Failed to back up docker-compose.yml"
        echo "${CLEAN_COMPOSE}" > docker-compose.yml
        if ${DOCKER_COMPOSE} config -q; then
            echo "✅ docker-compose.yml has been cleaned"
        else
            cp "${BEFORE_FIX}" docker-compose.yml
            Red_Error "❌ The cleaned docker-compose.yml is not valid, the file was left as it was"
        fi
    fi

    # ============ 2. Clean up multi-IP configurations in database ============
    echo "🗄️ Removing the sender rules of the dedicated IPs..."
    Psql -1 <<'SQL' || Red_Error "❌ The sender rules could not be removed, please check the database container. Run this command again to finish"
DELETE FROM bm_domain_smtp_transport WHERE atype = 'dedicated_ip';
UPDATE bm_multi_ip_domain SET status = 'pending' WHERE status <> 'pending';
SQL
    echo "✅ Sender rules removed, all dedicated IPs are pending again"

    # ============ 3. Restart services ============
    echo "🔄 Restarting Ferropost services..."

    echo "🛑 Stopping services..."
    if ! ${DOCKER_COMPOSE} down; then
        echo "⚠️ Warning during service stop, continuing execution..."
    fi

    echo "🚀 Starting services..."
    if ! ${DOCKER_COMPOSE} up -d; then
        Red_Error "❌ Failed to start services, please check docker-compose.yml configuration"
    fi

    # Wait for services to start
    echo "⏳ Waiting for services to start..."
    sleep 5

    # Check service status
    echo "📊 Checking service status..."
    ${DOCKER_COMPOSE} ps

    # ============ 4. Execution Summary ============
    echo ""
    echo "🎉 =============== Fix Summary ==============="
    echo "✅ Multi-IP configuration fix completed!"
    if [ -n "${BEFORE_FIX}" ]; then
        echo "📁 Previous docker-compose.yml saved as: ${BEFORE_FIX}"
    fi
    echo "🚀 Services restarted"
    echo "🕐 Completion time: $(date '+%Y-%m-%d %H:%M:%S')"
    echo "========================================="

    echo ""
    echo "💡 Tips:"
    echo "   1. To reconfigure multi-IP, please re-run: ferropost.sh multi_ip"
    echo "   2. Suggest checking email sending functionality"
    echo "   3. If issues occur, check container logs: ferropost.sh l-c core"
}
