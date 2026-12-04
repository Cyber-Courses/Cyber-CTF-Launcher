//! The tutorial's commands: starting the first lab, the one shipped in the app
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
    let request = super::labs::local_request(tutorial::place(&AppDirs::from(&app))?)?;
    crate::app::runs::of(&app).start(request)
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

    #[test]
    fn tutorial_check_accepts_the_first_labs_flag_alone() {
        assert!(tutorial_check("CTF{my-first-lab}"));
        assert!(!tutorial_check("CTF{guess}"));
    }
}
