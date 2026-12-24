#!/bin/sh

# The image's own start script gives /data and this file to the user redis and
# starts Redis as that user. The password is only for that user to read.
umask 077
mkdir -p /run/redis
cat <<EOF > /run/redis/redis.conf
requirepass $REDISPASS
EOF

exec docker-entrypoint.sh redis-server /run/redis/redis.conf
