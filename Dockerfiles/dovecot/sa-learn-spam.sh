#!/bin/sh
exec /usr/bin/curl -sS -X POST --data-binary @- --unix-socket /var/lib/rspamd/rspamd.sock http://rspamd:11334/learnspam
