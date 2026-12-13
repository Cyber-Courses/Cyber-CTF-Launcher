//! The guided "set up this machine" flow, in its own window.

use crate::AppHandle;
use tauri::Manager;

use crate::app::window;
use crate::error::Result;
use crate::runtime::providers::Provider;

const LABEL: &str = "machine-setup";

/// The setup steps the window can open at, and "add", the provider picker (the Machine page's
/// "Add a provider"). Only these reach its URL.
const STEPS: [&str; 9] = ["pkgmgr", "virtualization", "docker", "docker-test", "attack", "vm", "vagrant", "vm-test", "add"];

/// Where the window is asked to go: a step, and the hypervisor it is for (a Machine page row's
/// Fix sets up that hypervisor, not whichever the steps would pick).
#[derive(Debug, Clone, serde::Serialize)]
struct SetupAt<'a> {
    step: &'a str,
    provider: Option<Provider>,
}

/// The window's page, opened at `step` when given, for `provider` when given with it.
fn page(step: Option<&str>, provider: Option<Provider>) -> String {
    match (step, provider) {
        (Some(s), Some(p)) => format!("{LABEL}?step={s}&provider={}", p.id()),
        (Some(s), None) => format!("{LABEL}?step={s}"),
        (None, _) => LABEL.to_string(),
    }
}

/// Opens the guided "set up this machine" flow in its own window (label `machine-setup`),
/// mirroring the server setup window. Focuses it if already open, moved to `step` (for
/// `provider`, when given).
pub fn open(app: &AppHandle, step: Option<&str>, provider: Option<Provider>) -> Result<()> {
    let step = step.filter(|s| STEPS.contains(s));
    if let Some(existing) = app.get_webview_window(LABEL) {
        if let Some(step) = step {
            crate::app::events::emit(&existing, crate::app::events::MACHINE_SETUP_STEP, SetupAt { step, provider });
        }
        // Shown and unminimized too: a window hidden by "finish in the background" comes back.
        window::focus_existing(app, LABEL);
        return Ok(());
    }
    let (height, min_height) = heights(step);
    let builder = window::builder(app, LABEL, page(step, provider)).map(|b| {
        b.title("Set up this machine")
            .inner_size(760.0, window::height_fitting(app, height))
            .min_inner_size(640.0, window::height_fitting(app, min_height))
            .resizable(true)
    });
    window::open_over_main(app, builder, "the setup window")
}

/// The window's height and its minimum, opened at `step`. The guided steps: tall enough for the
/// longest one (the attack-machine toolset choice pushed its buttons below the fold at 760),
/// clamped to the screen so it never opens off-screen; the body scrolls if a step is still
/// taller. "Add a provider": a short list of providers to pick from, so a window that fits it,
/// with no empty half below.
fn heights(step: Option<&str>) -> (f64, f64) {
    if step == Some("add") { (620.0, 480.0) } else { (920.0, 760.0) }
}

#[cfg(test)]
mod tests {
    use tauri::{Listener, Manager};

    /// Opening a new window sizes it to the screen, which Tauri's mock runtime can't tell: only
    /// the open window is driven here.
    #[tokio::test]
    async fn an_open_setup_window_is_focused_and_moved_to_a_known_step_only() {
        let t = crate::testing::test_app::TestApp::new();
        crate::app::window::builder(t.handle(), super::LABEL, super::page(None, None)).unwrap().build().unwrap();
        let steps = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = steps.clone();
        t.handle().listen_any(crate::app::events::MACHINE_SETUP_STEP, move |e| seen.lock().unwrap().push(e.payload().to_string()));
        super::open(t.handle(), Some("docker-test"), None).unwrap();
        super::open(t.handle(), Some("../../settings"), None).unwrap();
        super::open(t.handle(), Some("add"), None).unwrap();
        super::open(t.handle(), None, None).unwrap();
        super::open(t.handle(), Some("vagrant"), Some(super::Provider::VmwareDesktop)).unwrap();
        assert_eq!(
            *steps.lock().unwrap(),
            [r#"{"step":"docker-test","provider":null}"#, r#"{"step":"add","provider":null}"#, r#"{"step":"vagrant","provider":"vmware_desktop"}"#]
        );
        assert_eq!(t.handle().webview_windows().len(), 1);
    }

    #[test]
    fn add_a_provider_opens_shorter_than_the_guided_steps() {
        assert!(super::heights(Some("add")).0 < super::heights(None).0);
        assert_eq!(super::heights(Some("docker")), super::heights(None));
        let (h, min) = super::heights(Some("add"));
        assert!(min <= h);
    }

    #[test]
    fn opens_at_a_step_only_when_given_one() {
        assert_eq!(super::page(None, None), "machine-setup");
        assert_eq!(super::page(Some("docker-test"), None), "machine-setup?step=docker-test");
        assert_eq!(super::page(Some("add"), None), "machine-setup?step=add");
        assert_eq!(super::page(Some("vagrant"), Some(super::Provider::VmwareDesktop)), "machine-setup?step=vagrant&provider=vmware_desktop");
        assert_eq!(super::page(None, Some(super::Provider::VmwareDesktop)), "machine-setup", "a provider goes with a step only");
    }
}
