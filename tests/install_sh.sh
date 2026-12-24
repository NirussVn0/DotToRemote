#!/bin/sh
set -eu

fail() {
    printf '%s\n' "$*" >&2
    exit 1
}

repo=$(CDPATH= cd "$(dirname "$0")/.." && pwd -P)
temp=$(mktemp -d "${TMPDIR:-/tmp}/dotrm-installer-test.XXXXXXXX")
trap 'rm -rf "$temp"' 0
trap 'exit 1' HUP INT TERM

release="$temp/release bundle"
home="$temp/test home"
mkdir "$release" "$home"
cp "$repo/install.sh" "$release/install.sh"
case "$(uname -s):$(uname -m)" in
    Linux:x86_64|Linux:aarch64|Linux:arm64) cp /bin/sh "$release/dotrm" ;;
    Darwin:x86_64)
        # Thin Mach-O header fixture; it deliberately cannot be executed.
        printf '\317\372\355\376\007\000\000\001\000\000\000\000\002\000\000\000%016d' 0 > "$release/dotrm"
        ;;
    Darwin:arm64)
        printf '\317\372\355\376\014\000\000\001\000\000\000\000\002\000\000\000%016d' 0 > "$release/dotrm"
        ;;
    *) fail 'installer tests require a supported Linux or macOS host' ;;
esac

# Bash 3.2 in POSIX mode can retain assignments made before a function
# invocation. Give each external installer process its own explicit PATH.
fixture_path=$PATH
run_installer_with_path() (
    launch_path=$1
    shift
    cd "$temp"
    env HOME="$home" PATH="$launch_path" "$release/install.sh" "$@" > "$temp/install.log" 2>&1
)
run_installer() {
    run_installer_with_path "$fixture_path" "$@"
}

installed="$home/.local/bin/dotrm"
run_installer || { cat "$temp/install.log" >&2; fail 'adjacent artifact install failed'; }
[ -x "$installed" ] || fail 'installer did not produce executable dotrm in the user bin directory'
cmp "$release/dotrm" "$installed" || fail 'installed artifact bytes differ'

upgrade="$temp/explicit artifact"
cp "$release/dotrm" "$upgrade"
printf '%s\n' 'upgrade fixture' >> "$upgrade"
run_installer --install-dir 'prefix with spaces' 'explicit artifact' ||
    { cat "$temp/install.log" >&2; fail 'explicit artifact/prefix install failed'; }
cmp "$upgrade" "$temp/prefix with spaces/dotrm" || fail 'explicit prefix received wrong bytes'
run_installer 'explicit artifact' ||
    { cat "$temp/install.log" >&2; fail 'replacing the first install failed'; }
cmp "$upgrade" "$installed" || fail 'successful upgrade did not replace the old artifact'
previous=$installed.previous
cmp "$release/dotrm" "$previous" || fail 'upgrade did not keep the previous binary'

if command -v sha256sum >/dev/null 2>&1; then
    digest=$(sha256sum < "$release/dotrm")
else
    digest=$(shasum -a 256 < "$release/dotrm")
fi
digest=$(printf '%s' "${digest%% *}" | LC_ALL=C tr 'a-f' 'A-F')
bad_digest=$(printf '%064d' 0)
if run_installer --sha256 "$bad_digest" 'release bundle/dotrm'; then
    fail 'installer accepted a mismatching SHA-256 digest'
fi
grep -q 'SHA-256 digest does not match' "$temp/install.log" || fail 'mismatch not diagnosed'
cmp "$upgrade" "$installed" || fail 'digest mismatch damaged the installed binary'
cmp "$release/dotrm" "$previous" || fail 'digest mismatch overwrote the previous binary'
run_installer --sha256 "$digest" "$previous" ||
    { cat "$temp/install.log" >&2; fail 'digest-checked rollback from the previous binary failed'; }
cmp "$release/dotrm" "$installed" || fail 'digest-checked rollback produced the wrong bytes'
cmp "$upgrade" "$previous" || fail 'rollback did not keep the replaced binary'

cat > "$temp/not a binary" <<'EOF'
#!/bin/sh
: > unexpected-execution
printf '%s\n' 'dotrm v0.14.3'
EOF
chmod +x "$temp/not a binary"
if run_installer 'not a binary'; then
    fail 'installer accepted a shell script'
fi
[ ! -e "$temp/unexpected-execution" ] || fail 'installer executed a supplied file'
cmp "$release/dotrm" "$installed" || fail 'invalid artifact damaged the installed binary'

wrong_arch="$temp/wrong architecture"
cp "$release/dotrm" "$wrong_arch"
case "$(uname -s)" in
    Linux) arch_offset=18 ;;
    Darwin) arch_offset=4 ;;
esac
printf '\000\000' | dd of="$wrong_arch" bs=1 seek="$arch_offset" conv=notrunc 2>/dev/null
if run_installer 'wrong architecture'; then
    fail 'installer accepted a non-native architecture'
fi
cmp "$release/dotrm" "$installed" || fail 'wrong-architecture artifact damaged the installed binary'

fake_bin="$temp/failing cp"
mkdir "$fake_bin"
cat > "$fake_bin/cp" <<'EOF'
#!/bin/sh
set -eu
printf 'partial copy\n' > "$2"
printf '%s\n' 'fixture: cp failed after partial copy (23)' >&2
exit 23
EOF
chmod +x "$fake_bin/cp"
if run_installer_with_path "$fake_bin:$fixture_path" 'explicit artifact'; then
    fail 'installer did not report the staged copy failure'
else
    status=$?
fi
[ "$status" -eq 23 ] &&
    grep -q 'fixture: cp failed after partial copy (23)' "$temp/install.log" ||
    { cat "$temp/install.log" >&2; fail 'staged copy fixture did not execute as intended'; }
! grep -q 'Installed dotrm' "$temp/install.log" || fail 'failed copy reported success'
[ "$PATH" = "$fixture_path" ] || fail 'fault-injection PATH leaked into test runner'
cmp "$release/dotrm" "$installed" || fail 'failed copy damaged the installed binary'
cmp "$upgrade" "$previous" || fail 'failed copy damaged the previous binary'

mkdir "$temp/redirect" "$temp/link prefix"
ln -s "$temp/redirect" "$temp/link prefix/dotrm"
if run_installer --install-dir 'link prefix' 'explicit artifact'; then
    fail 'installer accepted a symlink destination'
fi
grep -q 'destination is not a regular file: .*link prefix/dotrm$' "$temp/install.log" ||
    { cat "$temp/install.log" >&2; fail 'symlink destination not diagnosed'; }
[ -L "$temp/link prefix/dotrm" ] || fail 'installer replaced the symlink'
[ ! -e "$temp/redirect/dotrm" ] || fail 'installer wrote into a symlink target'

mkdir "$temp/backup prefix"
cp "$installed" "$temp/backup prefix/dotrm"
ln -s "$temp/redirect" "$temp/backup prefix/dotrm.previous"
if run_installer --install-dir 'backup prefix' 'explicit artifact'; then
    fail 'installer accepted a symlink backup destination'
fi
grep -q 'destination is not a regular file: .*backup prefix/dotrm.previous$' "$temp/install.log" ||
    { cat "$temp/install.log" >&2; fail 'symlink backup not diagnosed'; }
cmp "$installed" "$temp/backup prefix/dotrm" || fail 'backup failure damaged the installed binary'
[ -L "$temp/backup prefix/dotrm.previous" ] || fail 'installer replaced a backup symlink'
[ ! -e "$temp/redirect/dotrm.previous" ] || fail 'installer wrote into a backup symlink target'

# A controlled failure before the first (backup) rename must preserve both files.
fake_move="$temp/failing mv"
mkdir "$fake_move"
cat > "$fake_move/mv" <<'EOF'
#!/bin/sh
set -eu
printf '%s\n' 'fixture: mv failed before rename (23)' >&2
exit 23
EOF
chmod +x "$fake_move/mv"
if run_installer_with_path "$fake_move:$fixture_path" 'explicit artifact'; then
    fail 'installer accepted a failed backup rename'
else
    status=$?
fi
[ "$status" -eq 1 ] &&
    grep -q 'fixture: mv failed before rename (23)' "$temp/install.log" &&
    grep -q 'rename failed while publishing .*dotrm.previous (mv exit 23)' "$temp/install.log" ||
    { cat "$temp/install.log" >&2; fail 'failed backup rename not diagnosed'; }
! grep -q 'Installed dotrm' "$temp/install.log" || fail 'failed rename reported success'
cmp "$release/dotrm" "$installed" || fail 'failed rename damaged the installed binary'
cmp "$upgrade" "$previous" || fail 'failed rename damaged the previous binary'

# Model both possible outcomes of directory substitution independently of mv's
# treatment of a directory operand on the host. Never run the artifact.
fake_move="$temp/directory mv"
mkdir "$fake_move"
cat > "$fake_move/mv" <<'EOF'
#!/bin/sh
set -eu
mkdir "$3"
case "$DOTRM_TEST_MOVE_MODE" in
    error)
        printf '%s\n' 'fixture: directory substitution, mv exit 23' >&2
        exit 23
        ;;
    success)
        cp "$2" "$3/${2##*/}"
        rm "$2"
        printf '%s\n' 'fixture: directory substitution, mv exit 0' >&2
        ;;
    *) exit 99 ;;
esac
EOF
chmod +x "$fake_move/mv"
for mode in error success; do
    if (
        export DOTRM_TEST_MOVE_MODE="$mode"
        run_installer_with_path "$fake_move:$fixture_path" --install-dir "misplaced $mode" 'explicit artifact'
    ); then
        fail "installer reported success for substituted directory ($mode)"
    else
        status=$?
    fi
    [ "$status" -eq 1 ] ||
        { cat "$temp/install.log" >&2; fail "unexpected installer exit for substituted directory ($mode): $status"; }
    case "$mode" in
        error)
            grep -q 'fixture: directory substitution, mv exit 23' "$temp/install.log" &&
                grep -q 'rename failed while publishing .* (mv exit 23)' "$temp/install.log" ||
                { cat "$temp/install.log" >&2; fail 'failed misplacement not diagnosed'; }
            [ ! -e "$temp/misplaced error/dotrm/dotrm" ] ||
                fail 'failed misplacement unexpectedly published artifact'
            ;;
        success)
            grep -q 'fixture: directory substitution, mv exit 0' "$temp/install.log" &&
                grep -q 'did not produce a regular file' "$temp/install.log" ||
                { cat "$temp/install.log" >&2; fail 'successful misplacement not diagnosed'; }
            cmp "$upgrade" "$temp/misplaced success/dotrm/dotrm" ||
                fail 'fixture did not simulate a successful misplacement'
            ;;
    esac
    ! grep -q 'Installed dotrm' "$temp/install.log" || fail 'misplacement reported success'
    [ -d "$temp/misplaced $mode/dotrm" ] || fail 'fixture did not substitute directory'
done

# Retain native mv integration. Its exact return status can vary by platform;
# the installer must diagnose either failed rename OR successful misplacement.
cat > "$fake_move/mv" <<'EOF'
#!/bin/sh
set -eu
mkdir "$3"
if "$DOTRM_TEST_REAL_MV" "$@"; then
    printf '%s\n' 'fixture: native mv exit 0' >&2
else
    status=$?
    printf 'fixture: native mv exit %s\n' "$status" >&2
    exit "$status"
fi
EOF
real_mv=$(command -v mv)
case "$real_mv" in
    /*) [ -f "$real_mv" ] && [ -x "$real_mv" ] || fail 'native mv is not executable' ;;
    *) fail 'native mv did not resolve to an absolute executable' ;;
esac
if (
    export DOTRM_TEST_REAL_MV="$real_mv"
    run_installer_with_path "$fake_move:$fixture_path" --install-dir 'misplaced native' 'explicit artifact'
); then
    fail 'installer reported success for native misplacement'
else
    status=$?
fi
[ "$status" -eq 1 ] ||
    { cat "$temp/install.log" >&2; fail "unexpected installer exit for native misplacement: $status"; }
if grep -q 'fixture: native mv exit 0' "$temp/install.log"; then
    grep -q 'did not produce a regular file' "$temp/install.log" ||
        { cat "$temp/install.log" >&2; fail 'native successful misplacement not diagnosed'; }
    cmp "$upgrade" "$temp/misplaced native/dotrm/dotrm" ||
        fail 'native fixture did not move into the substituted directory'
else
    ! grep -Eq 'fixture: native mv exit (126|127)$' "$temp/install.log" &&
        grep -Eq 'fixture: native mv exit [1-9][0-9]*$' "$temp/install.log" &&
        grep -q 'rename failed while publishing' "$temp/install.log" ||
        { cat "$temp/install.log" >&2; fail 'native failed misplacement not diagnosed'; }
fi
! grep -q 'Installed dotrm' "$temp/install.log" || fail 'native misplacement reported success'
[ "$PATH" = "$fixture_path" ] || fail 'fault-injection PATH leaked into test runner'
[ -z "$(find "$temp" -name '.dotrm-install.*' -print)" ] || fail 'staging files were left behind'

printf '%s\n' 'installer smoke tests passed'
