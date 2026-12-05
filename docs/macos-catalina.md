# macOS 10.15.7 (Catalina)

Both programs are Rust: the launcher (GPUI Fast) and the game (wgpu). Catalina is **Intel only**, so
this is about the `x86_64-apple-darwin` build; an ARM64 Mac cannot run Catalina and its build is
untouched.

## What had to change

- **Launcher UI backend pinned to GPUI Fast 0.1.12.** 0.1.13 (2 November 2026) moved its Apple
  renderer to `objc2-metal` and needs **macOS 12 and Xcode 26**; a Catalina Mac cannot start it.
  0.1.12's Apple backend targets **10.15.7** itself (its build script passes
  `-mmacosx-version-min=10.15.7`). `launcher/Cargo.toml` pins `=0.1.12` so `cargo update` cannot
  raise the minimum again. The launcher code compiles unchanged against it.
- **Metal shaders: precompiled on Intel, at run time on Apple silicon.** 0.1.12's build-time Metal
  step hardcodes `10.15.7`, which is valid for the Intel Catalina target but does not exist on
  arm64. Intel builds keep the precompiled library (the first window has nothing to compile);
  arm64 builds use the `macos-runtime-shaders` Cargo feature and compile the same shaders on first
  launch. This keeps one source tree buildable for both.
- **The release build states its minimum OS.** The Intel jobs set
  `MACOSX_DEPLOYMENT_TARGET=10.15`; the game's C dependency (mimalloc) and every Rust crate then
  target Catalina, and `tools/check_macos_deployment.sh` reads the Mach-O `LC_BUILD_VERSION` back
  and fails the build if anything says 10.16 or newer.
- **The launcher is a real `.app`.** `packaging/macos/package.sh` builds `Horizon.app` with the
  icon, an `LSMinimumSystemVersion` of 10.15.0 for the Intel build, and an ad-hoc signature, and
  ships it in `horizon-launcher-macos-x64.zip`. The existing updater already replaces a whole
  bundle when it runs from one. Older releases were bare binaries; those still update to the new
  binary as before.
- **No self-update on Catalina.** Launcher releases after 2 November 2026 use GPUI 0.1.13, which
  cannot start on 10.15. `backend::launcher_self_update_possible()` hides those updates on macOS
  below 12, so a working Catalina launcher can never replace itself with one that will not open.
  Update a Catalina copy by downloading a newer Catalina build (the same function is why the
  launcher reports no launcher update there).
- **No promotions or shop.** The Discord, sponsor, website and official-server links are empty
  and no longer fetched from `links.json`; the sponsor cards, the Sculk partner banners and the
  official server are never drawn. The cosmetics shop and its service requests are off too (the
  game runs with `HORIZON_COSMETICS=0`), so nothing in the window is for sale. The window keeps
  its own identity, the Play/Versions/Settings pages and all game functionality; the Mods browser
  still opens its community registry pages (see Known limits).
- **The game already guards newer Metal APIs.** wgpu-hal checks `available!(macos = …)` for every
  Metal 3/Metal 4 feature, and the `MTLResidencySet` code is only reachable from ray tracing, which
  the game never uses. winit 0.30 targets 10.15. The shipped Nightly's `horizon-client`,
  `horizon-ctl` and `horizon-prepare` all declare macOS 10.12.0 (checked with the Mach-O load
  commands), so resource preparation works on Catalina too. The minimum OS is now enforced by the
  build and checked by CI.
- **Compute kernels fail soft on old Metal drivers.** macOS 10.15's Metal compiler on Intel HD
  Graphics (HD 4000/5000/4600, Iris) answers Horizon's compute kernels with `Compiler encountered an
  internal error` while their pipelines are built; wgpu's default error handler made the first one a
  fatal panic on the loading screen. Those kernels only speed up optional paths — one index list per
  frame (flat section draws), animated sprites, GPU entity skinning, GPU culling, displacement in
  shader packs and frame timing — and each compute pipeline is built under a validation/internal
  error scope, with a CPU, per-section or no-timing path behind it. On those Intel Metal GPUs on
  macOS 10.15 (or when the version cannot be read) all of the renderer's own compute paths are
  switched off before the first pipeline is built (`gfx/compute.rs`), and the first internal
  compiler error in one of them switches the rest off for the session. A shader pack's own compute
  programs are caught and skipped, as they always were. Big Sur's compiler fixed this, so Intel
  Macs on macOS 11 and later keep compute. Frame Generation (FSR 3.1) is checked once before it is
  switched on and stays off where its pipelines cannot be built. `HORIZON_NO_COMPUTE=1` forces the
  same safe path on any Mac; `HORIZON_COMPUTE=1` (or `HORIZON_COMPUTE=0` to turn that off) forces
  compute on for A/B checks. The game logs, for example, `compute shaders off on Intel HD Graphics
  4000 (Metal's compiler fails them on this GPU); sprites, entity poses, culling and frame
  generation use the CPU`, and keeps rendering.

## Build

### On the Catalina Mac itself

Xcode 12.4 (the last Catalina Xcode, SDK 11) or its command line tools is enough; Rust 1.95+ still
supports 10.12 hosts.

```sh
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# launcher
cd launcher && cargo build --release
# game (the client is the big build; use --profile fast for a quicker, still optimized one)
cd .. && cargo build --release -p horizon-client --bin horizon-client
```

The default Rust deployment target on x86_64 is 10.12, so a local build on Catalina is already
Catalina-compatible. To be explicit, `MACOSX_DEPLOYMENT_TARGET=10.15 cargo build --release` works
too.

### On a newer Intel Mac (or CI)

```sh
rustup target add x86_64-apple-darwin
cd launcher
MACOSX_DEPLOYMENT_TARGET=10.15 cargo build --release --target x86_64-apple-darwin
cd ..
packaging/macos/package.sh launcher/target/x86_64-apple-darwin/release/horizon-launcher 0.0.0 dist x64
tools/check_macos_deployment.sh dist/Horizon.app/Contents/MacOS/horizon-launcher
```

An Apple silicon build uses `cargo build --release --features macos-runtime-shaders` (the
`launcher.yml` arm64 job does this); the Intel Catalina build uses the precompiled default.

`package.sh` needs `dmgbuild` for the `.dmg` (in a venv: `python3 -m venv .venv && .venv/bin/pip
install dmgbuild==1.6.5`); the zip it writes is the file the launcher updates itself from.

## Verify

### On the target machine

Run this **from Terminal in a logged-in desktop session** (a window cannot be opened over SSH):

```sh
tools/macos_catalina_test.sh \
  /Applications/Horizon.app/Contents/MacOS/horizon-launcher \
  ./horizon-client
```

It prints `sw_vers`, checks both binaries' minimum OS, runs the launcher CLI, keeps the launcher
window open for ten seconds, fails if it exits or logs a startup error, and (when Swift is
available) uses Core Graphics to require an on-screen Horizon window. It then checks the game's
`--help`. Set `HORIZON_GAME_RESOURCES` to a prepared resources folder to also run a 1500-frame
offscreen world. That last step is the strongest proof that Metal rendering works.

The first launch of an ad-hoc signed download needs **right-click → Open** (macOS 10.15–14) or
System Settings → Privacy & Security → **Open Anyway** (macOS 15+); after that it opens normally.

### In CI

`.github/workflows/macos-catalina.yml` runs on every push to a `freebuff/**` branch and on demand:

- `launcher-tests` — the launcher's whole test suite on Linux.
- `launcher-macos-x64` — a native Intel build on `macos-15-intel` with
  `MACOSX_DEPLOYMENT_TARGET=10.15`, packaged as `Horizon.app`, `vtool`-checked, `--version` run,
  and then launched: the job fails unless Core Graphics reports an on-screen Horizon window.
- `game-macos-x64` — the game's release client on `macos-15-intel`, `vtool`-checked, signed ad hoc
  and run through `--help`.
- `catalina-self-hosted` — the real test, only when dispatched with `run_on_catalina`: it builds
  and runs `tools/macos_catalina_test.sh` on a self-hosted Mac with the labels
  `self-hosted`, `macos`, `catalina`.

`macos-15-intel` is GitHub's Intel image; it runs macOS 15, **not** 10.15. GitHub has no Catalina
image (macOS 13 was retired in December 2025, macOS 14 in November 2026). The Intel job therefore
proves that a Catalina-targeted binary builds, opens its Metal device, builds every pipeline (with
compute and with `HORIZON_NO_COMPUTE=1`) and starts on Intel macOS; only a Catalina machine proves
the last mile.

`.github/workflows/catalina-release.yml` is the launcher-and-game release run for that machine
class. On `macos-15-intel` it builds the Intel client and launcher, starts the renderer both ways,
publishes the fork's signed `nightly` game build, installs it through the launcher's own signed
download (the same code path players use), packages `Horizon.app` in a `.dmg`, mounts the `.dmg` and
opens the app from it, then publishes both as pre-releases. That is the closest test to Catalina
available without Catalina hardware: the OS and GPU are still macOS 15 on Apple's virtualized
Intel GPU, so it cannot reproduce a 10.15 Metal-compiler bug — the compute-off rule above is what
covers that — but every path around the compiler is exercised for real.

## Installing the Catalina launcher

Download `horizon-launcher-macos-x64.dmg` from this repository's `catalina-launcher` pre-release,
open it and drag **Horizon** to **Applications**. The launcher reads its releases from this fork:
the current Nightly there is built with the compute fix, so **Install** on it, then **Prepare**
(using Minecraft 26.3 from the official launcher or from Prism Launcher, MultiMC, the Modrinth App
or ATLauncher — it finds them by itself) and **Play**. Nothing needs to be imported by hand.

## Getting a 10.15.7 machine to test on

In order of how directly it tests the target:

1. **A real Intel Mac that supports Catalina** — MacBook (2015+), MacBook Air (2012+), MacBook Pro
   (2012+), Mac mini (2012+), iMac (2012+), iMac Pro, Mac Pro (2013). This is the only way to test
   the actual OS, and the script above is all it needs.
2. **A macOS 10.15 VM on an Intel Mac** — VMware Fusion 12/13 can run a Catalina guest on Apple
   hardware, but its Metal acceleration for macOS guests starts with Big Sur; a Catalina VM has
   **no Metal**, so it can run the CLI checks and `horizon-prepare`, not the launcher window or the
   game renderer. VirtualBox's macOS guests are experimental and not recommended. Apple's licence
   allows macOS VMs only on Apple-branded hardware.
3. **A cloud Intel Mac** — MacStadium, MacinCloud and AWS EC2 `mac1.metal` are real Mac minis with
   Metal. Ask for macOS 10.15.7; EC2's `mac1` AMIs included Catalina. This is the only way to run
   the OS (and a real GPU) without owning the hardware, and it is billed hourly.
   GitHub Actions' `macos-15-intel` image is what this repository uses instead: no 10.15, but a real
   Intel Mac VM with a Metal device, used by `catalina-release.yml` to run the launcher, the
   installer and the renderer on every release (see above).
4. **QEMU/OpenCore** — works on Intel hardware, but macOS guests on non-Apple hosts are not licensed
   by Apple. This project does not recommend it and CI cannot provide it.
5. **GitHub Actions** — no Catalina runner. Use the Intel job for the build check, and register a
   self-hosted Catalina Mac for the real run. A self-hosted runner that runs as a LaunchAgent needs
   a logged-in console session for the launcher window to appear.

## Known limits

- 2012–2015 Intel GPUs (HD 4000/5000/Iris) support Metal, so the game runs, but at low render
  distances. The in-game Graphics screen has the same settings as on any platform. Where their
  Metal compiler cannot build a compute kernel (see above), the CPU or per-section fallback keeps
  the frame correct and costs performance.
- The game needs resources prepared from the player's own Minecraft install (`horizon-prepare`);
  playing does not need Java, preparing does.
- The **Mods** browser still reads Horizon's public mod registry (and, when reachable, its ratings);
  that is functionality, not a promotion, and it needs the internet. The Play and Versions pages
  work offline once a version is installed.
- Catalina builds do not self-update the launcher (see above); the **game** still updates through
  the launcher as Nightlies.
- An ad-hoc signature is not notarized. Without an Apple Developer ID that is the most a fork can
  do; the right-click → Open step is expected once per download.
