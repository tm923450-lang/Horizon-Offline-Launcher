//! The command line this program was started with, without what macOS adds to it.
//!
//! A `.app` opened from Finder (or with `open`) is started with its process serial number as an
//! argument — `-psn_0_1234567` — on macOS 10.15 and earlier, the versions the Intel build targets.
//! It is not a command and nothing may read it as one: the CLI parser treats an unknown argument
//! as a usage error and exits, so a double-clicked Horizon.app opened and closed again at once,
//! with no window and nothing in a log the player could find.
use std::ffi::OsString;

/// What LaunchServices adds: `-psn_` and the process serial number.
const PROCESS_SERIAL: &str = "-psn_";

/// Drops the process serial number from this process's own arguments, in place, so every later
/// reader — the CLI parser first — sees the line the player gave, not the one LaunchServices
/// added. Called once, before anything parses the line (`console::attach_for_cli`).
pub fn drop_launch_services_arguments() {
    #[cfg(target_os = "macos")]
    // SAFETY: `_NSGetArgc` and `_NSGetArgv` point at the process's argument vector, which lives as
    // long as the process and is NULL-terminated; only its pointers are moved (toward the front,
    // keeping their order) and its count lowered.
    unsafe {
        use std::os::raw::{c_char, c_int};
        unsafe extern "C" {
            fn _NSGetArgc() -> *mut c_int;
            fn _NSGetArgv() -> *mut *mut *mut c_char;
        }
        let (argc, argv) = (_NSGetArgc(), _NSGetArgv());
        if argc.is_null() || argv.is_null() || (*argv).is_null() {
            return;
        }
        let count = (*argc).max(0) as usize;
        let args = std::slice::from_raw_parts_mut(*argv, count + 1);
        let kept = keep_arguments(args, count);
        *argc = kept as c_int;
    }
}

/// Moves the arguments that are not process serial numbers to the front of `argv`, keeping their
/// order, writes the NULL terminator where the kept ones end, and returns how many were kept.
///
/// # Safety
/// `argv[..argc]` must hold NULL or pointers to NUL-terminated strings, and `argv` must have room
/// for a terminator at index `argc` (the process's own vector is NULL-terminated).
#[cfg(any(test, target_os = "macos"))]
unsafe fn keep_arguments(argv: &mut [*mut std::os::raw::c_char], argc: usize) -> usize {
    let mut kept = 0usize;
    for i in 0..argc.min(argv.len()) {
        let arg = argv[i];
        let serial = !arg.is_null()
            && std::ffi::CStr::from_ptr(arg)
                .to_bytes()
                .starts_with(PROCESS_SERIAL.as_bytes());
        if !serial {
            argv[kept] = arg;
            kept += 1;
        }
    }
    if kept < argv.len() {
        argv[kept] = std::ptr::null_mut();
    }
    kept
}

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
    use super::{keep_arguments, without_launch_services};
    use std::ffi::{CStr, CString, OsString};
    use std::os::raw::c_char;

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

    /// The runtime path: the process's own argument vector, moved in place.
    #[test]
    fn the_argument_vector_keeps_its_order_without_the_serial_number() {
        let args = [
            CString::new("/Applications/Horizon.app/Contents/MacOS/horizon-launcher").unwrap(),
            CString::new("-psn_0_1234567").unwrap(),
            CString::new("--version").unwrap(),
        ];
        let mut vector: Vec<*mut c_char> = args
            .iter()
            .map(|arg| arg.as_ptr() as *mut c_char)
            .chain([std::ptr::null_mut()])
            .collect();
        let kept = unsafe { keep_arguments(&mut vector, args.len()) };
        assert_eq!(kept, 2);
        let read = |i: usize| unsafe { CStr::from_ptr(vector[i]).to_bytes() };
        assert_eq!(
            read(0),
            b"/Applications/Horizon.app/Contents/MacOS/horizon-launcher"
        );
        assert_eq!(read(1), b"--version");
        assert!(vector[2].is_null());
    }

    /// A launch with nothing to drop is left exactly as it was.
    #[test]
    fn a_line_without_a_serial_number_is_unchanged() {
        let args = [CString::new("horizon-launcher").unwrap()];
        let mut vector: Vec<*mut c_char> = args
            .iter()
            .map(|arg| arg.as_ptr() as *mut c_char)
            .chain([std::ptr::null_mut()])
            .collect();
        let before = vector.clone();
        let kept = unsafe { keep_arguments(&mut vector, args.len()) };
        assert_eq!(kept, 1);
        assert_eq!(vector[0], before[0]);
        assert!(vector[1].is_null());
    }
}
