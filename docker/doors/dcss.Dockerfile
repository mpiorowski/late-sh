# syntax=docker/dockerfile:1.4
#
# dcss door-game build image. The stage below moved verbatim from the root
# Dockerfile so the recipe rebuilds only when this file changes, not on every
# image build. Built and pushed by .github/workflows/doors.yml as
# ghcr.io/mpiorowski/late-sh/door-dcss:0.35.0-r1; the root Dockerfile pins that
# image as its dcss-build stage. Bump the tag there on any recipe change.

ARG DEBIAN_VERSION=bookworm

# ==============================================================================
# Stage 0c: DCSS - Build the door game binary from verified upstream source
# ==============================================================================
# Like NetHack, Dungeon Crawl Stone Soup runs in its own SSH host (late-dcss);
# this stage builds the console (non-tiles) binary, which is copied into
# runtime-dcss for prod (and base for dev-dcss). We build from the official
# release tarball rather than installing the distro "crawl" package because the
# Debian package lags well behind upstream (bookworm ships 0.29; we want 0.35).
#
# The tarball SHA-256 is verified BEFORE the build (downloaded + hashed
# 2026-12-28 from the GitHub release); `sha256sum -c` fails the build closed on
# any mismatch. Build recipe follows the release's own INSTALL.md ("Installing
# For All Users"): `make install prefix=...` produces the console build by
# default (tiles needs an explicit TILES=y, which we do not pass) and bakes
# DATADIR=$prefix/data into the binary. SAVEDIR stays the default `~/.crawl`,
# so per-player saves land under the child's HOME (the host's
# LATE_DCSS_DATA_DIR playground), keyed by the `-name` the host passes.
FROM debian:${DEBIAN_VERSION}-slim AS dcss-build

ARG DCSS_VERSION=0.35.0
ARG DCSS_TARBALL=stone_soup-0.35.0.tar.xz
ARG DCSS_URL=https://github.com/crawl/crawl/releases/download/0.35.0/stone_soup-0.35.0.tar.xz
ARG DCSS_SHA256=a1583900c885dc81bd43d50e71a51a341e27a776807314ebac666abea00f718f
# Everything (binary + read-only data) installs under this prefix; the runtime
# stages copy the whole tree and symlink the binary to /usr/games/crawl (the
# LATE_DCSS_BIN default).
ARG DCSS_PREFIX=/opt/dcss

# The console-build dependency list from INSTALL.md (Ubuntu/Debian section),
# minus the tiles-only SDL/freetype set. xz-utils unpacks the .tar.xz release.
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    xz-utils \
    build-essential \
    bison \
    flex \
    pkg-config \
    libncursesw5-dev \
    liblua5.4-dev \
    libsqlite3-dev \
    libz-dev \
    python3-yaml \
    python-is-python3 \
    binutils-gold \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build
RUN curl -fsSL -o "${DCSS_TARBALL}" "${DCSS_URL}" \
    && echo "${DCSS_SHA256}  ${DCSS_TARBALL}" | sha256sum -c - \
    && tar -xJf "${DCSS_TARBALL}" \
    && rm "${DCSS_TARBALL}"

WORKDIR /build/stone_soup-${DCSS_VERSION}/source
# Never return to crawl's startup menu. A console build reopens it whenever a
# menu is aborted (Esc at species select is enough) or an rc sets
# `restart_after_game`, and it lists every save in the shared playground and
# loads whichever name is typed, so any player could open another's game.
# crawl_should_restart() already answers "no" for dgamelaunch servers; take that
# branch without defining DGAMELAUNCH wholesale. The process then exits and the
# door closes. The grep fails the build closed if a version bump moves the
# function; the smoke script proves the behavior. The launch-time way in
# (`name_bypasses_menu`) is pinned by late-dcss (host.rs::crawl_args).
RUN sed -i '/^bool crawl_should_restart/,/^}/ s|^#ifdef DGAMELAUNCH$|#if 1 /* late.sh: never return to the startup menu */|' end.cc \
    && sed -n '/^bool crawl_should_restart/,/^}/p' end.cc | grep -q '^#if 1 '

# With a bare `prefix`, crawl's Makefile installs the binary to $prefix/bin and
# the read-only data tree to $prefix/data (NOT the $prefix/share/crawl the
# INSTALL.md mentions -- verified from the actual install log), baking that
# DATADIR into the binary. The asserts pin both landing spots.
#
# NOWIZARD=y compiles OUT wizard (cheat) mode, which local builds enable by
# default; the Makefile's own comment says to set it "if you have untrusted"
# users, which a hosted door is. The -version grep fails the build closed if a
# version bump ever re-enables it (-DWIZARD would reappear in the CFLAGS line).
#
# EXTERNAL_DEFINES turns on three dgamelaunch-server behaviors the plain build
# leaves off (all normally implied by DGAMELAUNCH, which we deliberately do
# NOT define wholesale). The late-dcss stats session and the late-ssh
# ingestion pipe depend on them (devdocs/PLAN-ROGUELIKE-BOARDS.md):
# - DGL_MILESTONES: write the live $HOME/.crawl/milestones xlog (rune/orb/
#   branch-entry events, the source of the Orb badge at pickup). Verified
#   against the pinned source: mark_milestone() writes the file only under
#   this define.
# - TIME_FN=gmtime: xlog start/end/time stamps in UTC (the public-server
#   default; without it crawl falls back to localtime).
# - DGL_EXTENDED_LOGFILES: the preformatted tmsg death line in the logfile,
#   used verbatim in feed events.
# Each is asserted fail-closed via the -version CFLAGS line, same as NOWIZARD.
RUN make -j"$(nproc)" prefix=${DCSS_PREFIX} NOWIZARD=y \
        EXTERNAL_DEFINES="-DDGL_MILESTONES -DTIME_FN=gmtime -DDGL_EXTENDED_LOGFILES" \
        install \
    && test -x ${DCSS_PREFIX}/bin/crawl \
    && test -d ${DCSS_PREFIX}/data/dat \
    && ! ${DCSS_PREFIX}/bin/crawl -version | grep -q -- -DWIZARD \
    && ${DCSS_PREFIX}/bin/crawl -version | grep -q -- -DDGL_MILESTONES \
    && ${DCSS_PREFIX}/bin/crawl -version | grep -q -- '-DTIME_FN=gmtime' \
    && ${DCSS_PREFIX}/bin/crawl -version | grep -q -- -DDGL_EXTENDED_LOGFILES
