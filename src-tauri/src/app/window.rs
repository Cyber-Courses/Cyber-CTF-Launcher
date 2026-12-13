//! The app's secondary windows (Settings, machine setup, shells) and what they share: their
//! frame (the macOS overlaid title bar, none on Linux and Windows) and theme, attaching to the
//! main window, and fitting the screen.

use tauri::utils::config::WindowConfig;
use tauri::{Manager, Theme, WebviewUrl, WebviewWindowBuilder};

use crate::AppHandle;
use crate::error::{Error, Result};
use crate::runtime::Runtime;
use crate::terminal;

/// The main window's label.
pub const MAIN: &str = "main";

/// A window height of `wanted` logical pixels, or as much as the primary screen can show (with
/// room for the menu bar and dock) when that is less, so a tall dialog fits its content on a big
/// display and still opens fully on a small laptop screen, where its body scrolls instead.
pub fn height_fitting(app: &AppHandle, wanted: f64) -> f64 {
    let available = app.primary_monitor().ok().flatten().map(|m| f64::from(m.size().height) / m.scale_factor() - 80.0);
    fit_height(wanted, available)
}

/// `wanted`, or the screen's `available` height when that is less, never under 480.
fn fit_height(wanted: f64, available: Option<f64>) -> f64 {
    wanted.min(available.unwrap_or(wanted)).max(480.0)
}

/// Brings the window `label` to the front: shown (it may be hidden, the app finishing in the
/// background), out of the Dock or taskbar, focused. False when it isn't open.
pub fn focus_existing(app: &AppHandle, label: &str) -> bool {
    let Some(window) = app.get_webview_window(label) else { return false };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    true
}

/// The window `label` brought to the front ([`focus_existing`]) when it is open (None), else
/// built by `build` (its answer). Every window the app opens once goes through here, so each one
/// comes back the same way: shown, unminimized and focused, a window hidden by "finish in the
/// background" too.
pub fn open_or_focus<T, E>(app: &AppHandle, label: &str, build: impl FnOnce() -> std::result::Result<T, E>) -> std::result::Result<Option<T>, E> {
    if focus_existing(app, label) {
        return Ok(None);
    }
    build().map(Some)
}

/// Whether the system draws the app's windows' frame (title bar and borders): only on macOS,
/// where the page's own title bar sits under the traffic lights. On Linux the window manager drew
/// it from its own theme, whatever the window asked (xfwm4: a white frame around the dark app),
/// and Windows draws its buttons its own way: there each page draws the whole title bar
/// (`src/components/window-title-bar.tsx`). Without the frame, Tauri still resizes the window
/// from its edges, and on Windows keeps the system's shadow and thin border (`shadow`).
const SYSTEM_FRAME: bool = cfg!(target_os = "macos");

/// The windows tauri.conf.json opens at startup (the main one) get the app's frame: none on
/// Linux and Windows. Applied to the configuration before the app is built, so the window is
/// never shown with the system's frame first.
pub fn frame_configured(config: &mut tauri::Config) {
    for window in &mut config.app.windows {
        window.decorations &= SYSTEM_FRAME;
    }
}

/// The theme a new window opens with: the main window's, which its page keeps on the app's
/// appearance (Dark and Black dark, Light light: `src/lib/appearance.ts`), so the system's frame
/// matches the app from the start instead of being the system's (light on Windows) until the
/// page loads. Dark, the app's default, without a main window.
fn opening_theme(app: &AppHandle) -> Theme {
    app.get_webview_window(MAIN).and_then(|w| w.theme().ok()).unwrap_or(Theme::Dark)
}

/// The configuration of window `label` showing `url`: the app's frame (on macOS the page draws
/// its own title bar under the traffic lights, on Linux and Windows all of it) and the app's
/// theme, which the frame left (the taskbar's, the system's dialogs') still follows.
fn window_config(label: &str, url: String, theme: Theme) -> WindowConfig {
    WindowConfig {
        label: label.to_owned(),
        url: WebviewUrl::App(url.into()),
        decorations: SYSTEM_FRAME,
        // Windows: the shadow and thin border of an undecorated window (the default, said here).
        shadow: true,
        theme: Some(theme),
        // macOS: an end-to-end run's webviews keep their data apart from the user's.
        data_store_identifier: crate::platform::test_root::webview_store(),
        #[cfg(target_os = "macos")]
        title_bar_style: tauri::TitleBarStyle::Overlay,
        #[cfg(target_os = "macos")]
        hidden_title: true,
        ..WindowConfig::default()
    }
}

/// A window with the app's look (see [`window_config`]), built from a configuration as the main
/// window is.
pub fn builder<'a>(app: &'a AppHandle, label: &str, url: impl Into<String>) -> tauri::Result<WebviewWindowBuilder<'a, crate::AppRuntime, AppHandle>> {
    from_config(app, &window_config(label, url.into(), opening_theme(app)))
}

/// The app's screen sessions ([`crate::screen::Screens`]), from its state.
pub(crate) fn screens<R: tauri::Runtime>(app: &impl tauri::Manager<R>) -> crate::screen::Screens {
    app.state::<crate::screen::Screens>().inner().clone()
}

/// The window `config` describes, its page responses through [`crate::screen::Screens::page_csp`]: every
/// window's, the main one's first, since on Linux the first window's handler serves them all.
pub fn from_config<'a>(app: &'a AppHandle, config: &WindowConfig) -> tauri::Result<WebviewWindowBuilder<'a, crate::AppRuntime, AppHandle>> {
    let screens = crate::app::window::screens(app);
    Ok(WebviewWindowBuilder::from_config(app, config)?.on_web_resource_request(move |request, response| {
        let uri = request.uri();
        let csp = response.headers().get("Content-Security-Policy").and_then(|v| v.to_str().ok());
        if let Some(value) = csp.and_then(|c| screens.page_csp(uri.path(), uri.query(), c)).and_then(|c| tauri::http::HeaderValue::from_str(&c).ok()) {
            response.headers_mut().insert("Content-Security-Policy", value);
        }
    }))
}

/// Opens the main window, as `tauri.conf.json` describes it (`create: false` there, so it is
/// built here, with [`from_config`]'s handler).
pub fn open_main(app: &AppHandle) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN)
        .cloned()
        .unwrap_or_else(|| WindowConfig { label: MAIN.to_owned(), ..WindowConfig::default() });
    from_config(app, &config)?.build().map(drop)
}

/// `builder` attached to the main window when it is open (it stays above it and closes with it).
pub fn child_of_main<'a>(
    app: &'a AppHandle,
    builder: WebviewWindowBuilder<'a, crate::AppRuntime, AppHandle>,
) -> tauri::Result<WebviewWindowBuilder<'a, crate::AppRuntime, AppHandle>> {
    match app.get_webview_window(MAIN) {
        Some(main) => builder.parent(&main),
        None => Ok(builder),
    }
}

/// Opens `builder`'s window (from [`builder`]) attached to the main window (see
/// [`child_of_main`]); a failure says it couldn't open `what`.
pub fn open_over_main<'a>(app: &'a AppHandle, builder: tauri::Result<WebviewWindowBuilder<'a, crate::AppRuntime, AppHandle>>, what: &str) -> Result<()> {
    builder.and_then(|b| child_of_main(app, b)).and_then(WebviewWindowBuilder::build).map_err(|e| Error::Invalid(format!("could not open {what}: {e}")))?;
    Ok(())
}

/// Opens Settings in its own window (label `settings`), focusing it if already open. The window
/// loads the main entry with `?window=settings` so the frontend renders only the settings screen.
pub fn open_settings_window(app: &AppHandle) -> tauri::Result<()> {
    // The root page in Settings mode. Not `index.html?...`: in `tauri dev` that resolves against
    // the Next dev server, which has no `/index.html` route (a 404 page), while the root serves
    // in both dev and the static export.
    open_or_focus(app, "settings", || {
        let settings = builder(app, "settings", "?window=settings")?.title("Settings").inner_size(760.0, 640.0).min_inner_size(560.0, 480.0).resizable(true);
        child_of_main(app, settings)?.build()
    })?;
    Ok(())
}

/// Opens (or focuses) lab `id`'s attack box shell window, titled after `title`; closing it ends
/// the shell it was showing.
pub fn open_shell(app: &AppHandle, id: &str, runtime: Runtime, title: &str) -> Result<()> {
    crate::runtime::validate_id(id)?;
    let (label, page) = terminal::shell_window(id, runtime);
    let fail = |e: tauri::Error| Error::Invalid(format!("could not open the shell window: {e}"));
    let built = open_or_focus(app, &label, || {
        builder(app, &label, page)?
            .title(format!("{} · attack box", terminal::window_title(title)))
            .inner_size(900.0, 560.0)
            .min_inner_size(480.0, 280.0)
            .resizable(true)
            .build()
    });
    let Some(window) = built.map_err(fail)? else { return Ok(()) };
    let terminals = app.state::<terminal::Terminals>().inner().clone();
    window.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed) {
            terminals.close_window(&label);
        }
    });
    Ok(())
}

/// How far a new screen window opens from the last one, down and to the right (logical pixels).
const CASCADE_STEP: f64 = 28.0;

/// Where a new screen window opens when others are (`open`: their top-left corners): a step down
/// and right of the one furthest along, so no window opens exactly over another (two still
/// loading looked like one that had started over). None with no other open: the system places it.
fn cascade(open: &[(f64, f64)]) -> Option<(f64, f64)> {
    let (x, y) = open.iter().copied().max_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)))?;
    Some((x + CASCADE_STEP, y + CASCADE_STEP))
}

/// The top-left corners of the screen windows that are open, in logical pixels.
fn screen_windows(app: &AppHandle) -> Vec<(f64, f64)> {
    let corner = |w: &tauri::WebviewWindow<crate::AppRuntime>| {
        let at = w.outer_position().ok()?.to_logical::<f64>(w.scale_factor().ok()?);
        Some((at.x, at.y))
    };
    app.webview_windows().iter().filter(|(label, _)| label.starts_with("screen-")).filter_map(|(_, w)| corner(w)).collect()
}

/// Opens (or focuses) the screen window of `which`'s machine, titled after the lab's `title`: its
/// session's bridge bound first, and the window's content security policy letting it connect to
/// that bridge alone (`connect-src ws://127.0.0.1:<port>`); closing it ends the session. Beside
/// other screen windows it opens a step off the last one ([`cascade`]).
pub async fn open_screen(app: &AppHandle, which: crate::screen::Which, title: &str) -> Result<()> {
    let (label, page) = crate::screen::window(&which)?;
    if focus_existing(app, &label) {
        return Ok(());
    }
    let machine = which.machine.clone();
    let screens = crate::app::window::screens(app);
    // Asked twice at once (a double click): the first open owns the window and its session.
    if screens.start(&label, which).await?.is_none() {
        focus_existing(app, &label);
        return Ok(());
    }
    let fail = |e: tauri::Error| Error::Invalid(format!("could not open the screen window: {e}"));
    let at = cascade(&screen_windows(app));
    let built = builder(app, &label, page).map(|b| {
        let b = match at {
            Some((x, y)) => b.position(x, y),
            None => b,
        };
        // Its page's policy lets it reach its session's bridge: `builder`'s `screen::page_csp`.
        b.title(format!("{machine} · {}", terminal::window_title(title))).inner_size(1100.0, 720.0).min_inner_size(480.0, 320.0).resizable(true)
    });
    let window = match built.and_then(tauri::WebviewWindowBuilder::build) {
        Ok(w) => w,
        Err(e) => {
            screens.close(&label);
            return Err(fail(e));
        }
    };
    window.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed) {
            screens.close(&label);
        }
    });
    Ok(())
}

/// Brings the main window back (it may be hidden while the app finishes in the background, or
/// minimized). An app shown again stays open: it no longer exits once its operations end
/// (whoever asked for the window: a relaunch, a sign-in link, a launch awaiting approval).
pub fn reveal_main(app: &AppHandle) {
    if focus_existing(app, MAIN) {
        super::quit::stop_lingering(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_app::TestApp;

    #[test]
    fn a_new_screen_window_opens_a_step_off_the_one_furthest_along() {
        assert_eq!(cascade(&[]), None, "the first one is the system's to place");
        assert_eq!(cascade(&[(100.0, 80.0)]), Some((128.0, 108.0)));
        // Whatever order they are listed in: off the last of the cascade, not over a middle one.
        assert_eq!(cascade(&[(128.0, 108.0), (100.0, 80.0), (156.0, 136.0)]), Some((184.0, 164.0)));
    }

    #[test]
    fn settings_open_once_in_their_own_window() {
        // Without the main window: attaching to it needs a real one (Tauri's mock has none).
        let t = TestApp::new();
        open_settings_window(t.handle()).unwrap();
        let settings = t.handle().get_webview_window("settings").expect("the Settings window");
        assert!(settings.url().unwrap().as_str().ends_with("?window=settings"), "{}", settings.url().unwrap());
        // Asked again: the open one is focused, no second window.
        open_settings_window(t.handle()).unwrap();
        assert_eq!(t.handle().webview_windows().len(), 1);
        assert!(focus_existing(t.handle(), "settings") && !focus_existing(t.handle(), "nope"));
    }

    #[test]
    fn a_shell_window_opens_once_per_lab() {
        let t = TestApp::new();
        let open = |id: &str| open_shell(t.handle(), id, Runtime::Docker, "SQLi\n lab");
        assert_eq!(open("../x").unwrap_err().to_string(), "invalid lab id `../x`");
        assert!(t.handle().webview_windows().is_empty());
        open("sqli").unwrap();
        let w = t.handle().get_webview_window("shell-sqli").expect("the shell window");
        assert!(w.url().unwrap().as_str().ends_with("shell?id=sqli&runtime=DOCKER"), "{}", w.url().unwrap());
        open("sqli").unwrap();
        assert_eq!(t.handle().webview_windows().len(), 1);
    }

    #[tokio::test]
    async fn a_screen_window_opens_once_per_machine_with_its_session() {
        let t = TestApp::new();
        let which = |machine: &str| crate::screen::Which { id: "winlab".into(), runtime: Runtime::Vm, machine: machine.into() };
        assert!(open_screen(t.handle(), which("a b"), "GOAD").await.is_err());
        assert!(t.handle().webview_windows().is_empty());
        open_screen(t.handle(), which("dc01"), "GOAD").await.unwrap();
        let w = t.handle().get_webview_window("screen-winlab:dc01").expect("the screen window");
        assert!(w.url().unwrap().as_str().ends_with("screen?id=winlab&runtime=VM&machine=dc01"), "{}", w.url().unwrap());
        assert!(crate::app::window::screens(t.handle()).has_session("screen-winlab:dc01"), "its bridge is bound");
        open_screen(t.handle(), which("dc01"), "GOAD").await.unwrap();
        assert_eq!(t.handle().webview_windows().len(), 1);
        w.destroy().unwrap();
        crate::app::window::screens(t.handle()).close("screen-winlab:dc01");
        assert!(!crate::app::window::screens(t.handle()).has_session("screen-winlab:dc01"));
    }

    #[test]
    fn windows_have_a_system_frame_on_macos_only() {
        // Linux's window manager draws the frame from its own theme (a white frame around the
        // dark app under xfwm4): there and on Windows the page draws its title bar.
        let macos = cfg!(target_os = "macos");
        let settings = window_config("settings", "?window=settings".into(), Theme::Dark);
        assert_eq!(settings.decorations, macos);
        assert!(settings.shadow, "Windows keeps an undecorated window's shadow");
        assert_eq!(settings.url, WebviewUrl::App("?window=settings".into()));
        // macOS keeps its traffic lights over the page's own title bar.
        #[cfg(target_os = "macos")]
        assert!(settings.hidden_title && settings.title_bar_style == tauri::TitleBarStyle::Overlay);
        // The main window, from tauri.conf.json, the same.
        let mut config: tauri::Config = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        assert!(config.app.windows[0].decorations, "the configuration itself keeps the frame (macOS)");
        frame_configured(&mut config);
        assert_eq!(config.app.windows[0].decorations, macos);
        assert!(config.app.windows[0].shadow);
    }

    #[test]
    fn a_window_opens_in_the_main_windows_theme_or_dark() {
        // Regression: secondary windows set no theme, so on Windows the shell window opened with
        // the system's white title bar over the dark app.
        let t = TestApp::new();
        assert_eq!(window_config("shell-sqli", "shell".into(), opening_theme(t.handle())).theme, Some(Theme::Dark));
        // With the main window open, its theme, which its page keeps on the appearance (Tauri's
        // mock runtime answers Light).
        builder(t.handle(), MAIN, "").unwrap().build().unwrap();
        assert_eq!(opening_theme(t.handle()), Theme::Light);
        assert_eq!(window_config("settings", String::new(), Theme::Light).theme, Some(Theme::Light));
    }

    #[test]
    fn a_window_fits_the_screen_but_stays_usable() {
        crate::testing::assert_close(fit_height(920.0, None), 920.0);
        crate::testing::assert_close(fit_height(920.0, Some(1400.0)), 920.0);
        crate::testing::assert_close(fit_height(920.0, Some(700.0)), 700.0);
        crate::testing::assert_close(fit_height(920.0, Some(300.0)), 480.0);
    }
}
