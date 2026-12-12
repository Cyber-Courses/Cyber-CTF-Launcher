//! The app's run service ([`crate::run_service`]) inside the Tauri app: kept in the app's state,
//! its events sent to every window, the runner service followed and the watched labs reconciled
//! for as long as the app runs.

use std::sync::Arc;

use tauri::Manager;

use crate::AppHandle;
use crate::error::{Error, Result};
use crate::platform::sync::every_pass;
use crate::run_service::{LocalRunService, RECONCILE_EVERY, RUN_EVENT, Request, RunService};

/// How long the app waits before following the runner service again once its stream ended.
const FOLLOW_AGAIN: std::time::Duration = std::time::Duration::from_secs(5);

/// The app's run service: made on first use, the same for the rest of the app's life. A program
/// without the app (the command line) makes its own with [`LocalRunService::new`] over the same
/// folders: the same store and the same runner service, which refuses a second operation on a
/// lab's run, so it is safe beside the open app.
pub(crate) fn of(app: &AppHandle) -> Arc<dyn RunService> {
    if let Some(service) = app.try_state::<Arc<dyn RunService>>() {
        return Arc::clone(&service);
    }
    let contexts = || (app.state::<crate::runtime::Context>().inner().clone(), app.state::<crate::account::Context>().inner().clone());
    let made: Arc<dyn RunService> = match LocalRunService::of_with(&crate::platform::AppDirs::from(app), contexts) {
        Ok(service) => service,
        // No data folder: a service of its own, whose operations fail on the folder they need.
        Err(_) => Arc::new(LocalRunService::new(crate::platform::AppDirs::from(app), contexts())),
    };
    app.manage(made);
    Arc::clone(&app.state::<Arc<dyn RunService>>())
}

/// Runs `request` on the app's run service to its end: for what waits for an operation (the
/// Machine page's stop), not for the webview, which follows the events.
///
/// # Errors
///
/// The refusal, or the operation's failure.
pub(crate) async fn run(app: &AppHandle, request: Request) -> Result<()> {
    let service = of(app);
    let id = service.start(request)?;
    service.events().ended(&id).await.map_err(Error::from)
}

/// Connects the app's run service to the webview (every event, as [`RUN_EVENT`]) and to the
/// screens ([`crate::screen::Screens::on_run_event`]), and picks up the operations an earlier run of the
/// app left running.
pub(crate) fn start(app: &AppHandle) {
    let service = of(app);
    let to = app.clone();
    service.events().listen(Box::new(move |e| crate::app::events::emit(&to, RUN_EVENT, e.clone())));
    let screens = crate::app::window::screens(app);
    service.events().listen(Box::new(move |e| screens.on_run_event(e)));
    // What another process asks of the runner service (an earlier run of the app, the command
    // line), told as it happens; followed again whenever the service's stream ends.
    let following = Arc::clone(&service);
    tauri::async_runtime::spawn(every_pass(FOLLOW_AGAIN, move || following.follow_runner()));
    // The watched labs' statuses, reconciled with what runs.
    tauri::async_runtime::spawn(every_pass(RECONCILE_EVERY, move || {
        let service = Arc::clone(&service);
        async move { service.reconcile_once().await }
    }));
}

/// The runtime's labs, for the Machine page.
impl crate::machine::workloads::LabRuntime for AppHandle {
    fn runtime_here(&self, id: &str, in_vm: bool) -> impl Future<Output = Option<crate::runtime::Runtime>> + Send {
        let dirs = crate::platform::AppDirs::from(self);
        let id = id.to_owned();
        async move { crate::runtime::runtime_here(&dirs, &id, in_vm).await }
    }

    fn stop_lab(&self, id: &str, runtime: crate::runtime::Runtime) -> impl Future<Output = Result<()>> + Send {
        let app = self.clone();
        let request = crate::run_service::Request::Stop { lab_id: id.to_owned(), runtime };
        async move { run(&app, request).await }
    }
}
