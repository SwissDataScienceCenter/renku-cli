#!/usr/bin/env bash
#
# Install the pre-compiled renku-cli (rnk) binary.
#
#   curl -sfSL https://raw.githubusercontent.com/SwissDataScienceCenter/renku-cli/main/install.sh | bash
#
# By default rnk is installed into /usr/local/bin (using sudo if needed).
# If that is not writable and sudo is not available, it falls back to
# ~/.local/bin. Pass options through bash with `-s --`, e.g.:
#
#   curl -sfSL .../install.sh | bash -s -- -t v0.8.0 -d ~/bin

set -euo pipefail

repo_url="https://github.com/SwissDataScienceCenter/renku-cli"
system_dir="/usr/local/bin"
user_dir="$HOME/.local/bin"
target="${RNK_INSTALL_DIR:-}"
version=""
check_latest=0
verbosity=${VERBOSITY:-0}

debug() {
    printf "%s\n" "$*" >&2
}

debug_v() {
    [[ $verbosity -eq 0 ]] || debug "$*"
}

die() {
    debug "Error: $*"
    exit 1
}

assert_exec() {
    type -P "$1" >/dev/null || die "$1 is not installed. Please install $1 and run this script again."
}

print_help() {
    debug "Install script for renku-cli (rnk) for macOS and Linux"
    debug
    debug "Usage: $(basename "$0") [-h] [-c] [-v] [-t <tag>] [-d <dir>]"
    debug "Options:"
    debug "  -h          print this help"
    debug "  -c          only print the latest available version"
    debug "  -v          verbose mode"
    debug "  -t <tag>    install the given version (e.g. v0.8.0) instead of latest"
    debug "  -d <dir>    install into <dir> (default: \$RNK_INSTALL_DIR, or"
    debug "              $system_dir if writable or sudo is available, else ~/.local/bin)"
}

# Resolve the latest release tag by following the /releases/latest redirect.
# This avoids the GitHub API (rate limits) and a dependency on jq.
find_latest_tag() {
    local effective
    effective=$(curl -sSL --fail -o /dev/null -w '%{url_effective}' "$repo_url/releases/latest") \
        || die "Could not determine the latest release."
    local tag="${effective##*/}"
    [[ "$tag" == v* ]] || die "Unexpected release url: $effective"
    echo "$tag"
}

target_triple() {
    local os arch suffix
    os=$(uname -s)
    arch=$(uname -m)

    case "$os" in
        Linux)
            [[ "$(uname -o 2>/dev/null || true)" != "Android" ]] || die "Android is not yet supported."
            suffix="unknown-linux-musl"
            ;;
        Darwin)
            suffix="apple-darwin"
            ;;
        *)
            die "Unsupported OS: $os"
            ;;
    esac

    case "$arch" in
        x86_64 | amd64) arch="x86_64" ;;
        aarch64 | arm64) arch="aarch64" ;;
        *) die "Unsupported architecture: $arch" ;;
    esac

    echo "${arch}-${suffix}"
}

# Returns 0 if the current user can create/write files in the given
# directory, creating it if possible.
dir_writable() {
    local dir="$1"
    if [[ -d "$dir" ]]; then
        [[ -w "$dir" ]]
    else
        mkdir -p "$dir" 2>/dev/null
    fi
}

while getopts "hcvt:d:" arg; do
    case $arg in
        h) print_help; exit 0 ;;
        c) check_latest=1 ;;
        v) verbosity=1 ;;
        t) version="$OPTARG" ;;
        d) target="$OPTARG" ;;
        *) print_help; exit 1 ;;
    esac
done

assert_exec curl
assert_exec tar
assert_exec uname

if [[ $check_latest -eq 1 ]]; then
    find_latest_tag
    exit 0
fi

if [[ -r /etc/os-release ]] && grep -q '^ID=nixos' /etc/os-release; then
    debug "For NixOS, please install via:"
    debug "  nix profile install github:SwissDataScienceCenter/renku-cli"
    debug "or use the flake in your NixOS configuration."
    debug "See $repo_url/blob/main/docs/install.md#nix"
    exit 1
fi

# Decide where to install and whether sudo is needed.
sudo=""
if [[ -n "$target" ]]; then
    if ! dir_writable "$target"; then
        if type -P sudo >/dev/null; then
            sudo="sudo"
        else
            die "$target is not writable and sudo is not available. Choose another directory with -d."
        fi
    fi
elif dir_writable "$system_dir"; then
    target="$system_dir"
elif type -P sudo >/dev/null; then
    target="$system_dir"
    sudo="sudo"
else
    target="$user_dir"
    debug "sudo is not available, installing into $target instead of $system_dir."
    dir_writable "$target" || die "$target is not writable. Choose another directory with -d."
fi
debug_v "Install target: $target${sudo:+ (using sudo)}"

if [[ -z "$version" ]]; then
    version=$(find_latest_tag)
fi
[[ "$version" == v* ]] || version="v${version}"

triple=$(target_triple)
asset="rnk-${triple}-${version}.tar.gz"
url="$repo_url/releases/download/${version}/${asset}"

tdir=$(mktemp -d "${TMPDIR:-/tmp}/renku-cli-install.XXXXXXX")
trap 'rm -rf "$tdir"' EXIT

debug "Downloading renku-cli ${version} (${triple}) ..."
debug_v "from: $url"
curl -sSL --fail -o "$tdir/rnk.tar.gz" "$url" \
    || die "Download failed. Does release ${version} have an asset named ${asset}?"
tar -xzf "$tdir/rnk.tar.gz" -C "$tdir"
[[ -f "$tdir/rnk" ]] || die "The archive did not contain an 'rnk' binary."

# Write to a temp name and move into place so a running rnk is not clobbered.
$sudo mkdir -p "$target"
$sudo install -m 755 "$tdir/rnk" "$target/.rnk.tmp.$$"
$sudo mv -f "$target/.rnk.tmp.$$" "$target/rnk"
debug "Installed rnk to $target/rnk"

case ":${PATH}:" in
    *":${target}:"*) ;;
    *)
        debug
        debug "NOTE: $target is not on your PATH. Add it, e.g.:"
        debug "  echo 'export PATH=\"$target:\$PATH\"' >> ~/.bashrc   # or ~/.zshrc"
        ;;
esac

"$target/rnk" --version >&2 2>/dev/null || true
debug "Done."
