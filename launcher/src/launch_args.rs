//! The command line this program was started with, without what macOS adds to it.
//!
//! A `.app` opened from Finder (or with `open`) is started with its process serial number as an
//! argument — `-psn_0_1234567` — on macOS 10.15 and earlier, the versions the Intel build targets.
//! It is not a command and nothing may read it as one: the CLI parser treats an unknown argument
//! as a usage error and exits, so a double-clicked Horizon.app opened and closed again at once,
//! with no window and nothing in a log the player could find.
use std::ffi::OsString;

/// Drops the process serial number from this process's own arguments, in place, so every later
/// reader — the CLI parser first — sees the line the player gave, not the one LaunchServices
/// added. Called once, before anything parses the line (`console::attach_for_cli`).
pub fn drop_launch_services_arguments() {
    #[cfg(target_os = "macos")]
    // SAFETY: `_NSGetArgc` and `_NSGetArgv` point at the process's argument vector, which lives as
    // long as the process; only its pointers are moved (toward the front, keeping their order) and
    // its count lowered, plus the terminator written where the vector already ends.
    unsafe {
        use std::ffi::CStr;
        use std::os::raw::{c_char, c_int};
        unsafe extern "C" {
            fn _NSGetArgc() -> *mut c_int;
            fn _NSGetArgv() -> *mut *mut *mut c_char;
        }
        let (argc, argv) = (_NSGetArgc(), _NSGetArgv());
        if argc.is_null() || argv.is_null() || (*argv).is_null() {
            return;
        }
        let args = *argv;
        let count = (*argc).max(0) as usize;
        let mut kept = 0usize;
        for i in 0..count {
            let arg = *args.add(i);
            let serial = !arg.is_null() && CStr::from_ptr(arg).to_bytes().starts_with(b"-psn_");
            if !serial {
                *args.add(kept) = arg;
                kept += 1;
            }
        }
        *argc = kept as c_int;
        *args.add(kept) = std::ptr::null_mut();
    }
}

/// What LaunchServices adds: `-psn_` and the process serial number.
const PROCESS_SERIAL: &str = "-psn_";

/// `args` without the process serial number macOS gives a program it opens from Finder.
pub fn without_launch_services(args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    args.into_iter()
        .filter(|arg| !arg.to_str().is_some_and(|a| a.starts_with(PROCESS_SERIAL)))
        .collect()
}

/// This process's arguments, `argv[0]` included (what the CLI parser wants).
pub fn current() -> Vec<OsString> {
    without_launch_services(std::env::args_os())
}

/// The arguments after `argv[0]`: what a launcher this program starts again is given.
pub fn restarted() -> Vec<OsString> {
    current().into_iter().skip(1).collect()
}

/// Whether this program runs from inside a `.app` bundle, where the launcher was double-clicked
/// and has no terminal to report a command-line error in.
pub fn from_a_bundle() -> bool {
    #[cfg(target_os = "macos")]
    {
        std::env::current_exe()
            .is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::without_launch_services;
    use std::ffi::OsString;

    fn kept(args: &[&str]) -> Vec<String> {
        without_launch_services(args.iter().map(OsString::from))
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect()
    }

    /// The bug this module exists for: a Finder launch must not look like a bad subcommand.
    #[test]
    fn the_finder_process_serial_number_is_not_an_argument() {
        assert_eq!(
            kept(&[
                "/Applications/Horizon.app/Contents/MacOS/horizon-launcher",
                "-psn_0_1234567",
            ]),
            ["/Applications/Horizon.app/Contents/MacOS/horizon-launcher"]
        );
        // Wherever it lands, and in front of a real command.
        assert_eq!(
            kept(&["horizon-launcher", "-psn_0_1", "--version"]),
            ["horizon-launcher", "--version"]
        );
    }

    #[test]
    fn arguments_that_only_look_like_the_process_serial_number_stay() {
        assert_eq!(
            kept(&["horizon-launcher", "-psn", "psn_0_1", "-psnX"]),
            ["horizon-launcher", "-psn", "psn_0_1", "-psnX"]
        );
    }
}
