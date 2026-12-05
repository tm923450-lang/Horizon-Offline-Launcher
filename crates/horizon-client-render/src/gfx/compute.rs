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

/// Whether this Metal GPU's compiler is known to fail compute kernels.
///
/// Intel HD Graphics (Ivy Bridge, Haswell) and Iris (Broadwell) report compute
/// support to wgpu, but their Metal compiler fails every kernel on macOS 10.15.
/// The CPU paths draw the same thing; only their speed differs.
pub(super) fn known_bad(backend: wgpu::Backend, name: &str) -> bool {
    backend == wgpu::Backend::Metal
        && name.contains("Intel")
        && (name.contains("HD Graphics") || name.contains("Iris"))
}

/// Whether compute may be used: `wanted` is what the device's limits and
/// downlevel flags allow. `HORIZON_NO_COMPUTE` turns it off, `HORIZON_COMPUTE`
/// forces it on (for A/B checks on a GPU known to be bad), and a known-bad GPU
/// or an earlier internal compiler error turns it off.
pub(super) fn usable(adapter: &wgpu::Adapter, wanted: bool) -> bool {
    let info = adapter.get_info();
    if std::env::var_os("HORIZON_COMPUTE").is_some() {
        return wanted;
    }
    if !available() || known_bad(info.backend, &info.name) {
        if known_bad(info.backend, &info.name) {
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
    let text = error.to_string();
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
            assert!(known_bad(Backend::Metal, name), "{name}");
        }
        // Apple Silicon, AMD Macs, and Intel GPUs on other backends keep compute.
        for (backend, name) in [
            (Backend::Metal, "Apple M1"),
            (Backend::Metal, "AMD Radeon Pro 5500M"),
            (Backend::Vulkan, "Intel(R) HD Graphics 4000 (IVB GT2)"),
            (Backend::Gl, "Intel HD Graphics 4000"),
        ] {
            assert!(!known_bad(backend, name), "{name}");
        }
    }
}
