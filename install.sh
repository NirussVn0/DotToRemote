#!/bin/sh
set -eu
src=${1:-}
dest=${DOTRM_INSTALL_DIR:-"${HOME:?HOME is not set}/.local/bin"}
if [ -z "$src" ] || [ ! -f "$src" ] || [ ! -x "$src" ]; then
  printf '%s\n' 'Usage: ./install.sh /path/to/local/dotrm (build with cargo build --release --locked first)' >&2
  exit 2
fi
case "$src" in */*) ;; *) src="./$src";; esac
case "$("$src" --version)" in "dotrm "*) ;; *) printf '%s\n' 'Expected a local DotToRemote dotrm binary' >&2; exit 1;; esac
mkdir -p -- "$dest"
install -m 0755 -- "$src" "$dest/dotrm"
printf 'Installed %s\n' "$dest/dotrm"
