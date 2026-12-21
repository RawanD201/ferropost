#!/bin/bash
# The core image for this checkout: downloaded when GitHub has published it
# (.github/workflows/core-image.yml), built here otherwise.
#
#   bash core-image.sh get    make ferropost/core:local match this checkout
#   bash core-image.sh key    print the tag this checkout's image has
#
# The tag is a hash of the committed files the image is made from, so an
# image is only ever used with the code it was built from. With local changes
# to those files there is no such tag, and the image is built here.
# FERROPOST_BUILD=1 always builds here.

cd "$(dirname "$0")" || exit 1

IMAGE=ghcr.io/rawand201/ferropost/core
LOCAL=ferropost/core:local
# What .dockerignore lets into the build, and the build's own files.
SOURCES=(.dockerignore Dockerfiles/core core-rs/Cargo.toml core-rs/Cargo.lock core-rs/crates
    core/frontend core/languages core/manifest core/public/html core/template)

Git() {
    # The scripts run as root in a checkout another user may own.
    git -c safe.directory="$(pwd -P)" "$@"
}

Image_Key() {
    local changed tree
    changed=$(Git status --porcelain -- "${SOURCES[@]}" 2>/dev/null) || return 1
    [ -z "${changed}" ] || return 1
    tree=$(Git ls-tree --full-tree HEAD -- "${SOURCES[@]}" 2>/dev/null) || return 1
    [ "$(echo "${tree}" | wc -l)" -eq "${#SOURCES[@]}" ] || return 1
    echo "${tree}" | sha256sum | cut -c1-32
}

Get_Image() {
    local key
    if [ "${FERROPOST_BUILD}" != "1" ] && key=$(Image_Key); then
        echo "Downloading the Ferropost core image (${key})..."
        if docker pull "${IMAGE}:${key}"; then
            docker tag "${IMAGE}:${key}" "${LOCAL}" || return 1
            docker image rm "${IMAGE}:${key}" > /dev/null
            return 0
        fi
        echo "No published image for this version yet."
    fi
    echo "Building the Ferropost core from source, the first build takes several minutes..."
    ${DOCKER_COMPOSE:-docker compose} build core-billionmail
}

case "$1" in
    key) Image_Key ;;
    get) Get_Image ;;
    *) echo "usage: $0 key|get" >&2; exit 2 ;;
esac
