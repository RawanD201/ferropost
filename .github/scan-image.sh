#!/bin/bash
# Compares what is in an image with the public lists of known weaknesses.
#
#   bash .github/scan-image.sh ferropost/core:local
#
# Fails for a serious one (high or critical) that has a fix: building again
# with the fixed package solves it. The others only go into the summary.
# An exception goes into .trivyignore, with its reason, date and issue.

set -euo pipefail

# Trivy 0.77.0. It gets the image as a file, not Docker's socket.
TRIVY=aquasec/trivy@sha256:6c905f47039ccead7e05e9c452b9a880e02d5a410d7eb6b70fa71fd9f7f54a36

image=$1
summary=${GITHUB_STEP_SUMMARY:-/dev/stdout}
dir=$(mktemp -d)
trap 'rm -rf "${dir}"' EXIT
chmod 755 "${dir}"

docker save -o "${dir}/image.tar" "${image}"
chmod 644 "${dir}/image.tar"
[ ! -f .trivyignore ] || cp .trivyignore "${dir}/"
touch "${dir}/.trivyignore"
docker run --rm -v "${dir}:/scan:ro" -v ferropost-trivy:/root/.cache "${TRIVY}" image --quiet --scanners vuln \
    --ignorefile /scan/.trivyignore --format json --input /scan/image.tar > "${dir}/found.json"

# One line for each weakness and package
jq -r '[.Results[]? | .Vulnerabilities[]? | [.Severity, .PkgName, .InstalledVersion, (.FixedVersion // ""), .VulnerabilityID]]
    | unique | .[] | @tsv' "${dir}/found.json" > "${dir}/found.tsv"
awk -F '\t' '$4 != "" && ($1 == "HIGH" || $1 == "CRITICAL")' "${dir}/found.tsv" > "${dir}/fixable.tsv"

{
    echo "### ${image##*/}"
    echo
    echo "| | with a fix | without |"
    echo "|---|---|---|"
    for severity in CRITICAL HIGH MEDIUM LOW UNKNOWN; do
        awk -F '\t' -v s="${severity}" '$1 == s { if ($4 != "") a++; else b++ } END { print "| " s " | " a + 0 " | " b + 0 " |" }' "${dir}/found.tsv"
    done
    if [ -s "${dir}/fixable.tsv" ]; then
        echo
        echo "To fix before it is published:"
        echo
        awk -F '\t' '{ print "- " $5 ": " $2 " " $3 ", fixed in " $4 " (" tolower($1) ")" }' "${dir}/fixable.tsv"
    fi
    echo
} >> "${summary}"

if [ -s "${dir}/fixable.tsv" ]; then
    cat "${dir}/fixable.tsv" >&2
    echo "${image}: $(wc -l < "${dir}/fixable.tsv") serious weaknesses have a fix" >&2
    exit 1
fi
