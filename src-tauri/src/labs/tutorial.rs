//! The first lab: the one the launcher's tutorial starts. A lab small enough to ship in the app
//! itself (one web server whose page holds a flag), written to the app's data folder and imported
//! from there like any lab imported from a folder ([`super::local_id`]), so the lab page, Pause
//! and Delete are the ordinary ones. Its flag is checked here: no account is needed for it.

use std::path::PathBuf;

use crate::error::Result;
use crate::platform::AppDirs;

/// The folder under the app's data folder the lab is written to: always the same one, since an
/// imported lab is refused from another folder than its first ([`super::imported`]).
const FOLDER: &str = "tutorial/first-lab";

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
        assert_eq!(crate::labs::local_id(&dir).unwrap(), "local-first-lab");
        let spec = crate::runtime::lab::load(&dir).unwrap();
        assert_eq!(spec.machines.keys().collect::<Vec<_>>(), ["web"], "the tour says `curl http://web`");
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
