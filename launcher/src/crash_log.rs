//! What the launcher leaves behind when it starts and when it panics. A window launch has no
//! console anywhere, so a crash at start used to look like "it doesn't open": every start now
//! appends a line to `launcher.log` in the launcher's data folder, a panic and its backtrace go to
//! `launcher-crash.txt` beside it, and when the main thread panics Windows and macOS say where
//! that file is.
use horizon_launcher::backend;
use std::path::PathBuf;

pub const FILE: &str = "launcher-crash.txt";

/// What each start writes, so a launch that never reaches a window leaves a trace Finder's
/// discarded output does not.
pub const LOG: &str = "launcher.log";

const LOG_LIMIT: u64 = 64 * 1024;

pub fn path() -> PathBuf {
    backend::data_dir().join(FILE)
}

/// Appends one line to [`LOG`] in the launcher's data folder, keeping the file small: it is read
/// by hand, not rotated.
pub fn note(line: &str) {
    let file = backend::data_dir().join(LOG);
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > LOG_LIMIT) {
        let _ = std::fs::remove_file(&file);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
    {
        use std::io::Write;
        let _ = writeln!(
            file,
            "{} {line}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
    }
}

/// The line every start leaves in [`LOG`]: the version, the system, and — for a window launch,
/// whose output Finder throws away — the arguments it was started with.
fn start_line() -> String {
    let args = horizon_launcher::launch_args::restarted();
    let what = if horizon_launcher::launch_args::from_a_bundle() {
        format!("arguments {args:?}")
    } else {
        format!("{} argument(s)", args.len())
    };
    format!(
        "starting {} on {} {} with {what}",
        backend::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

/// Writes every panic to [`path`] (the newest one replaces the last), then lets the previous hook
/// print it as before. Also records the start itself, before anything can end it.
pub fn install() {
    note(&start_line());
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let panic = info.to_string();
        note(&format!("panic: {panic}"));
        let report = report(&panic);
        let file = path();
        let written = file
            .parent()
            .map(std::fs::create_dir_all)
            .transpose()
            .and_then(|_| std::fs::write(&file, &report))
            .is_ok();
        previous(info);
        // A worker thread's panic may be survived; the main thread's ends the launcher.
        if written && std::thread::current().name() == Some("main") {
            tell(&file, graphics_hint(&panic));
        }
    }));
}

/// What the player can do about a window that can't draw (#5, #8): GPUI draws with Direct3D 11
/// through DXGI 1.6, which Windows 10 has from version 1803 on, and old drivers refuse parts of it.
pub fn graphics_hint(panic: &str) -> Option<&'static str> {
    if panic.contains("Creating DXGI factory") {
        return Some(
            "This version of Windows is too old for the launcher's window: it needs Windows 10 \
             version 1803 or later (DXGI 1.6). Update Windows in Settings > Update & Security, \
             then open the launcher again.",
        );
    }
    (panic.contains("DirectX") || panic.contains("Direct3D")).then_some(
        "The graphics driver couldn't start Direct3D 11 for the launcher's window. Update the \
         graphics driver (from Intel, NVIDIA or AMD's site, not only Windows Update), then open \
         the launcher again.",
    )
}

fn report(panic: &str) -> String {
    let hint = graphics_hint(panic)
        .map(|h| format!("What to do: {h}\n\n"))
        .unwrap_or_default();
    format!(
        "Horizon Offline Launcher {} crashed\n\
         Time: {}\n\
         System: {} {}\n\n\
         {panic}\n\n\
         {hint}\
         Backtrace:\n{}\n\n\
         Please attach this file to an issue: \
         https://github.com/gerdaroot/Horizon-Offline-Launcher/issues/new?template=crash.yml\n",
        backend::VERSION,
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::backtrace::Backtrace::force_capture(),
    )
}

/// Windows: a message box naming the report, since nothing else shows that anything happened.
#[cfg(target_os = "windows")]
fn tell(file: &std::path::Path, hint: Option<&str>) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let hint = hint.map(|h| format!("{h}\n\n")).unwrap_or_default();
    let text = wide(&format!(
        "Horizon Offline Launcher crashed.\n\n{hint}The report is in:\n{}\n\nPlease attach it to an \
         issue on github.com/gerdaroot/Horizon-Offline-Launcher.",
        file.display()
    ));
    let caption = wide("Horizon Offline Launcher");
    // MB_OK | MB_ICONERROR
    unsafe { MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10) };
}

/// macOS: an alert naming the report, because a window that could not be made leaves nothing on
/// screen. `osascript` shows it in the player's own session and needs no permission for this.
#[cfg(target_os = "macos")]
fn tell(file: &std::path::Path, hint: Option<&str>) {
    let hint = hint.map(|h| format!("{h}\n\n")).unwrap_or_default();
    let message = format!(
        "{hint}The report is in:\n{}\n\nPlease attach it to an issue on \
         github.com/gerdaroot/Horizon-Offline-Launcher.",
        file.display()
    );
    let script = format!(
        "display alert \"Horizon Offline Launcher crashed\" message {} as critical",
        applescript_string(&message)
    );
    let _ = std::process::Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .status();
}

/// `text` as an AppleScript string literal: quotes, backslashes and line breaks escaped.
#[cfg(target_os = "macos")]
fn applescript_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn tell(_file: &std::path::Path, _hint: Option<&str>) {}

#[cfg(test)]
mod tests {
    #[test]
    fn the_report_names_the_panic_and_where_to_send_it() {
        let report = super::report("panicked at src/main.rs:1:1: no GPU");
        assert!(report.contains("no GPU"));
        assert!(report.contains("Backtrace:"));
        assert!(report.contains("issues/new?template=crash.yml"));
        assert!(!report.contains("What to do"));
    }

    /// #5 (Windows 10 1703) and #8 (an old Intel driver) said nothing a player could act on.
    #[test]
    fn directx_failures_say_what_to_update() {
        let old_windows = "failed to initialize DirectX: Creating DirectX devices: Creating DXGI \
                           factory: No such interface supported (0x80004002)";
        assert!(super::graphics_hint(old_windows).unwrap().contains("1803"));
        assert!(super::report(old_windows).contains("What to do: This version of Windows"));
        let old_driver =
            "window: Creating DirectX renderer\n\nCaused by:\n    0: Creating DirectX \
                          resources\n    1: El parámetro no es correcto. (0x80070057)";
        assert!(super::graphics_hint(old_driver)
            .unwrap()
            .contains("graphics driver"));
        assert!(super::graphics_hint("index out of bounds").is_none());
    }
}
