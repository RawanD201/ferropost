#!/bin/bash
# Sends an automatic reply. Dovecot calls this like sendmail:
#   send-reply.sh -u <mailbox> -i -f <sender> -- <recipient>   (mail on stdin)
#
# It goes to Postfix as a mail its owner sends after signing in, so sender
# checks, DKIM and relays work as for any other. The password is the one only
# this script and Dovecot know (conf.d/ferropost/auto-reply.conf).
set -o pipefail
OWNER=
FROM=
while [ $# -gt 0 ]; do
    case "$1" in
    -u) OWNER=$2; shift ;;
    -f) FROM=$2; shift ;;
    --) shift; break ;;
    esac
    shift
done

Fail() {
    logger -t send-reply -p mail.err "reply from ${FROM} not sent: $2"
    exit "$1"
}

KEY=$(cat /run/dovecot/auto-reply.key 2>&1) || Fail 75 "${KEY}"

# A mail to an alias is answered by the alias, but Dovecot names the mailbox as
# the sender. Both have to be one address, and Postfix checks who owns it.
MAIL=$(cat)
SHOWN=$(awk '/^\r?$/ { exit } /^[ \t]/ { if (on) line = line $0; next } { on = 0 }
    tolower($0) ~ /^from:/ { on = 1; line = $0 } END { sub(/\r$/, "", line); print line }' <<<"${MAIL}")
if [[ ${SHOWN} =~ \<([^<>[:space:]]+@[^<>[:space:]]+)\>[[:space:]]*$ ]] ||
    [[ ${SHOWN} =~ :[[:space:]]*([^<>[:space:]]+@[^<>[:space:]]+)[[:space:]]*$ ]]; then
    FROM=${BASH_REMATCH[1]}
fi

# A value between double quotes in a curl configuration.
Quote() {
    local value=${1//\\/\\\\}
    printf '"%s"' "${value//\"/\\\"}"
}

[ -n "${OWNER}" ] && [ -n "${FROM}" ] && [ $# -gt 0 ] || Fail 64 "called without sender, recipient or mailbox"
Config() {
    printf 'user = %s\n' "$(Quote "${OWNER}*auto-reply:${KEY}")"
    printf 'mail-from = %s\n' "$(Quote "${FROM}")"
    for TO in "$@"; do
        printf 'mail-rcpt = %s\n' "$(Quote "${TO}")"
    done
}

# The certificate is for the public host name, not for the Docker network's.
# The password goes in through a file descriptor: arguments are public.
ERROR=$(curl -sS --max-time 60 --ssl-reqd --insecure --crlf --url smtp://postfix:587 \
    -K <(Config "$@") --upload-file - 2>&1 >/dev/null <<<"${MAIL}") || Fail 75 "${ERROR}"
