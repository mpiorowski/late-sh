#!/usr/bin/env bash
# Builds the lateprosequorfix mod zip at OUT_ZIP. Compiles against the
# VintagestoryAPI.dll in the server image infra/defaults.tf pins, inside the
# .NET SDK image, so nothing is installed on the host.
#
#   infra/vintagestory/lateprosequorfix/build.sh /tmp/lateprosequorfix-1.2.0.zip
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 OUT_ZIP" >&2
  exit 2
fi
out_zip=$(realpath -m "$1")

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
server_image=$(sed -n 's/^ *vintagestory_image *= *"\(.*\)"/\1/p' "$root/infra/defaults.tf")
sdk_image=mcr.microsoft.com/dotnet/sdk:10.0

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cid=$(docker create --platform linux/arm64 "$server_image")
docker cp "$cid:/opt/vintagestory/VintagestoryAPI.dll" "$work/VintagestoryAPI.dll" >/dev/null
docker rm "$cid" >/dev/null

cp "$here/LateProsequorFix.cs" "$here/LateProsequorFix.csproj" "$here/modinfo.json" "$work/"
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp -e DOTNET_CLI_TELEMETRY_OPTOUT=1 \
  -v "$work:/src" -w /src "$sdk_image" \
  dotnet build -c Release -nologo -p:VintagestoryApiDll=/src/VintagestoryAPI.dll -o /src/out

rm -f "$out_zip"
(cd "$work" && cp modinfo.json out/ && cd out && python3 -I -m zipfile -c "$out_zip" modinfo.json LateProsequorFix.dll)
echo "$out_zip"
