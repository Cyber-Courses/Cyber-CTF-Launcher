//! A lab in a real cloud account, end to end, as a player's launch runs it: started through the
//! launcher's cloud start in the form asked for (its containers on one VM, a VM per machine, or
//! the cloud's container service), every machine of it running and its page answering here, then
//! stopped and nothing of it left in the account. Opt-in, and billed while it runs (minutes; a
//! Windows VM's first boot about 15):
//!
//! ```text
//! CYBERCTF_TEST_CLOUD=aws|azure|gcp CYBERCTF_TEST_CLOUD_LAB=<a lab's folder> \
//! CYBERCTF_TEST_CLOUD_FORM=cloud-docker|cloud-vm|cloud-container CYBERCTF_TEST_CLOUD_REAL_IP=1 \
//! cargo test --lib -- --ignored --nocapture --test-threads=1 a_lab_runs_in_a_cloud_account_end_to_end
//! ```
//!
//! Each cloud signs in with its own CLI: AWS's (`CYBERCTF_TEST_CLOUD_REGION`, default
//! `eu-west-3`), Azure's (`CYBERCTF_TEST_AZURE_SUBSCRIPTION`, region default `francecentral`),
//! Google Cloud's (`CYBERCTF_TEST_GCP_PROJECT`, an existing project billed to the account, and
//! `CYBERCTF_TEST_GCP_BILLING`; region default `europe-west1`).
//!
//! The lab can be changed for the run, so one small lab covers every image a cloud offers:
//! `CYBERCTF_TEST_CLOUD_OS` puts that OS (`rocky@9`) on each machine, `CYBERCTF_TEST_CLOUD_TPM=1`
//! asks a virtual TPM for each (`hardware.tpm: required`). `CYBERCTF_TEST_CLOUD_RUNTIME=vm` runs
//! a VM lab (Windows), whose form is a VM per machine whatever the form says.

use std::path::Path;

use super::support::{check, fetch, log, scenario};
use crate::runtime::lab::CloudForm;
use crate::runtime::launch::{CloudStart, start_cloud_run};
use crate::runtime::{LabRef, Runtime, lab, lifecycle, status};

/// A cloud the scenario runs in: the launcher's provider id, its host profile's fields, and the
/// region when none is given.
struct Cloud {
    id: &'static str,
    region: &'static str,
}

const CLOUDS: [Cloud; 3] =
    [Cloud { id: "aws", region: "eu-west-3" }, Cloud { id: "azure", region: "francecentral" }, Cloud { id: "gcp", region: "europe-west1" }];

/// The account's host profile, as the Accounts page saves it, for `cloud` in `region`: each
/// signed in with its own CLI. None, saying which, when a knob it needs isn't set.
fn account(cloud: &Cloud, region: &str) -> Option<serde_json::Value> {
    match cloud.id {
        "aws" => Some(serde_json::json!({ "useCliCreds": true, "host": region })),
        "azure" => {
            let subscription = super::support::knob("CYBERCTF_TEST_AZURE_SUBSCRIPTION")?;
            Some(serde_json::json!({ "host": region, "username": subscription }))
        }
        _ => {
            let project = super::support::knob("CYBERCTF_TEST_GCP_PROJECT")?;
            let billing = std::env::var("CYBERCTF_TEST_GCP_BILLING").unwrap_or_default();
            Some(serde_json::json!({ "host": region, "username": billing, "gcpProject": project }))
        }
    }
}

/// The lab's spec in `dir` with `os` on every machine and, when `tpm`, a virtual TPM asked for
/// each: its machines' `os:` lines rewritten (each machine of a lab this runs names its OS).
fn adapt(dir: &Path, os: Option<&str>, tpm: bool) {
    if os.is_none() && !tpm {
        return;
    }
    let spec = dir.join("isoloom.yml");
    let text = std::fs::read_to_string(&spec).unwrap_or_else(|e| panic!("{} reads: {e}", spec.display()));
    let mut out = Vec::new();
    for line in text.lines() {
        let indent = &line[..line.len() - line.trim_start().len()];
        match line.trim_start().strip_prefix("os:") {
            Some(was) if !indent.is_empty() => {
                out.push(format!("{indent}os: {}", os.unwrap_or_else(|| was.trim())));
                if tpm {
                    out.push(format!("{indent}hardware: {{ tpm: required }}"));
                }
            }
            _ => out.push(line.to_string()),
        }
    }
    let out = out.into_iter().map(|l| l + "\n").collect::<String>();
    std::fs::write(&spec, out).unwrap_or_else(|e| panic!("{} writes: {e}", spec.display()));
}

/// What of lab `name` the account still holds: Isoloom names every resource it makes
/// `isoloom-<lab>-…`.
async fn left_in(rt: &crate::runtime::Context, cloud: &str, region: &str, name: &str) -> String {
    let prefix = format!("isoloom-{name}-");
    let queries: Vec<(&'static str, Vec<String>)> = match cloud {
        "aws" => return super::attack_box::left_in_aws(rt, region, name).await,
        "azure" => {
            vec![("az", vec!["group".into(), "list".into(), "--query".into(), format!("[?starts_with(name, '{prefix}')].name"), "-o".into(), "tsv".into()])]
        }
        _ => {
            let project = std::env::var("CYBERCTF_TEST_GCP_PROJECT").unwrap_or_default();
            let filter = format!("--filter=name:{prefix}");
            let listed = |what: &[&str]| -> Vec<String> {
                let mut args: Vec<String> = what.iter().map(|s| (*s).to_string()).collect();
                args.extend([format!("--project={project}"), filter.clone(), "--format=value(name)".into()]);
                args
            };
            vec![
                ("gcloud", listed(&["compute", "instances", "list"])),
                ("gcloud", listed(&["compute", "networks", "list"])),
                ("gcloud", {
                    let mut args = listed(&["run", "services", "list"]);
                    args.push(format!("--region={region}"));
                    args
                }),
            ]
        }
    };
    let mut left = String::new();
    for (tool, args) in queries {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let found = crate::platform::exec::run_env_timed(&*rt.machine.runner, (tool, &args), None, &[], std::time::Duration::from_secs(90)).await;
        left.push_str(found.unwrap_or_else(|e| format!("({e})")).trim());
    }
    left
}

/// `url`'s answer, as the signed-in gcloud user when `as_me` (Cloud Run). A cloud's new front end
/// (a Container App's, a load balancer's) may take a minute to answer: tried for two, as a player
/// reloading the page would.
async fn page(rt: &crate::runtime::Context, url: &str, as_me: bool) -> Result<reqwest::StatusCode, String> {
    let wait = super::support::Wait::secs(120, std::time::Duration::from_secs(10));
    super::support::eventually(&format!("{url} to answer"), wait, async || {
        let answered = if as_me { fetch_as_me(rt, url).await } else { fetch(url).await }?;
        if answered.is_success() { Ok(answered) } else { Err(format!("{answered}")) }
    })
    .await
}

/// `url`'s answer to the signed-in gcloud user: Cloud Run answers a published port to callers
/// with the right to invoke it, an identity token in hand, not to anyone at the address.
async fn fetch_as_me(rt: &crate::runtime::Context, url: &str) -> Result<reqwest::StatusCode, String> {
    let token =
        crate::platform::exec::run_env_timed(&*rt.machine.runner, ("gcloud", &["auth", "print-identity-token"]), None, &[], std::time::Duration::from_secs(60))
            .await
            .map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    client.get(url).bearer_auth(token.trim()).send().await.map(|r| r.status()).map_err(|e| e.to_string())
}

#[tokio::test]
#[ignore = "needs a cloud account signed in with its CLI, Terraform, and a lab (CYBERCTF_TEST_CLOUD, CYBERCTF_TEST_CLOUD_LAB); billed while it runs"]
async fn a_lab_runs_in_a_cloud_account_end_to_end() {
    use crate::testing::test_app::TestApp;
    let Some(src) = super::support::knob("CYBERCTF_TEST_CLOUD_LAB") else { return };
    let Some(cloud_id) = super::support::knob("CYBERCTF_TEST_CLOUD") else { return };
    let cloud = CLOUDS.iter().find(|c| c.id == cloud_id).unwrap_or_else(|| panic!("CYBERCTF_TEST_CLOUD={cloud_id}: aws, azure or gcp"));
    let region = std::env::var("CYBERCTF_TEST_CLOUD_REGION").unwrap_or_else(|_| cloud.region.into());
    let Some(profile) = account(cloud, &region) else { return };
    let form = std::env::var("CYBERCTF_TEST_CLOUD_FORM").ok().and_then(|f| CloudForm::of_folder(&f)).unwrap_or(CloudForm::OneVm);
    let runtime = if std::env::var("CYBERCTF_TEST_CLOUD_RUNTIME").is_ok_and(|r| r == "vm") { Runtime::Vm } else { Runtime::Docker };
    let os = std::env::var("CYBERCTF_TEST_CLOUD_OS").ok().filter(|o| !o.is_empty());
    let tpm = std::env::var("CYBERCTF_TEST_CLOUD_TPM").is_ok_and(|t| t == "1");
    // The system's place, not the scenario's temp folder: past its cap the cloud lab still bills,
    // and its run's state, which destroys it, must outlive that folder.
    let t = TestApp::new();
    let dirs = t.dirs();
    let rt = crate::runtime::Context::default();
    let host = t.host(&format!("{}1", cloud.id), cloud.id, profile);
    let id = format!("cloud-{}", rand::random::<u16>());
    let dir = t.lab(&id, &[]);
    lab::copy_tree(Path::new(&src), &dir).unwrap_or_else(|e| panic!("copy {src} to {}: {e}", dir.display()));
    adapt(&dir, os.as_deref(), tpm);
    let name = lab::load(&dir).unwrap_or_else(|e| panic!("the lab at {src} reads: {e}")).name;
    let conn = crate::runtime::server::connection(&dirs, &host).unwrap_or_else(|e| panic!("the {cloud_id} account's connection reads: {e}"));
    let lab_ref = || LabRef { dir: &dir, id: &id, runtime };
    let mut f = Vec::new();
    scenario(
        &mut f,
        async |f: &mut Vec<String>| {
            let mut l = log(&id);
            // A Google Cloud lab runs in the account's labs project, as a launch makes sure.
            if cloud.id == "gcp"
                && let Err(e) = crate::runtime::server::gcp::labs_project(&rt, &dirs, &host).await
            {
                return check(false, format!("the account's labs project is there: {e}"), f);
            }
            let start = CloudStart { dir: &dir, id: &id, runtime, host: &host, conn, inputs: crate::runtime::launch::Inputs::default(), form };
            let started = start_cloud_run(&rt, &dirs, start, &mut l).await;
            check(started.is_ok(), format!("the lab starts in {cloud_id} as {} ({:?})", form.target().id(), started.as_ref().err()), f);
            if started.is_err() {
                return;
            }
            match status::status(&dirs, &dir, &id, runtime).await {
                Ok(s) => {
                    check(s.running, "it reports running".into(), f);
                    for m in s.machines.iter().filter(|m| !m.infra) {
                        check(m.state == "running", format!("machine {} is running (state {})", m.name, m.state), f);
                    }
                    if let Some(url) = &s.url {
                        let answered = page(&rt, url, form == CloudForm::Service && cloud.id == "gcp").await;
                        check(answered.as_ref().is_ok_and(reqwest::StatusCode::is_success), format!("{url} answers here ({answered:?})"), f);
                    }
                }
                Err(e) => check(false, format!("its status reads: {e}"), f),
            }
        },
        async |f: &mut Vec<String>| {
            let stopped = lifecycle::stop(&rt, &dirs, lab_ref(), log(&id)).await;
            check(stopped.is_ok(), format!("the lab stops ({:?})", stopped.err()), f);
            let left = left_in(&rt, cloud.id, &region, &name).await;
            check(left.is_empty(), format!("nothing of it is left in {cloud_id} ({left})"), f);
        },
    )
    .await;
    assert!(f.is_empty(), "{f:#?}");
}

#[cfg(test)]
mod tests {
    use super::adapt;

    #[test]
    fn adapt_puts_the_os_and_a_tpm_on_each_machine_and_leaves_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let spec = "version: 1\nname: x\nmachines:\n  web:\n    os: debian@12\n    networks: { app: 10 }\n  db:\n    os: debian@12\n";
        std::fs::write(dir.path().join("isoloom.yml"), spec).unwrap();
        adapt(dir.path(), Some("rocky@9"), true);
        let out = std::fs::read_to_string(dir.path().join("isoloom.yml")).unwrap();
        assert_eq!(
            out,
            "version: 1\nname: x\nmachines:\n  web:\n    os: rocky@9\n    hardware: { tpm: required }\n    networks: { app: 10 }\n  db:\n    os: rocky@9\n    hardware: { tpm: required }\n"
        );
        adapt(dir.path(), None, false);
        assert_eq!(std::fs::read_to_string(dir.path().join("isoloom.yml")).unwrap(), out, "nothing asked, nothing changed");
    }
}
