#!/bin/bash
# Fails when a Linux binary needs a newer glibc than the baseline.
#   Werkzeuge/glibc-check.sh <binary | .tar.gz | .deb> [max-glibc]
# max-glibc defaults to $SWIFTLY_MAX_GLIBC, else 2.35 (the glibc of ubuntu:22.04, the container package-desktop.sh builds in;
# the .deb says "libc6 (>= 2.35)"). Prints the highest GLIBC_x.y symbol version the binary references.
set -euo pipefail
[ $# -ge 1 ] || { sed -n '2,5p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
in="$1"; max="${2:-${SWIFTLY_MAX_GLIBC:-2.35}}"
[ -e "$in" ] || { echo "glibc-check: no such file: $in" >&2; exit 2; }

tmp=""; trap '[ -z "$tmp" ] || rm -rf "$tmp"' EXIT
bin="$in"
case "$in" in
  *.tar.gz|*.tgz)
    tmp=$(mktemp -d); tar -xzf "$in" -C "$tmp"
    bin=$(find "$tmp" -type f -name swiftly-player | head -1) ;;
  *.deb)
    tmp=$(mktemp -d); dpkg-deb -x "$in" "$tmp"
    bin="$tmp/usr/bin/swiftly-player" ;;
esac
[ -f "${bin:-}" ] || { echo "glibc-check: no binary found in $in" >&2; exit 2; }

if command -v objdump >/dev/null; then syms=$(objdump -T "$bin" 2>/dev/null || true)
else syms=$(readelf --dyn-syms -W "$bin" 2>/dev/null || true); fi
found=$(printf '%s\n' "$syms" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/^GLIBC_//' | sort -Vu | tail -1 || true)
[ -n "$found" ] || { echo "glibc-check: $in needs no versioned glibc symbols (static or not an ELF?)"; exit 0; }

echo "glibc-check: $in needs glibc $found (baseline $max)"
top=$(printf '%s\n%s\n' "$max" "$found" | sort -V | tail -1)
if [ "$found" != "$max" ] && [ "$top" = "$found" ]; then
  echo "glibc-check: FAIL, glibc $found is newer than the baseline $max; build in the old-glibc container (see package-desktop.sh)" >&2
  exit 1
fi
