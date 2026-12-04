#!/usr/bin/env bash

set -euo pipefail

readonly LATE_BIN_NAME="late"
readonly LATE_DEFAULT_BASE_URL="https://cli.late.sh"
# Checksums are read from the GitHub Release, never from the download host:
# a binary served by cli.late.sh must match a sha256sums.txt served by
# GitHub, so swapping files on one origin is not enough to ship a different
# binary. That holds for a trusted copy of this script; the script itself is
# also served from cli.late.sh, so `curl ... | sh` trusts the host for the
# installer. Every release also carries a Sigstore provenance bundle next to
# each binary (<binary>.sigstore.json); see late-cli/README.md to verify it.
readonly LATE_DEFAULT_CHECKSUM_BASE_URL="https://github.com/mpiorowski/late-sh/releases/download"
VERBOSE=0
PROBE_OUTPUT=""

log() {
  printf 'late installer: %s\n' "$*"
}

log_verbose() {
  if [[ "$VERBOSE" -eq 1 ]]; then
    printf 'late installer: %s\n' "$*"
  fi
}

fail() {
  printf 'late installer: %s\n' "$*" >&2
  exit 1
}

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || fail "required command not found: $1"
}

is_wsl() {
  [[ -r /proc/sys/kernel/osrelease ]] && grep -qi microsoft /proc/sys/kernel/osrelease
}

is_termux() {
  [[ -n "${TERMUX_VERSION:-}" ]] || [[ "${PREFIX:-}" == "/data/data/com.termux/files/usr" ]]
}

# NixOS has no /lib64/ld-linux-x86-64.so.2 or FHS library paths, so the
# prebuilt glibc binaries only start under nix-ld. The flake is the supported
# route there; the install still proceeds for users who run nix-ld.
is_nixos() {
  [[ -e /etc/NIXOS ]] || { [[ -r /etc/os-release ]] && grep -Eq '^ID="?nixos"?$' /etc/os-release; }
}

is_windows_shell() {
  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

detect_target() {
  local os arch

  os="$(uname -s)"
  arch="$(uname -m)"

  case "$arch" in
    x86_64|amd64)
      arch="x86_64"
      ;;
    arm64|aarch64)
      arch="aarch64"
      ;;
    *)
      fail "unsupported architecture: $arch"
      ;;
  esac

  case "$os" in
    Linux)
      if is_termux; then
        printf '%s\n' "${arch}-linux-android"
      else
        printf '%s\n' "${arch}-unknown-linux-gnu"
      fi
      ;;
    Darwin)
      printf '%s\n' "${arch}-apple-darwin"
      ;;
    MINGW*|MSYS*|CYGWIN*)
      if [[ "$arch" != "x86_64" ]]; then
        fail "unsupported Windows architecture: $arch (native ARM64 build is not published yet)"
      fi
      printf '%s\n' "x86_64-pc-windows-msvc"
      ;;
    *)
      fail "unsupported operating system: $os"
      ;;
  esac
}

checksum_cmd() {
  if command -v sha256sum >/dev/null 2>&1; then
    printf '%s\n' "sha256sum"
    return
  fi

  if command -v shasum >/dev/null 2>&1; then
    printf '%s\n' "shasum -a 256"
    return
  fi

  printf '%s\n' ""
}

binary_name_for_target() {
  local target="$1"

  case "$target" in
    *-windows-*)
      printf '%s\n' "late.exe"
      ;;
    *)
      printf '%s\n' "${LATE_BIN_NAME}"
      ;;
  esac
}

# Verification fails closed: no checksum entry, no SHA-256 tool, or a
# mismatch all abort the install rather than installing an unverified file.
verify_checksum() {
  local checksum_file="$1"
  local target="$2"
  local downloaded_file="$3"
  local binary_name="$4"
  local expected actual cmd

  expected="$(awk -v path="${target}/${binary_name}" '$2 == path { print $1 }' "$checksum_file")"
  [[ -n "$expected" ]] || fail "missing checksum for ${target}/${binary_name}"

  cmd="$(checksum_cmd)"
  [[ -n "$cmd" ]] || fail "no SHA-256 tool found (sha256sum or shasum); refusing to install an unverified ${binary_name}"

  actual="$($cmd "$downloaded_file" | awk '{ print $1 }')"
  [[ "$actual" == "$expected" ]] || fail "checksum mismatch for ${binary_name}"
  log_verbose "verified sha256 of ${binary_name}: ${actual}"
}

# Release tags are used verbatim in URL paths on two hosts, so a value that
# came from the network is only accepted if it looks like a tag. Without this
# a tampered VERSION file could point the checksum URL at another GitHub path.
validate_version() {
  local version="$1"
  local source="$2"

  [[ "$version" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || fail "unexpected version string from ${source}: ${version}"
}

# `latest` is a pointer, not a release. It resolves to the tag in
# {base}/latest/VERSION and everything after that (binary, helper, checksums)
# is fetched for that exact tag, so a publish in progress cannot mix files
# from two versions.
resolve_version() {
  local base_url="$1"
  local requested="$2"
  local version_url version

  case "$requested" in
    latest)
      version_url="${base_url%/}/latest/VERSION"
      version="$(curl -fsSL "$version_url" | tr -d '[:space:]')" || fail "could not resolve the latest version from ${version_url}"
      [[ -n "$version" ]] || fail "empty version file at ${version_url}"
      validate_version "$version" "$version_url"
      ;;
    *)
      version="$requested"
      validate_version "$version" "LATE_INSTALL_VERSION"
      ;;
  esac

  printf '%s\n' "$version"
}

system_glibc_version() {
  local version=""
  if command -v getconf >/dev/null 2>&1; then
    version="$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{ print $2 }')"
  fi
  if [[ -z "$version" ]] && command -v ldd >/dev/null 2>&1; then
    version="$(ldd --version 2>&1 | head -n 1 | grep -Eo '[0-9]+\.[0-9]+$' || true)"
  fi
  printf '%s\n' "${version:-unknown}"
}

# Linux glibc releases come in two builds of `late`:
#   <triple>/          built on the newest Debian; carries late-webview too
#   <triple>-compat/   built on an old Debian, so it starts on old distros;
#                      `late` only, no YouTube helper
# The default build only starts on a glibc at least as new as the one it was
# linked against (the floors live in deploy_cli.yml). Every glibc install
# runs the downloaded binary once before it replaces anything, and falls back
# to the compat build when the loader rejects it, so nobody has to know which
# one their distro needs. --compat / LATE_INSTALL_COMPAT=1 skips straight to
# it. `--version` exits before any network, terminal or audio setup.
readonly LATE_COMPAT_SUFFIX="-compat"

wants_compat() {
  [[ "${LATE_INSTALL_COMPAT:-}" == "1" ]]
}

has_compat_build() {
  local checksum_file="$1"
  local target="$2"
  local binary_name="$3"

  [[ "$target" == *-unknown-linux-gnu ]] || return 1
  awk -v path="${target}${LATE_COMPAT_SUFFIX}/${binary_name}" '$2 == path { found = 1 } END { exit !found }' "$checksum_file"
}

# Loader output from running the binary, plus `ldd` when the run failed: a
# missing library (usually libasound) stops ld.so before it checks symbol
# versions, and ldd reports both.
probe_output() {
  local binary_path="$1"
  local output

  if output="$("$binary_path" --version 2>&1)"; then
    log_verbose "probe: ${output}"
    return 0
  fi
  if command -v ldd >/dev/null 2>&1; then
    output+=$'\n'"$(ldd "$binary_path" 2>&1 || true)"
  fi
  printf '%s\n' "$output"
  return 1
}

# ld.so: "version `GLIBC_2.39' not found" (libc) or "`GLIBCXX_3.4.32'"
# (libstdc++, same cause: a distro older than the build image).
glibc_too_old() {
  grep -Eq "GLIBC(XX)?_[0-9.]+' not found" <<<"$1"
}

# Only the newest version per library: that is what the system would need.
print_missing_glibc() {
  local lib
  for lib in GLIBC GLIBCXX; do
    # No match for one library is normal; keep pipefail from ending the run.
    { grep -Eo "${lib}_[0-9.]+' not found" <<<"$1" || true; } | sed "s/' not found\$//" | sort -V | tail -n 1 | sed 's/^/  needs /' >&2
  done
}

# 0: runs, or nothing conclusive (a noexec temp dir, an emulator quirk; let
# the user see the real error on first run). 1: glibc too old. Missing
# shared libraries only warn: the user can install them afterwards.
probe_linux_binary() {
  local target="$1"
  local binary_path="$2"
  local output

  [[ "$target" == *-unknown-linux-gnu ]] || return 0
  # NixOS has its own warning below; the binary there only runs under nix-ld.
  if is_nixos; then
    return 0
  fi

  if output="$(probe_output "$binary_path")"; then
    return 0
  fi

  if glibc_too_old "$output"; then
    PROBE_OUTPUT="$output"
    return 1
  fi

  if grep -q '=> not found\|error while loading shared libraries' <<<"$output"; then
    log "warning: late may not start on this system yet, a shared library is missing:"
    grep -o '[^[:space:]/]*\.so[.0-9]* => not found\|error while loading shared libraries: [^:]*' <<<"$output" | sort -u | head -n 3 | sed 's/^/  /' >&2
    case "$output" in
      *libasound*) log "warning: install your distro's ALSA library (alsa-lib / libasound2)" ;;
    esac
    return 0
  fi

  log_verbose "probe could not run the downloaded binary: ${output}"
  return 0
}

fail_glibc_too_old() {
  local build="$1"

  log "this system has glibc $(system_glibc_version), older than the ${build} build of late needs:"
  print_missing_glibc "$PROBE_OUTPUT"
  log "nothing was installed. To run late on this system:"
  log "  - build it from source (needs rustup, a C/C++ compiler, pkg-config, ALSA headers):"
  log "      cargo install --locked --git https://github.com/mpiorowski/late-sh late-cli"
  log "  - or use Nix: nix run github:mpiorowski/late-sh#late"
  log "  - or just connect over SSH, no install needed: ssh late.sh"
  exit 1
}

# Desktop Linux ships a second binary: the late-webview YouTube helper.
# `late` itself does not link WebKitGTK, so the CLI runs without the webview
# libraries; the helper only needs them when embedded YouTube playback is
# used. Missing helper downloads are warning-only so older releases still
# install.
install_webview_helper() {
  local base_url="$1"
  local prefix="$2"
  local target="$3"
  local tmp_dir="$4"
  local target_dir="$5"
  local helper_name="late-webview"
  local helper_url dest_path

  case "$target" in
    *-unknown-linux-gnu) ;;
    *) return ;;
  esac

  helper_url="${base_url%/}/${prefix}/${target}/${helper_name}"
  log_verbose "helper_url=${helper_url}"
  if ! curl -fsSL "$helper_url" -o "${tmp_dir}/${helper_name}"; then
    log "warning: ${helper_name} unavailable at ${helper_url}; embedded YouTube playback stays disabled"
    return
  fi
  chmod 755 "${tmp_dir}/${helper_name}"
  verify_checksum "${tmp_dir}/sha256sums.txt" "$target" "${tmp_dir}/${helper_name}" "$helper_name"

  # The helper is a GTK program, so it is only checked with ldd, never run.
  # Missing WebKitGTK libraries are fine (installable later); a glibc that is
  # too old is not, and the CLI copes with no helper at all.
  if command -v ldd >/dev/null 2>&1 && glibc_too_old "$(ldd "${tmp_dir}/${helper_name}" 2>&1 || true)"; then
    log "warning: ${helper_name} needs a newer glibc than $(system_glibc_version); embedded YouTube playback stays disabled"
    return
  fi

  dest_path="$(install_binary "${tmp_dir}/${helper_name}" "$target_dir" "$helper_name")"
  log "installed ${helper_name} to ${dest_path}"
}

install_binary() {
  local src="$1"
  local dest_dir="$2"
  local dest_name="${3:-$LATE_BIN_NAME}"
  local dest_path="${dest_dir}/${dest_name}"

  mkdir -p "$dest_dir"

  if command -v install >/dev/null 2>&1; then
    install -m 755 "$src" "$dest_path"
  else
    cp "$src" "$dest_path"
    chmod 755 "$dest_path"
  fi

  printf '%s\n' "$dest_path"
}

normalize_shell_path() {
  local path="$1"

  if is_windows_shell && command -v cygpath >/dev/null 2>&1; then
    cygpath -u "$path"
    return
  fi

  printf '%s\n' "$path"
}

windows_install_target_dir() {
  local local_app_data

  if [[ -n "${LOCALAPPDATA:-}" ]]; then
    local_app_data="$(normalize_shell_path "$LOCALAPPDATA")"
  elif [[ -n "${USERPROFILE:-}" ]]; then
    local_app_data="$(normalize_shell_path "${USERPROFILE}\\AppData\\Local")"
  else
    local_app_data="${HOME}/AppData/Local"
  fi

  printf '%s\n' "${local_app_data}/Programs/late"
}

install_target_dir() {
  local target="$1"

  if [[ -n "${LATE_INSTALL_DIR:-}" ]]; then
    normalize_shell_path "$LATE_INSTALL_DIR"
  elif [[ "$target" == *-windows-* ]]; then
    windows_install_target_dir
  elif is_termux; then
    printf '%s\n' "${PREFIX:-/data/data/com.termux/files/usr}/bin"
  elif [[ "${EUID:-$(id -u)}" -eq 0 ]]; then
    printf '%s\n' "/usr/local/bin"
  else
    printf '%s\n' "${HOME}/.local/bin"
  fi
}

shell_rc_path() {
  local shell_name
  shell_name="$(basename "${SHELL:-}")"

  case "$shell_name" in
    zsh)
      if [[ -f "${HOME}/.zprofile" || ! -f "${HOME}/.zshrc" ]]; then
        printf '%s\n' "${HOME}/.zprofile"
      else
        printf '%s\n' "${HOME}/.zshrc"
      fi
      ;;
    bash)
      if [[ -f "${HOME}/.bash_profile" || ! -f "${HOME}/.bashrc" ]]; then
        printf '%s\n' "${HOME}/.bash_profile"
      else
        printf '%s\n' "${HOME}/.bashrc"
      fi
      ;;
    *)
      printf '%s\n' "${HOME}/.profile"
      ;;
  esac
}

ensure_path_in_shell_rc() {
  local target_dir="$1"
  local rc_file path_line

  rc_file="$(shell_rc_path)"
  path_line="export PATH=\"${target_dir}:\$PATH\""

  mkdir -p "$(dirname "$rc_file")"
  touch "$rc_file"

  if grep -Fqs "$path_line" "$rc_file"; then
    log "PATH entry already present in ${rc_file}"
    return
  fi

  {
    printf '\n'
    printf '# Added by late installer\n'
    printf '%s\n' "$path_line"
  } >>"$rc_file"

  log "added ${target_dir} to PATH in ${rc_file}"
}

parse_args() {
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --verbose|-v)
        VERBOSE=1
        ;;
      --compat)
        LATE_INSTALL_COMPAT=1
        ;;
      --help|-h)
        cat <<'EOF'
late installer

Options:
  -v, --verbose   Print resolved target, URLs, and install paths
      --compat    Linux: install the build for older distros (old glibc),
                  without the YouTube helper. Chosen on its own when the
                  default build cannot start on this system.
  -h, --help      Show this help

  Options go after `bash -s --` when piping:
    curl -fsSL https://cli.late.sh/install.sh | bash -s -- --compat

Environment:
  LATE_INSTALL_BASE_URL            Override distribution host
  LATE_INSTALL_CHECKSUM_BASE_URL   Override where sha256sums.txt is read from
                                   (default: the GitHub Release assets)
  LATE_INSTALL_VERSION             Use a specific version instead of latest
  LATE_INSTALL_DIR                 Override the install directory
  LATE_INSTALL_NO_MODIFY_PATH      Set to 1 to leave shell startup files alone
                                   when the install directory is not on PATH
  LATE_INSTALL_COMPAT              Set to 1 for the same as --compat
EOF
        exit 0
        ;;
      *)
        fail "unknown argument: $1"
        ;;
    esac
    shift
  done
}

download_binary() {
  local base_url="$1"
  local prefix="$2"
  local build_dir="$3"
  local tmp_dir="$4"
  local binary_name="$5"
  local binary_url="${base_url%/}/${prefix}/${build_dir}/${binary_name}"

  log_verbose "binary_url=${binary_url}"
  log "downloading ${build_dir} from ${binary_url}"
  curl -fsSL "$binary_url" -o "${tmp_dir}/${binary_name}"
  chmod 755 "${tmp_dir}/${binary_name}"
  verify_checksum "${tmp_dir}/sha256sums.txt" "$build_dir" "${tmp_dir}/${binary_name}" "${binary_name}"
}

main() {
  local base_url checksum_base_url version prefix target tmp_dir checksum_url target_dir dest_path binary_name build_dir

  parse_args "$@"
  need_cmd curl
  need_cmd uname
  need_cmd mktemp

  base_url="${LATE_INSTALL_BASE_URL:-$LATE_DEFAULT_BASE_URL}"
  checksum_base_url="${LATE_INSTALL_CHECKSUM_BASE_URL:-$LATE_DEFAULT_CHECKSUM_BASE_URL}"
  version="$(resolve_version "$base_url" "${LATE_INSTALL_VERSION:-latest}")"
  target="$(detect_target)"
  binary_name="$(binary_name_for_target "$target")"

  if is_wsl; then
    log "detected WSL; installing the Linux build"
  elif is_termux; then
    log "detected Termux; installing the Android build"
  elif [[ "$target" == *-windows-* ]]; then
    log "detected Windows shell; installing the Windows build"
  fi

  prefix="releases/${version}"

  tmp_dir="$(mktemp -d)"
  trap "rm -rf '$tmp_dir'" EXIT

  checksum_url="${checksum_base_url%/}/${version}/sha256sums.txt"

  log_verbose "base_url=${base_url}"
  log_verbose "version=${version}"
  log_verbose "target=${target}"
  log_verbose "checksum_url=${checksum_url}"

  log "fetching checksums for ${version} from ${checksum_url}"
  curl -fsSL "$checksum_url" -o "${tmp_dir}/sha256sums.txt" \
    || fail "checksum file unavailable at ${checksum_url}; refusing to install an unverified binary"

  build_dir="$target"
  if wants_compat; then
    if [[ "$target" != *-unknown-linux-gnu ]]; then
      log "warning: --compat only applies to the Linux glibc build; installing ${target}"
    elif has_compat_build "${tmp_dir}/sha256sums.txt" "$target" "$binary_name"; then
      build_dir="${target}${LATE_COMPAT_SUFFIX}"
    else
      fail "${version} has no ${target}${LATE_COMPAT_SUFFIX} build"
    fi
  fi

  download_binary "$base_url" "$prefix" "$build_dir" "$tmp_dir" "$binary_name"
  if ! probe_linux_binary "$target" "${tmp_dir}/${binary_name}"; then
    if [[ "$build_dir" == "$target" ]] && has_compat_build "${tmp_dir}/sha256sums.txt" "$target" "$binary_name"; then
      log "this system has glibc $(system_glibc_version), too old for the default build; switching to the compat build"
      print_missing_glibc "$PROBE_OUTPUT"
      build_dir="${target}${LATE_COMPAT_SUFFIX}"
      download_binary "$base_url" "$prefix" "$build_dir" "$tmp_dir" "$binary_name"
      probe_linux_binary "$target" "${tmp_dir}/${binary_name}" || fail_glibc_too_old "compat"
    else
      if [[ "$build_dir" == "$target" ]]; then
        fail_glibc_too_old "default"
      fi
      fail_glibc_too_old "compat"
    fi
  fi

  target_dir="$(install_target_dir "$target")"

  log_verbose "target_dir=${target_dir}"
  dest_path="$(install_binary "${tmp_dir}/${binary_name}" "$target_dir" "$binary_name")"
  log "installed ${binary_name} to ${dest_path}"

  if [[ "$build_dir" == "$target" ]]; then
    install_webview_helper "$base_url" "$prefix" "$target" "$tmp_dir" "$target_dir"
  else
    log "the compat build has no YouTube helper; embedded YouTube playback stays disabled"
  fi

  case ":${PATH}:" in
    *":${target_dir}:"*)
      ;;
    *)
      # The CLI's own update sets this: it installs over the binary that is
      # running, wherever that is, and one key press must not edit a shell
      # startup file.
      if [[ "${LATE_INSTALL_NO_MODIFY_PATH:-}" == "1" ]]; then
        log_verbose "${target_dir} is not on PATH, left alone (LATE_INSTALL_NO_MODIFY_PATH)"
      elif [[ "${EUID:-$(id -u)}" -ne 0 ]] && ! is_termux; then
        ensure_path_in_shell_rc "$target_dir"
      else
        log "warning: ${target_dir} is not currently on PATH"
      fi
      ;;
  esac

  if is_nixos; then
    log "warning: detected NixOS; prebuilt binaries only start under nix-ld, and embedded YouTube playback also needs GStreamer paths nix-ld does not set"
    log "warning: use the flake instead: nix run github:mpiorowski/late-sh#late"
  fi

  if [[ "$target" == *-windows-* ]]; then
    log "run 'late.exe --help' to verify the install"
  else
    log "run 'late --help' to verify the install"
  fi
}

main "$@"
