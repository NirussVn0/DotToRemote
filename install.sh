#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: install.sh [--install-dir DIR] [--sha256 HEX] [ARTIFACT]

Install a trusted local dotrm binary. ARTIFACT defaults to dotrm next to
this script; DIR defaults to $HOME/.local/bin. Use a trusted, non-shared
directory you control. Use the matching Linux or thin macOS build.

The installer checks the header without running the artifact; optionally
compare SHA-256 with a 64-digit digest from a trusted source. An upgrade
keeps the replaced binary as dotrm.previous. To roll back, pass that file
as ARTIFACT. The installer does not download, elevate, or change PATH.
EOF
}

die() {
    printf 'dotrm installer: %s\n' "$*" >&2
    exit 1
}

artifact=
install_dir=
sha256=
while [ "$#" -gt 0 ]; do
    case "$1" in
        -h|--help) usage; exit 0 ;;
        --install-dir)
            [ "$#" -ge 2 ] && [ -n "$2" ] || die '--install-dir requires a directory'
            install_dir=$2
            shift
            ;;
        --sha256)
            [ "$#" -ge 2 ] || die '--sha256 requires a 64-digit hexadecimal digest'
            sha256=$2
            case "$sha256" in
                *[!0123456789abcdefABCDEF]*) die '--sha256 requires a 64-digit hexadecimal digest' ;;
            esac
            [ "${#sha256}" -eq 64 ] || die '--sha256 requires a 64-digit hexadecimal digest'
            sha256=$(printf '%s' "$sha256" | LC_ALL=C tr 'A-F' 'a-f')
            shift
            ;;
        -*) die "unknown option: $1" ;;
        *)
            [ -z "$artifact" ] && [ -n "$1" ] || die 'specify exactly one artifact path'
            artifact=$1
            ;;
    esac
    shift
done

cwd=$(pwd -P)
if [ -z "$artifact" ]; then
    case "$0" in
        /*) script=$0 ;;
        *) script=$cwd/$0 ;;
    esac
    script_dir=$(CDPATH= cd "$(dirname "$script")" && pwd -P)
    artifact=$script_dir/dotrm
fi
case "$artifact" in
    /*) ;;
    *) artifact=$cwd/$artifact ;;
esac
[ -f "$artifact" ] && [ -s "$artifact" ] || die "missing or empty artifact: $artifact"

if [ -z "$install_dir" ]; then
    case "${HOME:-}" in
        /*) install_dir=$HOME/.local/bin ;;
        *) die 'HOME must be an absolute path, or use --install-dir' ;;
    esac
fi
case "$install_dir" in
    /*) ;;
    *) install_dir=$cwd/$install_dir ;;
esac
install_dir=$(dirname "$install_dir/dotrm")
destination=$install_dir/dotrm
previous=$destination.previous

check_destination() {
    [ ! -L "$install_dir" ] || die "installation directory is a symlink: $install_dir"
    if [ -L "$1" ] || { [ -e "$1" ] && [ ! -f "$1" ]; }; then
        die "destination is not a regular file: $1"
    fi
}

publish() {
    check_destination "$2"
    # Both paths are on the target volume; never copy over the live file.
    mv -f "$1" "$2" || die "rename failed while publishing $2 (mv exit $?)"
    [ ! -L "$install_dir" ] && [ ! -L "$2" ] && [ -f "$2" ] &&
        [ ! -e "$1" ] && [ ! -L "$1" ] ||
        die "rename did not produce a regular file at $2"
}

verify_digest() {
    [ -n "$sha256" ] || return 0
    if command -v sha256sum >/dev/null 2>&1; then
        result=$(sha256sum < "$1") || die 'could not compute the SHA-256 digest'
    elif command -v shasum >/dev/null 2>&1; then
        result=$(shasum -a 256 < "$1") || die 'could not compute the SHA-256 digest'
    else
        die '--sha256 requires sha256sum or shasum'
    fi
    [ "${result%% *}" = "$sha256" ] || die 'SHA-256 digest does not match'
}

check_artifact() {
    case "$(uname -m)" in
        x86_64|amd64) elf_arch='62 0'; mach_arch='7 0 0 1' ;;
        aarch64|arm64) elf_arch='183 0'; mach_arch='12 0 0 1' ;;
        *) die 'unsupported host architecture' ;;
    esac
    header=$(LC_ALL=C od -An -v -tu1 -N64 "$1") || die 'could not read the artifact header'
    # od emits decimal bytes; splitting them lets us compare header fields.
    set -- $header
    case "$(uname -s)" in
        Linux)
            [ "$#" -ge 64 ] && [ "$1 $2 $3 $4 $5 $6 $7" = '127 69 76 70 2 1 1' ] ||
                die 'expected a 64-bit little-endian ELF artifact'
            case "$8" in 0|3) ;; *) die 'ELF ABI is not supported on Linux' ;; esac
            case "${17} ${18}" in '2 0'|'3 0') ;; *) die 'ELF is not an executable or PIE' ;; esac
            [ "${19} ${20}" = "$elf_arch" ] || die 'ELF architecture does not match this host'
            ;;
        Darwin)
            [ "$#" -ge 32 ] && [ "$1 $2 $3 $4" = '207 250 237 254' ] &&
                [ "${13} ${14} ${15} ${16}" = '2 0 0 0' ] ||
                die 'expected a thin 64-bit Mach-O executable'
            [ "$5 $6 $7 $8" = "$mach_arch" ] || die 'Mach-O architecture does not match this host'
            ;;
        *) die 'unsupported operating system' ;;
    esac
}

check_destination "$destination"
umask 077
mkdir -p "$install_dir"
temp_dir=$(mktemp -d "$install_dir/.dotrm-install.XXXXXXXX")
trap 'rm -rf "$temp_dir"' 0
trap 'exit 1' HUP INT TERM
candidate=$temp_dir/dotrm

cp "$artifact" "$candidate"
check_artifact "$candidate"
verify_digest "$candidate"
chmod 0755 "$candidate"
check_destination "$destination"
upgraded=false
if [ -f "$destination" ]; then
    check_destination "$previous"
    cp "$destination" "$temp_dir/dotrm.previous"
    chmod 0755 "$temp_dir/dotrm.previous"
    publish "$temp_dir/dotrm.previous" "$previous"
    upgraded=true
fi
publish "$candidate" "$destination"
printf 'Installed dotrm at %s\n' "$destination"
if [ "$upgraded" = true ]; then
    printf 'Previous binary saved at %s\n' "$previous"
fi
