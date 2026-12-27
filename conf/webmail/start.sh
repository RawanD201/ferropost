#!/bin/bash
# Starts the webmail with exactly the files of its image.
#
# When the image's own script finds Roundcube in the folder, it updates it with
# the newest packages from the internet, at every start: that takes half a
# minute, fails without a connection, and brings code nobody has tried with this
# version. Where Roundcube is missing, it copies the files of the image instead.
# So they leave first, and those of an older version with them. What belongs to
# this server stays: config, logs, temp, and changes in plugins and skins.
set -e
cd /var/www/html
find . -mindepth 1 -maxdepth 1 \
    ! -name config ! -name logs ! -name temp ! -name plugins ! -name skins \
    -exec rm -rf {} +

# It waits ten seconds before it copies into a folder with something in it.
sleep() {
    [ "$*" = 10 ] || command sleep "$@"
}
export -f sleep

exec /docker-entrypoint.sh "$@"
