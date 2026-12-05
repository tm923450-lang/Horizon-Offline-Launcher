#!/usr/bin/env bash
# Fails unless every Mach-O given can start on macOS 10.15.7 (Catalina): its LC_BUILD_VERSION
# minos (or LC_VERSION_MIN_MACOSX version) must be 10.15.7 or older. A 10.15.7 minimum is exactly
# the target OS and valid; a 10.16/11+ minimum is not. Run on macOS; vtool comes with the Xcode
# command line tools, otool as a fallback.
#
#   tools/check_macos_deployment.sh BINARY [BINARY...]
#
# MACOS_MIN_VERSION=10.15 raises or lowers the limit. MACOS_REQUIRE_ARCH=x86_64 (or arm64) also
# fails when that slice is missing, which catches a binary accidentally built for the runner only.
set -euo pipefail

limit="${MACOS_MIN_VERSION:-10.15.7}"
required_arch="${MACOS_REQUIRE_ARCH:-}"
[[ $# -gt 0 ]] || { echo "usage: tools/check_macos_deployment.sh BINARY [BINARY...]" >&2; exit 2; }

# True when version $1 is less than or equal to $2 (both dotted, any number of parts).
version_le() {
  local IFS=.
  local -a a b
  read -r -a a <<< "$1"
  read -r -a b <<< "$2"
  local i x y
  for i in 0 1 2 3; do
    x=${a[i]:-0}
    y=${b[i]:-0}
    if ((10#$x < 10#$y)); then return 0; fi
    if ((10#$x > 10#$y)); then return 1; fi
  done
  return 0
}

minos_of() {
  if command -v vtool >/dev/null 2>&1; then
    vtool -show-build "$1" 2>/dev/null | awk '$1 == "minos" { print $2 }'
  else
    otool -l "$1" 2>/dev/null | awk '
      /LC_BUILD_VERSION/ { build = 1; next }
      /LC_VERSION_MIN_MACOSX/ { old = 1; next }
      build && $1 == "minos" { print $2; build = 0 }
      old && $1 == "version" { print $2; old = 0 }
    '
  fi
}

status=0
for binary in "$@"; do
  if [[ ! -f "$binary" ]]; then
    echo "::error::missing $binary"
    status=1
    continue
  fi
  archs=$(lipo -archs "$binary" 2>/dev/null || echo unknown)
  if [[ -n "$required_arch" && " $archs " != *" $required_arch "* ]]; then
    echo "::error::$binary has architectures '$archs', not '$required_arch'"
    status=1
  fi
  minos=$(minos_of "$binary" | sort -u)
  if [[ -z "$minos" ]]; then
    echo "::error::$binary has no LC_BUILD_VERSION or LC_VERSION_MIN_MACOSX"
    status=1
    continue
  fi
  for version in $minos; do
    if version_le "$version" "$limit"; then
      echo "ok: $binary ($archs, minos $version <= $limit)"
    else
      echo "::error::$binary is built for macOS $version, newer than $limit"
      status=1
    fi
  done
done
exit "$status"
