#!/usr/bin/env bash
# Smoke test for the door-dcss image. $1 = locally loaded image tag.
# The stage itself already asserts the binary and data tree land under
# /opt/dcss; we re-prove the binary actually runs (-version resolves the baked
# DATADIR and version info).
set -euo pipefail
IMAGE="$1"

docker run --rm "$IMAGE" /opt/dcss/bin/crawl -version

# Prove backing out of a menu ends the process instead of opening crawl's
# startup menu, which lists every save in the shared playground and loads
# whichever name is typed (the crawl_should_restart patch in the Dockerfile).
# Esc at species select is the shortest way to abort. An unpatched binary sits
# in the menu until `timeout` kills it, which fails the `wait`.
docker run --rm -e TERM=xterm "$IMAGE" sh -c '
  set -eu
  export HOME="$(mktemp -d)"
  mkfifo "$HOME/in"
  touch "$HOME/out"
  timeout 60 script -qefc "stty cols 100 rows 30; /opt/dcss/bin/crawl -name probe" "$HOME/out" \
    <"$HOME/in" >/dev/null &
  child=$!
  exec 3>"$HOME/in"
  until grep -qa "select your species" "$HOME/out"; do
    kill -0 "$child"
    sleep 0.2
  done
  printf "\033" >&3
  wait "$child"
  ! grep -qa "Enter your name" "$HOME/out"
'
