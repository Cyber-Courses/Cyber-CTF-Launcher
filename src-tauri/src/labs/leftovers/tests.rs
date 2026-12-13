use std::path::{Path, PathBuf};

use super::*;
use crate::testing::test_app::TestApp;

/// [`collect`], each lab claimed on the app's run service, as the app shell's pass does.
async fn collected(dirs: &AppDirs) -> Result<usize> {
    let service = crate::run_service::LocalRunService::of_with(dirs, crate::testing::contexts)?;
    collect(dirs, |id: &str| service.claim(id)).await
}

const SPEC: &str = "version: 1\nname: invoice\n";

/// A folder `name` under the data folder's `labs`, with a file in it.
fn aside_copy(base: &Path, name: &str) -> PathBuf {
    let dir = base.join("labs").join(name);
    std::fs::create_dir_all(dir.join("web")).unwrap();
    std::fs::write(dir.join("web").join("index.html"), "x").unwrap();
    dir
}

/// A kept offline source for lab `id` under `base`.
fn offline_source(base: &Path, id: &str) -> PathBuf {
    let path = base.join("offline").join(format!("{id}.json"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{}").unwrap();
    path
}

#[tokio::test]
async fn a_pass_deletes_what_removals_updates_and_imports_left_and_nothing_of_an_installed_lab() {
    let t = TestApp::new();
    // A lab removed, its copy never deleted; an install never swapped in; a source with no lab.
    let gone = [aside_copy(t.data(), ".left-gone.removing"), aside_copy(t.data(), ".left-gone.staging"), offline_source(t.data(), "left-gone")];
    // An installed lab: its copy and its offline source stay, its update's leftovers go.
    let installed = t.lab("left-here", &[("isoloom.yml", SPEC)]);
    let kept_source = offline_source(t.data(), "left-here");
    let stale = [aside_copy(t.data(), ".left-here.old"), aside_copy(t.data(), ".left-here.staging")];
    // A swap that failed both ways: the old copy is the lab.
    let only_copy = aside_copy(t.data(), ".left-only.old");
    // Not the app's: a hidden folder that names no lab, a file beside the sources.
    let stray = aside_copy(t.data(), ".DS_Store.d");
    let note = t.data().join("offline").join("notes.txt");
    std::fs::write(&note, "mine").unwrap();

    assert_eq!(collected(&t.dirs()).await.unwrap(), 5);

    for path in gone.iter().chain(&stale) {
        assert!(!path.exists(), "{} is still there", path.display());
    }
    assert!(installed.join("isoloom.yml").is_file() && kept_source.is_file(), "the installed lab is whole");
    assert!(only_copy.join("web").join("index.html").is_file(), "a lab's only copy stays");
    assert!(stray.is_dir() && note.is_file(), "what isn't the app's stays");
    // Nothing left to collect.
    assert_eq!(collected(&t.dirs()).await.unwrap(), 0);
}

#[tokio::test]
async fn a_pass_leaves_a_lab_an_operation_acts_on() {
    let t = TestApp::new();
    let staging = aside_copy(t.data(), ".left-busy.staging");
    let held = crate::run_service::LocalRunService::of_with(&t.dirs(), crate::testing::contexts).unwrap().claim("left-busy").unwrap();
    assert_eq!(collected(&t.dirs()).await.unwrap(), 0);
    assert!(staging.is_dir(), "an install's staging copy stays while it is filled");
    drop(held);
    assert_eq!(collected(&t.dirs()).await.unwrap(), 1);
    assert!(!staging.exists());
}

#[test]
fn only_a_lab_ids_copy_set_aside_is_one() {
    assert_eq!(aside(".local-invoice.removing"), Some(("local-invoice", ".removing")));
    assert_eq!(aside(".66d71cbf-9b4e.old"), Some(("66d71cbf-9b4e", ".old")));
    for not in ["local-invoice", "local-invoice.staging", ".staging", "..staging", ".a/b.old", ".local.invoice.old", ".git"] {
        assert_eq!(aside(not), None, "{not}");
    }
}
