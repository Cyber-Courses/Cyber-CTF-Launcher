//! Opening Cyber CTF once at the player's next sign-in, while the setup waits for a restart or a
//! new login (WSL 2 or Hyper-V turned on, a group joined): the setup then picks up where it was.
//! Windows: the player's own `RunOnce` (Windows removes it when it runs). macOS: a launch agent
//! in `~/Library/LaunchAgents`. Linux: an XDG autostart entry. Each is the player's own, needs no
//! admin rights, and the app removes the macOS and Linux ones when it starts ([`forget`]).

use std::path::{Path, PathBuf};

/// The entry's name: `RunOnce`'s value, the launch agent's label, the autostart file's.
#[cfg(any(windows, test))]
const NAME: &str = "CyberCTF";
#[cfg(any(target_os = "macos", test))]
const LABEL: &str = "org.cyberctf.desktop.reopen";

/// Asks the system to open this app once at the next sign-in; whether it was written. A unit
/// test never reaches the machine's sign-in, its tools scripted or not.
pub fn register() -> bool {
    #[cfg(test)]
    if crate::testing::tool_set().is_none() {
        return false;
    }
    if !crate::platform::exec::tools_in_use().are_the_machines() {
        return false;
    }
    let Some(exe) = launch_path() else { return false };
    write(&exe)
}

/// Removes what [`register`] wrote: the app is open again (or the wait is over).
pub fn forget() {
    #[cfg(windows)]
    crate::platform::sys::delete_user_registry_value(RUN_ONCE, NAME);
    #[cfg(not(windows))]
    if let Some(file) = entry_file() {
        let _ = std::fs::remove_file(file);
    }
}

/// What opens this app: the `AppImage` (Linux, not its mount), else the running executable.
fn launch_path() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(image) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Some(image);
    }
    std::env::current_exe().ok()
}

#[cfg(windows)]
const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";

#[cfg(windows)]
fn write(exe: &Path) -> bool {
    super::restart::reopen_line_for(exe).is_some_and(|line| crate::platform::sys::set_user_registry_string(RUN_ONCE, NAME, &line))
}

#[cfg(not(windows))]
fn write(exe: &Path) -> bool {
    let Some(file) = entry_file() else { return false };
    let Some(text) = entry_text(exe) else { return false };
    file.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok()) && std::fs::write(&file, text).is_ok()
}

/// Where the entry lives: the launch agent (macOS) or the autostart file (Linux).
#[cfg(not(windows))]
fn entry_file() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        Some(crate::platform::home_dir()?.join("Library/LaunchAgents").join(format!("{LABEL}.plist")))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|d| d.is_absolute())
            .or_else(|| crate::platform::home_dir().map(|h| h.join(".config")))?;
        Some(config.join("autostart").join("cyberctf-reopen.desktop"))
    }
}

#[cfg(not(windows))]
fn entry_text(exe: &Path) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        launch_agent(exe)
    }
    #[cfg(not(target_os = "macos"))]
    {
        autostart_entry(exe)
    }
}

/// The launch agent that opens the app's bundle (`open`, as the Dock does) once at login, or the
/// executable itself outside one (a dev build).
#[cfg(any(target_os = "macos", test))]
fn launch_agent(exe: &Path) -> Option<String> {
    let exe = exe.to_str()?;
    let args = match bundle_of(exe) {
        Some(app) => vec!["/usr/bin/open".to_string(), app.to_string()],
        None => vec![exe.to_string()],
    };
    let args: String = args.iter().map(|a| ["<string>", &xml_escape(a), "</string>"].concat()).collect();
    Some(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\
         <key>Label</key><string>{LABEL}</string>\
         <key>ProgramArguments</key><array>{args}</array>\
         <key>RunAtLoad</key><true/>\
         <key>LaunchOnlyOnce</key><true/>\
         </dict></plist>\n"
    ))
}

/// The `.app` bundle `exe` runs from (`…/Cyber CTF.app/Contents/MacOS/cyberctf-desktop`).
#[cfg(any(target_os = "macos", test))]
fn bundle_of(exe: &str) -> Option<&str> {
    let end = exe.find(".app/Contents/MacOS/")? + ".app".len();
    Some(&exe[..end])
}

#[cfg(any(target_os = "macos", test))]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The XDG autostart entry that opens `exe` at the next login (GNOME, KDE and the others read
/// `~/.config/autostart`). None for a path the entry's line can't hold.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn autostart_entry(exe: &Path) -> Option<String> {
    let exe = exe.to_str()?;
    if exe.chars().any(char::is_control) {
        return None;
    }
    Some(format!("[Desktop Entry]\nType=Application\nName=Cyber CTF\nExec={}\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n", exec_quoted(exe)))
}

/// `exe` as one argument of a desktop entry's `Exec` (the spec's quoting: inside double quotes,
/// `"`, `` ` ``, `$` and `\` escaped; `%` doubled, as field codes start with it).
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn exec_quoted(exe: &str) -> String {
    let mut out = String::from("\"");
    for c in exe.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_agent_opens_the_bundle_once_at_login() {
        let plist = launch_agent(Path::new("/Applications/Cyber CTF.app/Contents/MacOS/cyberctf-desktop")).unwrap();
        assert!(plist.contains("<string>/usr/bin/open</string><string>/Applications/Cyber CTF.app</string>"));
        assert!(plist.contains("<key>RunAtLoad</key><true/>"));
        assert!(plist.contains(&format!("<key>Label</key><string>{LABEL}</string>")));
        // Outside a bundle (a dev build): the executable itself, its path escaped.
        let dev = launch_agent(Path::new("/tmp/a&b/cyberctf-desktop")).unwrap();
        assert!(dev.contains("<array><string>/tmp/a&amp;b/cyberctf-desktop</string></array>"));
    }

    #[test]
    fn an_autostart_entry_holds_any_path_as_one_argument() {
        let entry = autostart_entry(Path::new("/home/p/Apps/Cyber CTF.AppImage")).unwrap();
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nExec=\"/home/p/Apps/Cyber CTF.AppImage\"\n"));
        assert_eq!(exec_quoted(r#"/o"d$d`\100%"#), r#""/o\"d\$d\`\\100%%""#);
        assert!(autostart_entry(Path::new("/a\nExec=evil")).is_none(), "a line break would add a key");
    }

    #[test]
    fn a_unit_test_never_registers_a_reopen() {
        assert!(!register());
        let tools = std::sync::Arc::new(isothrum_runner::fake::FakeProcesses::model(|_| isothrum_runner::fake::Reply::ok("")));
        let _machine = crate::runtime::providers::testing::Machine::set(tools, crate::runtime::providers::testing::host(Path::new("/nonexistent")));
        assert!(!register());
        assert_eq!(NAME, "CyberCTF");
    }
}
