#!/usr/bin/env bash

set -euo pipefail

os=$(uname)
arch=$(uname -m)
dist=$(uname -o)
api_url_prefix="${API_URL_PREFIX:-https://api.github.com/repos/SwissDataScienceCenter/renku-cli/releases}"
version=""
check_latest=0
verbosity=${VERBOSITY:-0}
tdir="."
target="/usr/local/bin"
os_id=""

if type -P mktemp > /dev/null; then
    tdir=$(mktemp -d -t renku-cli-install.XXXXXXX)
fi

# Always clean up on exit, preserving the exit status. Signals exit
# non-zero so that the EXIT trap runs.
trap cleanup EXIT
trap 'exit 1' HUP INT QUIT ABRT TERM

# Authenticate against the GitHub API if a token is available (e.g. in
# CI), to avoid hitting the rate limit for unauthenticated requests.
curl_auth=()
if [ -n "${GITHUB_TOKEN:-}" ]; then
    curl_auth=(-H "Authorization: Bearer $GITHUB_TOKEN")
fi

debug() {
    printf "%s\n" "$*" >&2
}

debug_v() {
    [[ $verbosity -eq 0 ]] || debug "$*"
}

cleanup() {
    if ! [ "$tdir" == "." ]; then
        debug_v "Cleanup temporary files: $tdir"
        rm -rf "$tdir"
    fi
}

assert_exec() {
    local program="$1"
    if ! type -P "$1" >/dev/null; then
        debug "$1 is not installed. Please install $1 and run this script again."
        exit 1
    fi
}

print_help() {
    debug "Install script for renku-cli for macos and linux"
    debug
    debug "Usage: $(basename "$0") [-h][-c][-v <version>]"
    debug "Options:"
    debug "  -h   print this help"
    debug "  -c   check for latest version"
    debug "  -v   verbose mode"
    debug "  -t <tag_name>"
    debug "       Install the given version instead of latest"
}

find_latest_release() {
    # get latest release
    local latest_response version version_num
    # ${arr[@]+...} avoids an "unbound variable" error for an empty
    # array with `set -u` on bash < 4.4 (e.g. the macOS system bash)
    if ! latest_response=$(curl -sSL --fail ${curl_auth[@]+"${curl_auth[@]}"} "$api_url_prefix/latest"); then
        debug "Failed to query the latest release from $api_url_prefix/latest"
        exit 1
    fi
    version=$(echo "$latest_response" | jq -r '.tag_name // empty')
    if [ -z "$version" ]; then
        debug "Could not determine the latest release version. Response was:"
        debug "$latest_response"
        exit 1
    fi
    version_num="${version:1}"

    local suffix=""
    case "$os" in
        Linux)
        suffix="unknown-linux-musl"
        ;;
        Darwin)
            suffix="apple-darwin"
            ;;
        *)
            debug "Unknown os: $os"
            exit 1
    esac

    case "$arch" in
        x86_64)
            suffix="x86_64-${suffix}"
            ;;
        aarch64)
            suffix="aarch64-${suffix}"
            ;;
        arm64)
            suffix="aarch64-${suffix}"
            ;;
        *)
            debug "Unknown architecture: $arch"
            exit 1
    esac


    local name_prefix="rnk-${suffix}-v${version_num}"
    local url
    url=$(echo "$latest_response" | jq -r ".assets // [] | .[] | select(.name | startswith(\"$name_prefix\")) | .browser_download_url")
    if [ -z "$url" ]; then
        debug "No download url could be found for $name_prefix."
        exit 1
    fi
    echo $version_num $url
}

while getopts "ht:cv" arg; do
    case $arg in
        h)
            print_help
            exit 0
            ;;
        v)
            verbosity=1
            ;;
        t)
            version=$OPTARG
            debug_v "Set version: $version"
            ;;
        c)
            check_latest=1
            ;;
    esac
done

# The aarch64 executables won't work on Android
if [ "$dist" == "Android" ]; then
    debug "Sorry, Android is not yet supported."
    exit 1
fi

## check for curl
assert_exec "curl"
## check for jq
assert_exec jq
## check for cut, grep (should be available)
assert_exec "cut"
assert_exec "grep"

if [ -r /etc/os-release ]; then
    os_id=$(cat /etc/os-release | grep "^ID=" | cut -d'=' -f2 | tr -d '[:space:]')
fi

if [ $check_latest -eq 1 ]; then
    debug_v "Check for latest version only"
    find_latest_release
    exit 0
else
    # Check for nixos
    if [ "$os_id" == "nixos" ]; then
        debug "For NixOS, please install via:"
        debug "  nix profile install github:SwissDataScienceCenter/renku-cli"
        debug "or use the flake in your nixos configuration."
        debug "See https://github.com/SwissDataScienceCenter/renku-cli/blob/main/docs/install.md#nix"
    else
        ## check for sudo first
        assert_exec "sudo"

        # Not using process substitution here, as failures inside it
        # would be silently ignored.
        release=$(find_latest_release)
        read -r version url <<< "$release"
        debug "Getting renku-cli $version ..."
        debug_v "from: $url"
        curl -# -sSL --fail -o "$tdir/rnk.tar.gz" "$url"
        tar -xzf "$tdir/rnk.tar.gz" -C "$tdir"
        
        chmod 755 "$tdir/rnk"

        debug "Installing to $target"
        sudo mkdir -p "$target"
        sudo cp "$tdir/rnk" "$target/rnk"
        debug "Done."
    fi
fi
