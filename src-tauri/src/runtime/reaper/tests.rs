use super::*;
use crate::error::{Code, Wire};
use crate::testing::test_app::TestApp;

/// The labs the store keeps a failure for.
fn failed(t: &TestApp) -> Vec<String> {
    crate::store::open(&t.dirs()).unwrap().read(crate::store::autostop::failed).unwrap()
}

/// Keeps `failures` (lab, error) as a sweep would.
fn record(t: &TestApp, failures: &[(&str, &Wire)]) {
    let rows: Vec<(String, String, Wire)> =
        failures.iter().map(|(id, w)| ((*id).to_owned(), format!("Auto-stop couldn't destroy {id}"), (*w).clone())).collect();
    crate::store::open(&t.dirs()).unwrap().write(|tx| crate::store::autostop::replace(tx, &rows, &[])).unwrap();
}

#[test]
fn a_recorded_reap_failure_is_read_back_for_the_lab_page() {
    // What a sweep couldn't destroy is kept per lab and shown on its page, so a lab billing past
    // its auto-stop never looks stopped.
    let t = TestApp::new();
    let wire = Wire { code: Code::Other, message: "the token has expired".into() };
    record(&t, &[("web", &wire)]);
    assert_eq!(last_failure(&t.dirs(), "web"), Some(wire));
    assert_eq!(last_failure(&t.dirs(), "other"), None, "a lab that never failed has nothing");
}

#[test]
fn a_sweeps_failures_replace_the_last_ones() {
    // The next sweep reads these before replacing them, so a lab that fails again isn't notified
    // twice and a lab destroyed since has its record go.
    let t = TestApp::new();
    let w = Wire { code: Code::Other, message: "x".into() };
    record(&t, &[("a", &w), ("b", &w)]);
    assert_eq!(failed(&t), ["a", "b"]);
    record(&t, &[("b", &w)]);
    assert_eq!(failed(&t), ["b"]);
}

#[test]
fn a_lab_id_must_be_a_plain_name_to_be_a_record_file() {
    let t = TestApp::new();
    assert_eq!(last_failure(&t.dirs(), "../secrets"), None, "a path is never read as a record");
}

#[tokio::test]
async fn a_sweep_of_a_fresh_app_destroys_nothing_and_records_nothing() {
    // No launcher deployment to hand over, no cloud run past its auto-stop: a clean no-op. The
    // runner-backed destroy of an expired cloud lab is covered by the fake-CLI and integration tests.
    let t = TestApp::new();
    reap_expired_labs(&t.dirs(), &|_: &str, _: &str| {}, &|_: &str| false).await;
    assert_eq!(failed(&t), [] as [String; 0]);
}

/// A cloud run the runner lists as expired, as it records one: `cyberctf-<lab>`, started on
/// account `host`, its stop time long past, its module in `module`.
fn expired_record(home: &std::path::Path, lab: &str, host: Option<&str>, module: &std::path::Path) {
    let mut record = serde_json::json!({
        "version": 0, "name": format!("cyberctf-{lab}"), "project": module,
        "format": "terraform", "cloud": "aws", "state": "ready", "expires_at": 1,
    });
    if let Some(host) = host {
        record["host_label"] = host.into();
    }
    crate::testing::runner::save_run(home, &record);
}

/// A runner home served on scripted tools: Terraform answers every call well and records the
/// destroys it is asked (with their environment), and each `(lab, host)` is an expired cloud
/// run of a module in the home's folder.
struct Expired {
    root: crate::testing::TempDir,
    home: std::path::PathBuf,
    fake: std::sync::Arc<isothrum_runner::fake::FakeProcesses>,
}

impl Expired {
    fn new(runs: &[(&str, Option<&str>)]) -> Expired {
        Expired::on(runs, crate::testing::runner::empty_terraform())
    }

    /// [`Expired::new`], with Terraform answering as `terraform` does.
    fn on(runs: &[(&str, Option<&str>)], terraform: isothrum_runner::fake::FakeProcesses) -> Expired {
        let root = crate::testing::temp_dir("reap");
        let home = root.join("isothrum");
        let fake = std::sync::Arc::new(terraform);
        let mut config = isothrum_runner::RunnerConfig::new(&home);
        config.processes = std::sync::Arc::clone(&fake) as std::sync::Arc<dyn isothrum_runner::ProcessRunner>;
        for (lab, host) in runs {
            let module = root.join(lab);
            std::fs::create_dir_all(&module).unwrap();
            std::fs::write(module.join("main.tf"), "variable \"region\" {\n  default = \"eu-west-3\"\n}\n").unwrap();
            expired_record(&home, lab, *host, &module);
        }
        crate::testing::service::serve_home(config);
        Expired { root, home, fake }
    }

    /// The Terraform destroys run, each by where it ran and its line, with its environment.
    fn destroys(&self) -> Vec<(String, Vec<(String, String)>)> {
        self.fake
            .calls()
            .into_iter()
            .filter(|c| c.program == "terraform" && c.args.iter().any(|a| a == "destroy" || a == "-destroy"))
            .map(|c| (format!("{} {}", c.cwd.as_ref().map(|d| d.display().to_string()).unwrap_or_default(), c.line()), c.env.clone()))
            .collect()
    }
}

/// Account `host`'s credentials, its access key `key`: `aws1` alone is an account; any other
/// can't be read.
fn keys(host: &str, key: &str) -> crate::error::Result<Vec<(String, String)>> {
    if host == "aws1" { Ok(vec![("AWS_ACCESS_KEY_ID".to_owned(), key.to_owned())]) } else { Err(Error::Invalid(format!("no account {host}"))) }
}

/// L-9's proof: the sweep lists the expired runs through the runner service and destroys each
/// with the account's credentials from the keychain (`account`), as secrets, never with what the
/// service could replay alone. A real expired cloud account is untested here.
#[tokio::test]
async fn an_expired_cloud_run_is_destroyed_through_the_service_with_its_accounts_credentials() {
    let x = Expired::new(&[("web", Some("aws1"))]);
    // The lab's folder, with what an added attack box leaves in it.
    let lab = x.root.join("labs").join("web");
    std::fs::create_dir_all(&lab).unwrap();
    let box_setup = lab.join(crate::runtime::attack_box::SETUP_FILE);
    std::fs::write(&box_setup, "").unwrap();
    let account = |host: &str| keys(host, "AKIA-KEYCHAIN");
    let failed = sweep(&x.home, &x.root.join("labs"), account, |_| false).await.unwrap().failed;
    assert!(failed.is_empty(), "{failed:?}");
    let destroys = x.destroys();
    assert!(!destroys.is_empty(), "terraform destroyed it: {:?}", x.fake.calls().iter().map(isothrum_runner::fake::Call::line).collect::<Vec<_>>());
    assert!(
        destroys.iter().all(|(_, env)| env.iter().any(|(k, v)| k == "AWS_ACCESS_KEY_ID" && v == "AKIA-KEYCHAIN")),
        "with the account's credentials: {destroys:?}"
    );
    let state = crate::testing::runner::run_state(&x.home, "cyberctf-web");
    assert_eq!(state, Some(isothrum_runner::RunState::Absent), "the runner records it gone");
    assert!(!box_setup.exists(), "the attack box goes with the lab, as after a Stop");
    assert!(sweep(&x.home, &x.root.join("labs"), |host: &str| keys(host, ""), |_| false).await.unwrap().failed.is_empty(), "nothing left to sweep");
    drop(x.root);
}

/// An expired run whose account can't be used (removed since, or the keychain locked) is
/// reported, not destroyed, and tried again at the next sweep (the account may come back): the
/// lab bills on, which must be said (regression: it was only logged). A busy lab is skipped,
/// its account not even looked up; a run with no account recorded is reported with its code; the
/// sweep goes on with the others.
#[tokio::test]
async fn a_sweep_reports_an_account_it_cant_use_and_a_run_with_no_account_and_skips_a_busy_lab() {
    let x = Expired::new(&[("orphan", Some("gone1")), ("busy", Some("aws1")), ("nohost", None), ("web", Some("aws1"))]);
    let asked = std::sync::Mutex::new(Vec::new());
    let account = |host: &str| {
        asked.lock().unwrap().push(host.to_owned());
        keys(host, "AKIA")
    };
    let busy = |id: &str| id == "busy";
    let Swept { failed, skipped } = sweep(&x.home, &x.root.join("labs"), account, busy).await.unwrap();
    let mut codes: Vec<(&str, Code)> = failed.iter().map(|(name, e)| (name.as_str(), e.code())).collect();
    codes.sort_by_key(|(name, _)| *name);
    assert_eq!(codes, [("cyberctf-nohost", Code::ReapNoHost), ("cyberctf-orphan", Code::Other)]);
    let orphan = failed.iter().find(|(name, _)| name == "cyberctf-orphan").map(|(_, e)| e.to_string()).unwrap_or_default();
    assert!(orphan.starts_with("its account gone1 can't be used now"), "{orphan}");
    assert_eq!(skipped, ["busy"], "left for a later sweep");
    assert_eq!(asked.into_inner().unwrap(), ["gone1", "aws1"], "every free run's account, never the busy one's");
    let destroyed: Vec<String> = x.destroys().into_iter().map(|(at, _)| at).collect();
    assert!(!destroyed.is_empty() && destroyed.iter().all(|d| d.contains("web") && !d.contains("orphan") && !d.contains("busy")), "{destroyed:?}");
    for kept in ["cyberctf-orphan", "cyberctf-busy", "cyberctf-nohost"] {
        assert!(crate::testing::runner::is_recorded(&x.home, kept), "{kept} keeps its record");
    }
    drop(x.root);
}

/// A sweep's failures are kept per lab for its page (a run that isn't a lab's is only said), and
/// only a lab that newly failed is notified: one that failed last time too isn't told twice.
#[test]
fn a_sweeps_failures_are_kept_per_lab_and_only_a_new_one_is_notified() {
    let t = TestApp::new();
    record(&t, &[("web", &Wire { code: Code::Other, message: "x".into() })]);
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let said = std::sync::Arc::clone(&told);
    let report = move |title: &str, message: &str| said.lock().unwrap().push(format!("{title}: {message}"));
    let failures = vec![
        ("cyberctf-web".to_owned(), Error::Invalid("the token has expired".into())),
        ("cyberctf-db".to_owned(), Error::Invalid("the quota is reached".into())),
        ("../x".to_owned(), Error::Invalid("odd".into())),
    ];
    keep_failures(&t.dirs(), Swept { failed: failures, skipped: Vec::new() }, &report);
    assert_eq!(
        *told.lock().unwrap(),
        ["Auto-stop failed: Auto-stop couldn't destroy db: the quota is reached", "Auto-stop failed: Auto-stop couldn't destroy ../x: odd"]
    );
    assert_eq!(failed(&t), ["db", "web"]);
    assert_eq!(last_failure(&t.dirs(), "web").map(|w| w.message), Some("the token has expired".to_owned()));
}

/// A destroy Terraform fails is the sweep's failure for that run, with Terraform's error; the
/// run stays recorded for the next sweep.
#[tokio::test]
async fn a_destroy_terraform_fails_is_the_runs_failure_and_the_run_stays() {
    let terraform = crate::testing::runner::terraform_failing("destroy", "Error: the security token included in the request is expired");
    let x = Expired::on(&[("web", Some("aws1"))], terraform);
    let account = |host: &str| keys(host, "AKIA");
    let failed = sweep(&x.home, &x.root.join("labs"), account, |_| false).await.unwrap().failed;
    let names: Vec<&str> = failed.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["cyberctf-web"], "{failed:?}");
    assert!(failed[0].1.to_string().contains("security token included in the request is expired"), "{:?}", failed[0].1);
    assert!(crate::testing::runner::is_recorded(&x.home, "cyberctf-web"), "kept for the next sweep");
    drop(x.root);
}

/// Regression: a sweep that skipped a lab (busy, or held by another operation) replaced the stored
/// failures with its own, wiping that lab's: its page no longer said it was billing past its
/// auto-stop, and it was notified again when it next failed. A skipped lab keeps its record.
#[test]
fn a_lab_a_sweep_skips_keeps_its_last_failure_and_isnt_notified_again() {
    let t = TestApp::new();
    let w = Wire { code: Code::Other, message: "the token has expired".into() };
    record(&t, &[("web", &w), ("db", &w)]);
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let said = std::sync::Arc::clone(&told);
    let report = move |_: &str, message: &str| said.lock().unwrap().push(message.to_owned());
    // web is busy this time; db was destroyed (no failure).
    keep_failures(&t.dirs(), Swept { failed: Vec::new(), skipped: vec!["web".into()] }, &report);
    assert_eq!(failed(&t), ["web"], "web's kept, db's gone");
    assert_eq!(last_failure(&t.dirs(), "web").map(|w| w.message), Some("the token has expired".to_owned()));
    keep_failures(&t.dirs(), Swept { failed: vec![("cyberctf-web".to_owned(), Error::Invalid("the token has expired".into()))], skipped: Vec::new() }, &report);
    assert!(told.lock().unwrap().is_empty(), "failing again isn't news: {:?}", told.lock().unwrap());
    assert_eq!(failed(&t), ["web"]);
}
