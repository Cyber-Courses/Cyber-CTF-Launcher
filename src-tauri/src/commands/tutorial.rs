//! The tutorial's commands: listing and starting the first lab, the one shipped in the app
//! ([`crate::labs::tutorial`]), and checking the flag a player read in it.

use crate::AppHandle;
use crate::error::Result;
use crate::labs::tutorial;
use crate::platform::AppDirs;
use crate::run_service::OperationId;

/// Writes the first lab to the app's data folder and starts it from there, as a lab imported
/// from a folder is ([`super::labs::lab_launch_local`]): the operation's id.
#[tauri::command]
pub async fn tutorial_start(app: AppHandle) -> Result<OperationId> {
    let (rt, dirs) = (super::runtime_of(&app), AppDirs::from(&app));
    let request = crate::run_service::checked::local_request((&rt, &dirs), tutorial::place(&dirs)?, &tutorial::HERE).await?;
    crate::app::runs::of(&app).start(request)
}

/// Installs the first lab without starting it: the Labs list then has it, for the tutorial to
/// point at and the player to open.
#[tauri::command]
pub async fn tutorial_prepare(app: AppHandle) -> Result<()> {
    let rt = super::runtime_of(&app);
    tutorial::install(&rt, &AppDirs::from(&app)).await
}

/// Whether `answer` is the first lab's flag.
#[tauri::command]
pub fn tutorial_check(answer: &str) -> bool {
    tutorial::solves(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_app::TestApp;

    #[tokio::test]
    async fn tutorial_start_places_the_first_lab_and_starts_it() {
        let t = TestApp::new();
        let started = tutorial_start(t.handle().clone()).await;
        assert!(started.is_ok(), "{started:?}");
        let dir = AppDirs::from(t.handle()).data().unwrap().join("tutorial/first-lab");
        assert_eq!(crate::labs::local_id(&dir).unwrap(), "local-first-lab");
    }

    #[tokio::test]
    async fn tutorial_prepare_lists_the_first_lab_without_starting_it() {
        let (t, _tools) = TestApp::running_nothing();
        crate::testing::service::serve_silent(&crate::runtime::paths::runner_home(&AppDirs::from(t.handle())).unwrap());
        tutorial_prepare(t.handle().clone()).await.unwrap();
        let listed = crate::labs::imported::list(&AppDirs::from(t.handle())).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, tutorial::LAB_ID);
    }

    #[test]
    fn tutorial_check_accepts_the_first_labs_flag_alone() {
        assert!(tutorial_check("CTF{my-first-lab}"));
        assert!(!tutorial_check("CTF{guess}"));
    }
}
