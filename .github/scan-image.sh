#!/bin/bash
# Compares what is in an image with the public lists of known weaknesses.
#
#   bash .github/scan-image.sh ferropost/core:local
#   bash .github/scan-image.sh postgres:17.12-alpine postgres:17-alpine
#
# Fails for a serious one (high or critical) that has a fix: building again
# with the fixed package solves it. The others only go into the summary.
# For an image somebody else makes, the second one is their newest: only a
# weakness it no longer has fails, because taking it is all we can do.
# An exception goes into .trivyignore, with its reason, date and issue.

set -euo pipefail

# Trivy 0.77.0. It gets the image as a file, not Docker's socket.
TRIVY=aquasec/trivy@sha256:6c905f47039ccead7e05e9c452b9a880e02d5a410d7eb6b70fa71fd9f7f54a36

image=$1
newest=${2:-}
summary=${GITHUB_STEP_SUMMARY:-/dev/stdout}
dir=$(mktemp -d)
trap 'rm -rf "${dir}"' EXIT
chmod 755 "${dir}"
[ ! -f .trivyignore ] || cp .trivyignore "${dir}/"
touch "${dir}/.trivyignore"

# scan <image> <name>: one line for each weakness and package in <name>.tsv
scan() {
    docker save -o "${dir}/$2.tar" "$1"
    chmod 644 "${dir}/$2.tar"
    docker run --rm -v "${dir}:/scan:ro" -v ferropost-trivy:/root/.cache "${TRIVY}" image --quiet --scanners vuln \
        --ignorefile /scan/.trivyignore --format json --input "/scan/$2.tar" > "${dir}/$2.json"
    rm "${dir}/$2.tar"
    jq -r '[.Results[]? | .Vulnerabilities[]? | [.Severity, .PkgName, .InstalledVersion, (.FixedVersion // ""), .VulnerabilityID]]
        | unique | .[] | @tsv' "${dir}/$2.json" > "${dir}/$2.tsv"
}

if [ -n "${newest}" ]; then
    docker pull -q "${image}" > /dev/null
    docker pull -q "${newest}" > /dev/null
    scan "${newest}" newest
fi
scan "${image}" found
awk -F '\t' '$4 != "" && ($1 == "HIGH" || $1 == "CRITICAL")' "${dir}/found.tsv" > "${dir}/fixable.tsv"
: > "${dir}/waiting.tsv"
if [ -n "${newest}" ]; then
    # By weakness and package: the newest image may have another version of it
    awk -F '\t' -v dir="${dir}" 'NR == FNR { still[$2 "\t" $5]; next }
        { print > (dir "/" (($2 "\t" $5) in still ? "waiting" : "solved") ".tsv") }' "${dir}/newest.tsv" "${dir}/fixable.tsv"
    touch "${dir}/solved.tsv"
    mv "${dir}/solved.tsv" "${dir}/fixable.tsv"
fi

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
        if [ -n "${newest}" ]; then echo "Solved in ${newest}:"; else echo "To fix before it is published:"; fi
        echo
        awk -F '\t' '{ print "- " $5 ": " $2 " " $3 ", fixed in " $4 " (" tolower($1) ")" }' "${dir}/fixable.tsv"
    fi
    if [ -s "${dir}/waiting.tsv" ]; then
        echo
        echo "Serious, with a fix, and also in ${newest}, so there is nothing to take yet:"
        echo
        awk -F '\t' '{ ids[$2 " " $3] = ids[$2 " " $3] " " $5 } END { for (p in ids) print "- " p ":" ids[p] }' "${dir}/waiting.tsv" | sort
    fi
    echo
} >> "${summary}"

if [ -s "${dir}/fixable.tsv" ]; then
    cat "${dir}/fixable.tsv" >&2
    what="have a fix"
    [ -z "${newest}" ] || what="are solved in ${newest}"
    echo "${image}: $(wc -l < "${dir}/fixable.tsv") serious weaknesses ${what}" >&2
    exit 1
fi
