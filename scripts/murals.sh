#!/usr/bin/env bash
#
# Prepare the Mural's pictures and add them to a database's pool
# (late-ssh/src/app/field/CONTEXT.md, "The pictures").
#
# Usage:
#   scripts/murals.sh check [dir]       draw, repair and preview every .svg in dir
#   scripts/murals.sh load-local [dir]  add them to the local Compose database
#   scripts/murals.sh load-prod [dir]   add them to production, after a prompt
#
# dir is tmp/murals unless given: gitignored, because the pictures are what
# the house is guessing at. A drawing is black on white in a 750 by 600
# viewBox (a cell is 10 by 10), titled by its file name. A title already in
# the pool is left alone, so loading a folder twice is safe.
#
# Needs rsvg-convert and magick. Production goes through
# `kubectl exec` into the primary (KUBECTL, KUBE_CONTEXT, KUBE_NAMESPACE,
# LATE_DB_KUBE_SERVICE and LATE_DB_KUBE_SECRET as in scripts/connect_db.sh).

set -euo pipefail

usage() { sed -n '2,20p' "$0" >&2; }

COLS=75
ROWS=60

command="${1:-}"
dir="${2:-tmp/murals}"
case "${command}" in
  check|load-local|load-prod) ;;
  *) usage; exit 1 ;;
esac
[[ -d "${dir}" ]] || { echo "no folder ${dir}" >&2; exit 1; }

bitmaps="$(mktemp -d)"
trap 'rm -rf "${bitmaps}"' EXIT

shopt -s nullglob
for svg in "${dir}"/*.svg; do
  name="$(basename "${svg}" .svg)"
  rsvg-convert --background-color white -w 1500 -h 1200 "${svg}" \
    | magick - -colorspace Gray -filter Box -resize "${COLS}x${ROWS}!" \
        -threshold 50% -compress none "pbm:${bitmaps}/${name}.pbm"
done

murals() { cargo run --quiet -p late-core --bin murals -- "$@"; }

case "${command}" in
  check)
    murals check "${bitmaps}"
    ;;
  load-local)
    murals sql "${bitmaps}" >"${bitmaps}/murals.sql"
    docker compose exec -T postgres psql -v ON_ERROR_STOP=1 -U postgres -d postgres \
      <"${bitmaps}/murals.sql"
    ;;
  load-prod)
    murals sql "${bitmaps}" >"${bitmaps}/murals.sql"
    count="$(grep -c '^INSERT' "${bitmaps}/murals.sql")"
    read -r -p "Add up to ${count} pictures to the production pool? [y/N] " answer
    [[ "${answer}" == "y" ]] || { echo "nothing loaded"; exit 1; }
    kubectl_args=(-n "${KUBE_NAMESPACE:-default}")
    [[ -z "${KUBE_CONTEXT:-}" ]] || kubectl_args+=(--context "${KUBE_CONTEXT}")
    pod="$("${KUBECTL:-kubectl}" "${kubectl_args[@]}" get endpoints \
      "${LATE_DB_KUBE_SERVICE:-postgres-rw}" \
      -o 'jsonpath={.subsets[0].addresses[0].targetRef.name}')"
    database="$("${KUBECTL:-kubectl}" "${kubectl_args[@]}" get secret \
      "${LATE_DB_KUBE_SECRET:-postgres-app}" -o 'jsonpath={.data.dbname}' | base64 --decode)"
    "${KUBECTL:-kubectl}" "${kubectl_args[@]}" exec -i "${pod}" -- \
      psql -v ON_ERROR_STOP=1 -d "${database}" \
      <"${bitmaps}/murals.sql"
    ;;
esac
