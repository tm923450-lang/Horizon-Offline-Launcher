#!/usr/bin/env bash
# Proves the launcher and the game start on this Mac, ideally 10.15.7.
#
#   tools/macos_catalina_test.sh [LAUNCHER] [GAME]
#
# LAUNCHER defaults to launcher/target/release/horizon-launcher and GAME to
# target/release/horizon-client. Run it from Terminal in a logged-in desktop session: the launcher
# opens a window for a few seconds (a headless SSH session cannot create one).
#
# Set HORIZON_GAME_RESOURCES to a prepared resources folder (horizon-prepare) to also run the
# game's offscreen smoke test. Without it only the game's --help is checked, because a client with
# no resources cannot draw a world.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
launcher="${1:-$root/launcher/target/release/horizon-launcher}"
game="${2:-$root/target/release/horizon-client}"
resources="${HORIZON_GAME_RESOURCES:-}"

step() { printf '\n== %s ==\n' "$*"; }

step "System"
sw_vers
if [[ "$(sw_vers -productVersion)" != 10.15.* ]]; then
  echo "warning: this is not macOS 10.15; the deployment check below is still meaningful,"
  echo "         but only 10.15.7 proves Catalina itself."
fi

step "Graphics"
if ! system_profiler SPDisplaysDataType 2>/dev/null | grep -q 'Metal'; then
  echo "warning: no Metal-capable GPU is reported. The launcher and the game need Metal;"
  echo "         a macOS VM without Metal acceleration cannot open the launcher window."
fi

step "Deployment targets"
"$root/tools/check_macos_deployment.sh" "$launcher"
if [[ -f "$game" ]]; then
  "$root/tools/check_macos_deployment.sh" "$game"
fi

step "Launcher CLI"
export HORIZON_LAUNCHER_NO_SELF_UPDATE=1
export HORIZON_TELEMETRY_URL=off
"$launcher" --version
"$launcher" links

step "Launcher window"
home="$(mktemp -d)"
log="$home/launcher.log"
HORIZON_LAUNCHER_HOME="$home" "$launcher" >"$log" 2>&1 &
pid=$!
ok=1
for _ in $(seq 1 10); do
  sleep 1
  if ! kill -0 "$pid" 2>/dev/null; then ok=0; break; fi
done
if [[ $ok == 1 ]]; then
  echo "the launcher stayed alive for 10 s"
  if command -v swift >/dev/null 2>&1; then
    window_status=0
    swift - <<'SWIFT' || window_status=$?
import CoreGraphics
import Foundation
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
let owners = Set(windows.compactMap { $0[kCGWindowOwnerName as String] as? String })
let found = owners.contains("Horizon") || owners.contains("horizon-launcher")
FileHandle.standardOutput.write("window owners: \(owners.sorted())\n".data(using: .utf8)!)
exit(found ? 0 : 1)
SWIFT
    if [[ $window_status -ne 0 ]]; then
      echo "::error::no on-screen Horizon window was found; log follows" >&2
      cat "$log" >&2
      kill "$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      exit 1
    fi
  else
    echo "warning: Swift is not installed; checked only that the process stayed alive"
  fi
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
else
  echo "::error::the launcher exited during startup; log follows" >&2
  cat "$log" >&2
  exit 1
fi
if grep -qiE 'panic|fatal|no Metal|failed to (create|open) (a )?window' "$log"; then
  echo "::error::the launcher log reports a startup failure:" >&2
  cat "$log" >&2
  exit 1
fi
echo "launcher log: $log"

if [[ ! -f "$game" ]]; then
  echo "warning: no game binary at $game; skipping the game checks"
  exit 0
fi

step "Game CLI"
"$game" --help >/dev/null
echo "the game's --help works"

if [[ -n "$resources" ]]; then
  step "Game offscreen smoke test (1500 frames)"
  scratch="$(mktemp -d)"
  HORIZON_HOME="$scratch/home" HORIZON_NO_AUDIO=1 "$game" \
    --resources "$resources" --game-dir "$scratch/game" --offscreen \
    --world smoke --frames 1500 --smoke-report "$scratch/smoke.json"
  [[ -s "$scratch/smoke.json" ]] || { echo "::error::no smoke report written" >&2; exit 1; }
  echo "smoke report: $scratch/smoke.json"
else
  echo "warning: set HORIZON_GAME_RESOURCES to also run the offscreen world (needs prepared resources)"
fi
