//! Whether the renderer may make compute pipelines on this device.
//!
//! macOS 10.15's Metal compiler on Intel HD Graphics (Ivy Bridge and Haswell
//! Macs) returns "Compiler encountered an internal error" for compute kernels,
//! although the adapter reports compute support. Every compute feature has a
//! CPU path, so they are switched off up front on those GPUs. The first
//! internal compiler error anywhere also switches the rest off for the session,
//! which keeps a driver bug from taking the renderer down.

use std::sync::atomic::{AtomicBool, Ordering};

/// Set once a compute pipeline failed with the driver's internal compiler error.
static FAILED: AtomicBool = AtomicBool::new(false);

/// Whether compute pipelines may still be made.
pub(super) fn available() -> bool {
    !FAILED.load(Ordering::Relaxed)
}

/// The major version of macOS, `None` off macOS or when it cannot be read.
fn macos_major() -> Option<u32> {
    #[cfg(target_os = "macos")]
    {
        use std::sync::OnceLock;
        static VERSION: OnceLock<Option<u32>> = OnceLock::new();
        *VERSION.get_or_init(|| {
            let out = std::process::Command::new("sysctl")
                .args(["-n", "kern.osproductversion"])
                .output()
                .ok()?;
            String::from_utf8_lossy(&out.stdout)
                .trim()
                .split('.')
                .next()?
                .parse()
                .ok()
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Whether this Metal GPU's compiler is known to fail compute kernels on this
/// macOS (`major`, `None` when it cannot be read: assume the old one).
///
/// Intel HD Graphics (Ivy Bridge, Haswell) and Iris (Broadwell) report compute
/// support to wgpu, but their Metal compiler failed every kernel on Catalina
/// (10.15), the last macOS those Macs run. Big Sur's compiler fixed it, so
/// every other Intel Mac keeps compute.
fn known_bad_on(backend: wgpu::Backend, name: &str, major: Option<u32>) -> bool {
    backend == wgpu::Backend::Metal
        && major.map_or(true, |major| major < 11)
        && name.contains("Intel")
        && (name.contains("HD Graphics") || name.contains("Iris"))
}

/// `known_bad_on` with this Mac's macOS version.
pub(super) fn known_bad(backend: wgpu::Backend, name: &str) -> bool {
    known_bad_on(backend, name, macos_major())
}

/// Whether compute may be used: `wanted` is what the device's limits and
/// downlevel flags allow. `HORIZON_NO_COMPUTE` turns it off, `HORIZON_COMPUTE`
/// forces it on (for A/B checks on a GPU known to be bad), and a known-bad GPU
/// or an earlier internal compiler error turns it off.
pub(super) fn usable(adapter: &wgpu::Adapter, wanted: bool) -> bool {
    let info = adapter.get_info();
    if std::env::var_os("HORIZON_COMPUTE").is_some_and(|v| v != "0") {
        return wanted;
    }
    let known_bad = known_bad(info.backend, &info.name);
    if !available() || known_bad {
        if known_bad {
            FAILED.store(true, Ordering::Relaxed);
            warn_once(&format!(
                "Horizon renderer: compute shaders off on {} (Metal's compiler fails them on this \
                 GPU); sprites, entity poses, culling and frame generation use the CPU",
                info.name
            ));
        }
        return false;
    }
    if std::env::var_os("HORIZON_NO_COMPUTE").is_some_and(|v| v != "0") {
        FAILED.store(true, Ordering::Relaxed);
        warn_once(
            "Horizon renderer: compute shaders off (HORIZON_NO_COMPUTE); sprites, entity poses, \
             culling and frame generation use the CPU",
        );
        return false;
    }
    wanted
}

/// Remembers an internal compiler error, after which compute is off for the
/// rest of the session.
pub(super) fn note(error: &wgpu::Error) {
    note_text(&error.to_string());
}

/// `note` for an error that was turned into a message (a caught panic, a pack's
/// refusal) rather than kept as a `wgpu::Error`.
pub(super) fn note_text(text: &str) {
    if text.contains("Internal error") || text.contains("internal compiler error") {
        FAILED.store(true, Ordering::Relaxed);
    }
}

fn warn_once(message: &str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| log::warn!("{message}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::Backend;

    #[test]
    fn the_metal_compilers_that_fail_every_kernel_are_known() {
        for name in [
            "Intel HD Graphics 4000",
            "Intel HD Graphics 5000",
            "Intel HD Graphics 4600",
            "Intel(R) Iris(TM) Graphics 6100",
        ] {
            assert!(known_bad_on(Backend::Metal, name, Some(10)), "{name}");
            // A failed version read is treated as the old macOS.
            assert!(known_bad_on(Backend::Metal, name, None), "{name}");
        }
        // Big Sur and later fixed the compiler: those Intel Macs keep compute.
        for name in [
            "Intel HD Graphics 630",
            "Intel(R) Iris(TM) Plus Graphics 640",
        ] {
            assert!(!known_bad_on(Backend::Metal, name, Some(11)), "{name}");
            assert!(!known_bad_on(Backend::Metal, name, Some(15)), "{name}");
        }
        // Apple Silicon, AMD Macs, and Intel GPUs on other backends keep compute.
        for (backend, name) in [
            (Backend::Metal, "Apple M1"),
            (Backend::Metal, "AMD Radeon Pro 5500M"),
            (Backend::Vulkan, "Intel(R) HD Graphics 4000 (IVB GT2)"),
            (Backend::Gl, "Intel HD Graphics 4000"),
        ] {
            assert!(!known_bad_on(backend, name, Some(10)), "{name}");
        }
    }
}
