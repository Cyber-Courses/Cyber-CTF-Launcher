//! The first lab: the one the launcher's tutorial starts. A lab small enough to ship in the app
//! itself (one web server whose page holds a flag), written to the app's data folder and imported
//! from there like any lab imported from a folder ([`super::local_id`]), so the lab page, Pause
//! and Delete are the ordinary ones. Its flag is checked here: no account is needed for it.

use std::path::PathBuf;

use crate::error::Result;
use crate::platform::AppDirs;
use crate::run_service::AttachPick;
use crate::runtime::placement::Choice;

/// The folder under the app's data folder the lab is written to: always the same one, since an
/// imported lab is refused from another folder than its first ([`super::imported`]).
const FOLDER: &str = "tutorial/first-lab";

/// The lab's id: its spec's name, as an imported lab's id is made ([`super::local_id`]).
pub(crate) const LAB_ID: &str = "local-first-lab";

/// Where it runs: as containers on this machine, on free ports, whatever the settings say.
pub(crate) const HERE: Choice =
    Choice { here: true, host: None, provider: None, per_machine_vm: false, container_service: false, engine: None, default_ports: Some(false) };

/// The flag on the web server's page.
const FLAG: &str = "CTF{my-first-lab}";

/// The lab's files, each by its path in the lab's folder.
const FILES: [(&str, &str); 3] = [
    ("isoloom.yml", include_str!("tutorial/first-lab/isoloom.yml")),
    (".ctf/metadata.json", include_str!("tutorial/first-lab/.ctf/metadata.json")),
    (".ctf/objectives.json", include_str!("tutorial/first-lab/.ctf/objectives.json")),
];

/// Writes the lab to its folder (over an older launcher's copy of it): the folder to import.
///
/// # Errors
///
/// The data folder is unknown, or the files can't be written.
pub(crate) fn place(dirs: &AppDirs) -> Result<PathBuf> {
    let dir = dirs.data()?.join(FOLDER);
    for (path, text) in FILES {
        let file = dir.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, text)?;
    }
    Ok(dir)
}

/// Installs the lab without starting it, so the Labs list has it for the tutorial to point at.
/// A copy already installed is left as it is (it may be running): the start replaces it.
///
/// # Errors
///
/// The data folder is unknown, or the files can't be written or copied.
pub(crate) async fn install(rt: &crate::runtime::Context, dirs: &AppDirs) -> Result<()> {
    if crate::runtime::paths::labs_root(dirs)?.join(LAB_ID).is_dir() {
        return Ok(());
    }
    super::install_local(rt, dirs, LAB_ID, &place(dirs)?, &|_| {}).await.map(drop)
}

/// The attack box lab `id` gets for `pick`: the pick itself, but for this lab, whose box is always
/// the launcher's own image without a desktop, whatever the settings say. The tour's command
/// needs that image's tools, and the lab's network has no internet to install them from.
pub(crate) fn box_pick(id: &str, pick: AttachPick) -> AttachPick {
    if id == LAB_ID { AttachPick { network: pick.network, image: None, desktop: false } } else { pick }
}

/// Whether `answer` is the lab's flag, as a player pastes it (spaces around it ignored).
pub(crate) fn solves(answer: &str) -> bool {
    answer.trim() == FLAG
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed() -> (tempfile::TempDir, PathBuf) {
        let data = tempfile::tempdir().unwrap();
        let dir = place(&AppDirs::new(Some(data.path().to_owned()), None)).unwrap();
        (data, dir)
    }

    #[test]
    fn the_lab_is_a_lab_folder_whose_id_the_tutorial_knows() {
        let (_data, dir) = placed();
        assert_eq!(crate::labs::local_id(&dir).unwrap(), LAB_ID);
        let spec = crate::runtime::lab::load(&dir).unwrap();
        assert_eq!(spec.machines.keys().collect::<Vec<_>>(), ["web"], "the tour says `curl http://web`");
    }

    #[tokio::test]
    async fn installed_it_is_listed_with_the_imported_labs_before_it_ever_started() {
        let (t, tools) = crate::testing::test_app::TestApp::running_nothing();
        let dirs = t.dirs();
        // Off the real machine: its tools and networks aren't this test's (a runner's own
        // networks took every room the lab could have).
        crate::testing::service::serve_silent(&crate::runtime::paths::runner_home(&dirs).unwrap());
        install(tools.context(), &dirs).await.unwrap();
        let listed = crate::labs::imported::list(&dirs).unwrap();
        assert_eq!(listed.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), [LAB_ID]);
        // A copy already there (it may be running) is left alone.
        let marker = crate::runtime::paths::labs_root(&dirs).unwrap().join(LAB_ID).join("kept");
        std::fs::write(&marker, "").unwrap();
        install(tools.context(), &dirs).await.unwrap();
        assert!(marker.exists());
    }

    #[test]
    fn it_gets_the_launchers_own_box_whatever_was_picked() {
        let picked = || AttachPick { network: Some("lab".into()), image: Some("kalilinux/kali-rolling".into()), desktop: true };
        let own = box_pick(LAB_ID, picked());
        assert_eq!((own.network.as_deref(), own.image, own.desktop), (Some("lab"), None, false));
        let other = box_pick("local-another", picked());
        assert_eq!((other.image.as_deref(), other.desktop), (Some("kalilinux/kali-rolling"), true));
    }

    #[test]
    fn its_page_holds_the_flag_the_check_accepts() {
        let (_data, dir) = placed();
        assert!(std::fs::read_to_string(dir.join("isoloom.yml")).unwrap().contains(FLAG));
        assert!(solves(" CTF{my-first-lab}\n"));
        assert!(!solves("CTF{another}"));
        assert!(!solves(""));
    }

    #[test]
    fn its_page_describes_it_to_the_lab_page() {
        let (_data, dir) = placed();
        let ctf = crate::labs::ctf::read(&dir);
        assert_eq!(ctf.problems, []);
        assert_eq!(ctf.metadata.unwrap().title, "Your first lab");
        assert_eq!(ctf.objectives.unwrap().len(), 1);
    }

    #[test]
    fn placing_it_again_replaces_an_older_copy() {
        let (_data, dir) = placed();
        std::fs::write(dir.join("isoloom.yml"), "old").unwrap();
        let again = place(&AppDirs::new(dir.parent().and_then(|p| p.parent()).map(ToOwned::to_owned), None)).unwrap();
        assert_eq!(again, dir);
        assert!(std::fs::read_to_string(dir.join("isoloom.yml")).unwrap().starts_with("# yaml"));
    }
}
