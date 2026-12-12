//! The in-app shell's commands: one pseudo-terminal per session, owned by its window.

use std::future::Future;

use tauri::Manager;
use tauri::ipc::Channel;

use crate::app::window;
use crate::error::Result;
use crate::platform::AppDirs;
use crate::runtime::{Runtime, ShellCommand};
use crate::terminal::{self, TermEvent};
use crate::{AppHandle, WebviewWindow};

/// Starts a lab's attack box shell in a pseudo-terminal, its output sent on `events`; the session.
#[tauri::command]
#[allow(clippy::too_many_arguments, reason = "the webview sends each of the shell's fields as an argument")]
pub async fn terminal_open(window: WebviewWindow, id: String, runtime: Runtime, cols: u16, rows: u16, events: Channel<TermEvent>) -> Result<u32> {
    let shell = terminal::Shell { id, runtime, cols, rows };
    let terminals = window.state::<terminal::Terminals>().inner().clone();
    terminals.open(&Targets(window.app_handle()), window.label(), shell, move |e| events.send(e).is_ok()).await
}

/// The runtime's answer about a lab's attack box shell, for the app.
struct Targets<'a>(&'a AppHandle);

impl terminal::ShellTargets for Targets<'_> {
    fn command(&self, id: &str, runtime: Runtime) -> impl Future<Output = Result<ShellCommand>> + Send {
        let (dirs, id) = (AppDirs::from(self.0), id.to_owned());
        async move { crate::runtime::reads::box_shell_command(&dirs, &id, runtime).await }
    }
}

/// Types `data` into session `session` of this window.
#[tauri::command]
pub fn terminal_write(window: WebviewWindow, session: u32, data: &str) -> Result<()> {
    window.state::<terminal::Terminals>().write(window.label(), session, data.as_bytes())
}

/// Resizes session `session` of this window.
#[tauri::command]
pub fn terminal_resize(window: WebviewWindow, session: u32, cols: u16, rows: u16) -> Result<()> {
    window.state::<terminal::Terminals>().resize(window.label(), session, cols, rows)
}

/// Ends session `session` of this window.
#[tauri::command]
pub fn terminal_close(window: WebviewWindow, session: u32) {
    window.state::<terminal::Terminals>().close(window.label(), session);
}

/// Opens a shell window for lab `id`, titled `title`. Async: see `open_settings`.
#[tauri::command]
pub async fn terminal_window(app: AppHandle, id: String, runtime: Runtime, title: String) -> Result<()> {
    window::open_shell(&app, &id, runtime, &title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_app::{Sink, TestApp};

    #[test]
    fn a_window_reaches_no_session_it_does_not_show() {
        let t = TestApp::new();
        let window = window::builder(t.handle(), "shell-lab-unknown", "").unwrap().build().unwrap();
        assert_eq!(terminal_write(window.clone(), u32::MAX, "x").unwrap_err().to_string(), "the shell has ended");
        assert!(terminal_resize(window.clone(), u32::MAX, 80, 24).is_ok());
        terminal_close(window, u32::MAX);
    }

    #[tokio::test]
    async fn a_shell_for_a_lab_that_is_not_installed_starts_nothing() {
        let t = TestApp::new();
        let window = window::builder(t.handle(), "shell-lab-gone", "").unwrap().build().unwrap();
        let tools = crate::runtime::providers::testing::no_tools();
        let events = Sink::default();
        let err = terminal_open(window, "gone".into(), Runtime::Docker, 80, 24, events.channel()).await.unwrap_err();
        assert_eq!(err.to_string(), "lab `gone` is not installed");
        assert_eq!((events.messages(), tools.lines()), (Vec::new(), Vec::new()));
    }

    #[tokio::test]
    async fn a_lab_s_shell_window_opens_once() {
        let t = TestApp::new();
        for _ in 0..2 {
            terminal_window(t.handle().clone(), "sqli".into(), Runtime::Docker, "SQLi".into()).await.unwrap();
        }
        assert_eq!(t.handle().webview_windows().len(), 1);
    }
}
