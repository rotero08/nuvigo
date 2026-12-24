//! Messages outside of Nuvio, for when there is no terminal and no player to show them in.

use crate::nuvio::Version;
use crate::paths::Paths;
use crate::{config, flags};
use anyhow::Result;
use std::path::Path;
use std::process::{Command, Stdio};

const TITLE: &str = "Nuvigo";

/// A notification that goes away by itself.
pub fn notify(text: &str) {
    crate::log!("{text}");
    show(text);
}

pub fn show(text: &str) {
    #[cfg(target_os = "linux")]
    start(message().args([TITLE, text]));
    #[cfg(target_os = "macos")]
    start(Command::new("osascript").args([
        "-e",
        "on run a",
        "-e",
        "display notification (item 1 of a) with title (item 2 of a)",
        "-e",
        "end run",
        text,
        TITLE,
    ]));
    #[cfg(windows)]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $n = New-Object System.Windows.Forms.NotifyIcon; \
                      $n.Icon = [System.Drawing.SystemIcons]::Information; $n.Visible = $true; \
                      $n.ShowBalloonTip(10000, $env:NM_TITLE, $env:NM_TEXT, 'Info'); Start-Sleep 12; $n.Dispose()";
        start(Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).env("NM_TITLE", TITLE).env("NM_TEXT", text));
    }
}

/// A notification with our name and icon.
#[cfg(target_os = "linux")]
fn message() -> Command {
    let mut command = Command::new("notify-send");
    command.args(["--app-name", TITLE, "--hint", "string:desktop-entry:nuvigo", "--icon"]);
    command.arg(crate::install::icon().unwrap_or_else(|| "nuvigo".into()));
    command
}

/// The reason why nothing started.
pub fn fail(text: &str) {
    crate::log!("{text}");
    #[cfg(windows)]
    message_box(text, windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR);
    #[cfg(target_os = "macos")]
    start(Command::new("osascript").args([
        "-e",
        "on run a",
        "-e",
        "display alert (item 2 of a) message (item 1 of a) as critical",
        "-e",
        "end run",
        text,
        TITLE,
    ]));
    #[cfg(target_os = "linux")]
    start(Command::new("notify-send").args(["--app-name", TITLE, "--icon", "dialog-error", "--urgency", "critical", TITLE, text]));
}

/// Good news after an installation started with a double click. In a terminal the text is enough,
/// and on Windows there always is one.
pub fn done(text: &str) {
    println!("{text}");
    #[cfg(not(windows))]
    if !has_terminal() {
        show(text);
    }
}

pub fn has_terminal() -> bool {
    use std::io::IsTerminal;
    std::io::stdout().is_terminal()
}

// ---- The offer of a prompt ----

/// Tells a developer about raised flags, with a button that copies the prompt. It runs in a process of its own,
/// so that the message can wait for an answer longer than Nuvio is open.
pub fn offer(version: &Version) {
    worker(&["offer", &version.to_string()]);
}

/// The other end of `offer`.
pub fn ask_and_copy(version: &str) -> Result<()> {
    let paths = Paths::find()?;
    if ask(&flags::notice(&paths, &Version::released(version)), "Copy the prompt") {
        let chosen = config::load(&paths.config_file()).map(|l| l.config.nuvio.path).unwrap_or_default();
        if let Some(repair) = flags::repair(&paths, &chosen, false, "")? {
            repair.hand_over(&paths)?;
            show("The prompt is copied. Paste it to an AI agent that can edit code, like Claude Code or Codex");
        }
    }
    Ok(())
}

/// Shows a text with a button, and waits until it is pressed or the message goes away.
#[allow(unused_variables)]
fn ask(text: &str, button: &str) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_YESNO};
        message_box(&format!("{text}\n\n{button}?"), MB_ICONWARNING | MB_YESNO) == IDYES
    }
    #[cfg(target_os = "macos")]
    {
        let script = ["on run a", "display dialog (item 1 of a) with title (item 2 of a) buttons {\"Later\", item 3 of a} default button 2", "end run"];
        said(Command::new("osascript").args(script.iter().flat_map(|l| ["-e", l])).args([text, TITLE, button])).contains(button)
    }
    #[cfg(target_os = "linux")]
    {
        let mut command = message();
        command.args(["--expire-time", "120000"]);
        let answer = said(command.arg(format!("--action=copy={button}")).args([TITLE, text]));
        answer.trim() == "copy"
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    false
}

/// What a program printed. Without a button in its messages an old notify-send prints nothing.
#[cfg(unix)]
fn said(command: &mut Command) -> String {
    let output = command.stdin(Stdio::null()).stderr(Stdio::null()).output();
    output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// Puts the text of a file in the clipboard.
pub fn copy(file: &Path) {
    worker(&["copy", &file.to_string_lossy()]);
}

/// The other end of `copy`. On Linux the clipboard belongs to the program that filled it, so this
/// one stays until something else is copied.
pub fn hold(file: &str) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    let mut clipboard = arboard::Clipboard::new()?;
    #[cfg(target_os = "linux")]
    {
        use arboard::SetExtLinux;
        clipboard.set().wait().text(text)?;
    }
    #[cfg(not(target_os = "linux"))]
    clipboard.set_text(text)?;
    Ok(())
}

fn worker(arguments: &[&str]) {
    let Ok(program) = std::env::current_exe() else { return };
    let mut command = Command::new(program);
    command.arg("worker").args(arguments);
    // Closing the terminal must not take it along.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    start(&mut command);
}

/// Nothing waits for these programs: without a desktop, some of them never end.
fn start(command: &mut Command) {
    if let Ok(mut child) = hidden(command).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        std::thread::spawn(move || child.wait());
    }
}

/// On Windows a terminal program opens a window, unless it is told not to.
pub fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    command
}

/// Work that nobody waits for leaves the computer to everything else.
pub fn in_background(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn nice(more: std::ffi::c_int) -> std::ffi::c_int;
        }
        // SAFETY: nothing else of this process is used between its two halves, and `nice` is made for that place.
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(command, || {
                nice(15);
                Ok(())
            });
        }
    }
    command
}

#[cfg(windows)]
fn message_box(text: &str, kind: u32) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_SETFOREGROUND, MessageBoxW};
    let wide = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide(TITLE).as_ptr(), kind | MB_SETFOREGROUND) }
}
