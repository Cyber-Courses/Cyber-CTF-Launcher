//! The labs imported from a folder ([`super::local_id`]) installed here: what their lab page shows
//! of them, read from the installed copy (the one their run uses), since no catalogue lists them.

use std::path::Path;

use super::ctf::{self, Challenge, Metadata, Problem};
use crate::platform::AppDirs;
use crate::runtime::{self, is_lab_id};

/// How an imported lab's id starts ([`super::local_id`]); a catalogue lab's is a UUID.
pub(crate) const PREFIX: &str = "local-";

/// The marker in an imported lab's copy naming the folder it was imported from ([`source`]).
pub(crate) const SOURCE_MARKER: &str = ".cyberctf-source";

/// Folder `src` as an imported lab's copy records it: its full path, links resolved, so two
/// spellings of one folder are the same source (on Windows without its `\\?\` prefix).
///
/// # Errors
///
/// The folder can't be resolved (it is gone).
pub(crate) fn source(src: &Path) -> crate::error::Result<String> {
    let full = src.canonicalize().map_err(|e| crate::error::Error::Invalid(format!("not a lab folder ({}): {e}", src.display())))?;
    let full = full.to_string_lossy();
    Ok(full.strip_prefix(r"\\?\").filter(|rest| !rest.starts_with(r"UNC\")).unwrap_or(&full).to_owned())
}

/// Refuses to import lab `id` from folder `source` ([`source`]) over its copy in `dir` when that
/// copy came from another folder: two folders whose labs have the same name get the same id
/// ([`super::local_id`]), and the second import replaced the first, its records with it. A copy
/// with no marker (imported before the launcher kept one, or none installed) is no reason.
///
/// # Errors
///
/// [`Code::LabImportedFromAnotherFolder`](crate::error::Code::LabImportedFromAnotherFolder).
pub(crate) fn refuse_another_folder(dir: &Path, id: &str, source: &str) -> crate::error::Result<()> {
    match std::fs::read_to_string(dir.join(SOURCE_MARKER)) {
        Ok(recorded) if recorded != source => {
            Err(crate::error::Error::coded(crate::error::Code::LabImportedFromAnotherFolder { lab: id.to_owned(), folder: recorded }))
        }
        _ => Ok(()),
    }
}

/// An imported lab as its page shows it.
#[derive(Debug, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ImportedLab")]
pub struct Imported {
    /// Its id (`local-<name>`).
    pub id: String,
    /// The name its `isoloom.yml` gives (its id when it gives none, or can't be read): its title
    /// when `.ctf/metadata.json` gives none.
    pub name: String,
    /// How it runs, by its spec.
    pub runtime: runtime::Runtime,
    /// Its `.ctf/metadata.json`, when there and readable.
    pub metadata: Option<Metadata>,
    /// Its `.ctf/objectives.json`'s challenges, when there and readable.
    pub objectives: Option<Vec<Challenge>>,
    /// The files of its `.ctf/` that are there but can't be read, and why.
    pub problems: Vec<Problem>,
}

/// Every imported lab installed here, by id.
///
/// # Errors
///
/// No data folder.
pub(crate) fn list(dirs: &AppDirs) -> crate::error::Result<Vec<Imported>> {
    let labs = crate::runtime::paths::labs_root(dirs)?;
    // No labs folder yet: nothing installed.
    let Ok(entries) = std::fs::read_dir(&labs) else { return Ok(Vec::new()) };
    let mut found: Vec<Imported> = entries
        .filter_map(|e| {
            let e = e.ok()?;
            let id = e.file_name().into_string().ok()?;
            // A staging copy (`.local-….staging`) or a stray file isn't an installed lab.
            (id.starts_with(PREFIX) && is_lab_id(&id) && e.path().is_dir()).then(|| read(&e.path(), id))
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(found)
}

/// The imported lab `id` installed in `dir`.
fn read(dir: &Path, id: String) -> Imported {
    let name = runtime::lab::load(dir).ok().map(|spec| spec.name).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| id.clone());
    let ctf::Ctf { metadata, objectives, problems } = ctf::read(dir);
    Imported { id, name, runtime: runtime::lab::declared_runtime(dir), metadata, objectives, problems }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_app::TestApp;

    const SPEC: &str = "version: 1\nname: invoice-portal\nnetworks:\n  lab: { cidr: 10.30.0.0/24 }\nmachines:\n  web:\n    networks: { lab: 10 }\n    app: { image: nginx:1.27 }\n";

    #[test]
    fn only_imported_labs_are_listed_each_with_its_own_ctf_folder() {
        let t = TestApp::new();
        assert_eq!(list(&t.dirs()).unwrap(), [], "no labs folder yet");
        t.lab("66d71cbf-9b4e-4a78-b3cf-8208227a96b2", &[("isoloom.yml", SPEC), (".ctf/metadata.json", r#"{ "title": "Catalogue" }"#)]);
        t.lab("local-invoice", &[("isoloom.yml", SPEC), (".ctf/metadata.json", r#"{ "title": "Supplier portal API", "category": "web" }"#)]);
        t.lab("local-bare", &[("isoloom.yml", SPEC)]);
        t.lab("local-broken", &[(".ctf/metadata.json", "{")]);
        t.lab(".local-invoice.staging", &[("isoloom.yml", SPEC)]);
        std::fs::write(t.data().join("labs").join("local-file"), "").unwrap();

        let labs = list(&t.dirs()).unwrap();
        let ids: Vec<_> = labs.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["local-bare", "local-broken", "local-invoice"]);
        // No .ctf: the spec's name, nothing else.
        assert_eq!(
            labs[0],
            Imported {
                id: "local-bare".into(),
                name: "invoice-portal".into(),
                runtime: runtime::Runtime::Docker,
                metadata: None,
                objectives: None,
                problems: vec![]
            }
        );
        // No spec it can read: named by its id, and the unreadable file said.
        assert_eq!(labs[1].name, "local-broken");
        assert_eq!(labs[1].problems.iter().map(|p| p.file.as_str()).collect::<Vec<_>>(), ["metadata.json"]);
        let invoice = labs[2].metadata.as_ref().unwrap();
        assert_eq!((invoice.title.as_str(), invoice.category.as_deref()), ("Supplier portal API", Some("web")));
    }
}
