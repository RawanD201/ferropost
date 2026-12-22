#!/bin/bash
# The images made from this checkout: the core and the mail services. Each is
# downloaded when GitHub has published it (.github/workflows/images.yml), and
# built here otherwise.
#
#   bash images.sh get            make ferropost/<name>:local match this checkout
#   bash images.sh get core       only that one
#   bash images.sh key core       print the tag this checkout's image has
#   bash images.sh names          list the images
#
# The tag is a hash of the committed files the image is made from, so an
# image is only ever used with the code it was built from. With local changes
# to those files there is no such tag, and the image is built here.
# FERROPOST_BUILD=1 always builds here, also with too little memory.

cd "$(dirname "$0")" || exit 1

REGISTRY=ghcr.io/rawand201/ferropost
NAMES=(core postfix dovecot rspamd)

# The files an image is made from. The core's are what .dockerignore lets into
# the build, and the build's own files.
Sources() {
    case "$1" in
        core) echo .dockerignore LICENSE NOTICE Dockerfiles/core core-rs/Cargo.toml core-rs/Cargo.lock core-rs/crates \
            core/frontend core/languages core/manifest core/public/html core/template ;;
        postfix|dovecot|rspamd) echo "Dockerfiles/$1" ;;
        *) return 1 ;;
    esac
}

Git() {
    # The scripts run as root in a checkout another user may own.
    git -c safe.directory="$(pwd -P)" "$@"
}

Image_Key() {
    local sources changed tree
    read -ra sources <<< "$(Sources "$1")"
    [ "${#sources[@]}" -gt 0 ] || return 1
    changed=$(Git status --porcelain -- "${sources[@]}" 2>/dev/null) || return 1
    [ -z "${changed}" ] || return 1
    tree=$(Git ls-tree --full-tree HEAD -- "${sources[@]}" 2>/dev/null) || return 1
    [ "$(echo "${tree}" | wc -l)" -eq "${#sources[@]}" ] || return 1
    echo "${tree}" | sha256sum | cut -c1-32
}

# Downloads an image, again after a network failure. Fails at once when the
# registry does not have it.
Pull() {
    local try out
    out=$(mktemp) || return 1
    for try in 1 2 3 4; do
        if docker pull "$1" 2> >(tee "${out}" >&2); then
            rm -f "${out}"
            return 0
        fi
        sleep 1
        grep -qiE "not found|manifest unknown|denied|unauthorized" "${out}" && break
        [ "${try}" -lt 4 ] || break
        echo "The download failed, trying again in $((try * 10)) seconds..."
        sleep $((try * 10))
    done
    rm -f "${out}"
    return 1
}

# Free memory and swap for compiling the core, 3 GB.
Enough_Memory() {
    awk '/^(MemAvailable|SwapFree):/ { kb += $2 } END { exit !(kb >= 3000000) }' /proc/meminfo
}

Get_Image() {
    local name=$1 key
    if [ "${FERROPOST_BUILD}" != "1" ] && key=$(Image_Key "${name}"); then
        echo "Downloading the ${name} image (${key})..."
        if Pull "${REGISTRY}/${name}:${key}"; then
            docker tag "${REGISTRY}/${name}:${key}" "ferropost/${name}:local" || return 1
            docker image rm "${REGISTRY}/${name}:${key}" > /dev/null
            return 0
        fi
        echo "No published ${name} image for this version could be downloaded."
    fi
    if [ "${name}" = core ] && [ "${FERROPOST_BUILD}" != "1" ] && ! Enough_Memory; then
        echo "Building the core image here needs about 3 GB of free memory or swap, this server would come to a halt." >&2
        echo "A new version is published within the hour: try again later. Or add swap, or build anyway with FERROPOST_BUILD=1." >&2
        return 1
    fi
    echo "Building the ${name} image, this can take several minutes..."
    ${DOCKER_COMPOSE:-docker compose} build "${name}"
}

case "$1" in
    names) printf '%s\n' "${NAMES[@]}" ;;
    key) Image_Key "$2" ;;
    get)
        shift
        [ $# -gt 0 ] || set -- "${NAMES[@]}"
        for name in "$@"; do
            Get_Image "${name}" || exit 1
        done
        ;;
    *) echo "usage: $0 names|key <name>|get [name...]" >&2; exit 2 ;;
esac
