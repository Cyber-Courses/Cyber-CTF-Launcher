use super::*;

fn place() -> CloudPlace {
    CloudPlace {
        label: "aws1".into(),
        name: "AWS labs".into(),
        region: Some("us-east-1".into()),
        allowed_cidr: Some("203.0.113.7/32".into()),
        tf_env: [("AWS_ACCESS_KEY_ID", "AKIA"), ("AWS_SECRET_ACCESS_KEY", "sk"), ("AWS_PROFILE", "labs"), ("AWS_REGION", "us-east-1")]
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        lifetime: Some(Duration::from_secs(4 * 3600)),
        project: None,
    }
}

#[test]
fn a_module_of_the_labs_own_gets_where_the_account_works() {
    // Regression: the cloud-services target's AWS_REGION (and Azure's subscription, Google's
    // project and region) was never given, so a module whose provider names no region had none.
    let aws = place().options(super::super::Inputs::default());
    assert_eq!(aws.env.get("AWS_REGION").map(String::as_str), Some("us-east-1"));
    let azure = CloudPlace { tf_env: vec![("ARM_SUBSCRIPTION_ID".into(), "sub-1".into())], ..CloudPlace::default() };
    assert_eq!(azure.options(super::super::Inputs::default()).env.get("ARM_SUBSCRIPTION_ID").map(String::as_str), Some("sub-1"));
    let gcp = CloudPlace { region: Some("europe-west1".into()), project: Some("cyberctf-labs-1".into()), ..CloudPlace::default() };
    let gcp = gcp.options(super::super::Inputs::default());
    assert_eq!(gcp.env.get("GOOGLE_PROJECT").map(String::as_str), Some("cyberctf-labs-1"));
    assert_eq!(gcp.env.get("GOOGLE_REGION").map(String::as_str), Some("europe-west1"));
}

#[test]
fn an_isoloom_module_on_google_cloud_runs_in_the_accounts_labs_project() {
    // Regression (live GCP tier, 2026-12-07): the project reached a lab's own module only, as
    // GOOGLE_PROJECT; Isoloom's module, given no `project`, made a project of its own from an
    // empty billing account and every launch failed.
    let gcp = CloudPlace { region: Some("europe-west1".into()), project: Some("cyberctf-labs-1".into()), ..CloudPlace::default() };
    let opts = gcp.options(super::super::Inputs::default());
    assert_eq!(opts.env.get("project").map(String::as_str), Some("cyberctf-labs-1"));
    assert!(!place().options(super::super::Inputs::default()).env.contains_key("project"), "an AWS account has none");
}

#[test]
fn credentials_are_connection_secrets_while_region_and_profile_are_parameters() {
    let opts = place().options(super::super::Inputs::values(&[("FLAG".to_owned(), "flag{x}".to_owned())]));
    // The account's credentials and the launch's input slots travel as secrets…
    assert_eq!(opts.secrets.get("AWS_ACCESS_KEY_ID").map(SecretValue::expose), Some("AKIA"));
    assert_eq!(opts.secrets.get("AWS_SECRET_ACCESS_KEY").map(SecretValue::expose), Some("sk"));
    assert_eq!(opts.secrets.get("FLAG").map(SecretValue::expose), Some("flag{x}"));
    // …the region and profile do not (they are plain values).
    assert!(opts.secrets.get("AWS_PROFILE").is_none() && opts.secrets.get("AWS_REGION").is_none());
    assert_eq!(opts.env.get("region").map(String::as_str), Some("us-east-1"));
    assert_eq!(opts.env.get("allowed_cidr").map(String::as_str), Some("203.0.113.7/32"));
    assert_eq!(opts.env.get("AWS_PROFILE").map(String::as_str), Some("labs"));
    assert_eq!(opts.host_label.as_deref(), Some("aws1"));
    assert!(opts.lifetime.is_some(), "the account's auto-stop is the run's expiry");
}

#[test]
fn a_destroy_takes_the_credentials_as_secrets_only() {
    let tf_env: Vec<(String, String)> = [
        ("AWS_ACCESS_KEY_ID", "AKIA"),
        ("AWS_SECRET_ACCESS_KEY", "sk"),
        ("AWS_PROFILE", "labs"),
        ("AWS_REGION", "us-east-1"),
        ("AWS_DEFAULT_REGION", "us-east-1"),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
    .collect();
    let opts = destroy_options(&tf_env);
    assert_eq!(opts.secrets.get("AWS_ACCESS_KEY_ID").map(SecretValue::expose), Some("AKIA"));
    assert_eq!(opts.secrets.get("AWS_SECRET_ACCESS_KEY").map(SecretValue::expose), Some("sk"));
    assert!(opts.secrets.get("AWS_PROFILE").is_none(), "the profile is a value, not a credential");
    assert!(opts.secrets.get("AWS_REGION").is_none() && opts.secrets.get("AWS_DEFAULT_REGION").is_none(), "the region is a value");
    assert!(opts.env.is_empty(), "the runner replays the start's values");
}

#[test]
fn a_later_operation_gives_the_credentials_and_leaves_the_values_to_the_runners_replay() {
    // The runner replays the start's region, firewall CIDR and profile: a stop given the
    // account's region now would act on another region than the start's.
    let place = CloudPlace {
        label: "aws1".to_owned(),
        region: Some("eu-west-3".to_owned()),
        tf_env: vec![("AWS_ACCESS_KEY_ID".to_owned(), "k".to_owned())],
        ..Default::default()
    };
    let opts = place.later_options();
    assert!(opts.env.is_empty(), "no value over the start's");
    assert!(opts.lifetime.is_none());
    assert_eq!(opts.secrets.get("AWS_ACCESS_KEY_ID").map(SecretValue::expose), Some("k"));
    assert_eq!(opts.host_label.as_deref(), Some("aws1"));
}

/// Isoloom's Terraform modules ask for the key their machines let in, with no default: a run
/// gives them the runner's own, its public key made when there is none, and its private key's
/// file, which the runner signs in with.
#[tokio::test]
async fn a_run_gives_its_module_the_runners_key() {
    let home = std::env::temp_dir().join(format!("cyberctf-keys-{}", rand::random::<u32>()));
    let run = Deployment::in_cloud(&home, &home.join("lab"), "t", (crate::runtime::lab::CloudForm::VmPerMachine, "aws"), CloudPlace::default()).unwrap();
    let values = run.key_values().await.unwrap();
    let value = |name: &str| values.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or_default();
    assert!(value("ssh_public_key").starts_with("ssh-ed25519 "), "{values:?}");
    let private = std::path::PathBuf::from(value("ssh_private_key_file"));
    assert!(private.is_file() && private.ends_with("ssh/id_ed25519"), "{values:?}");
    assert_eq!(run.key_values().await.unwrap(), values, "the same key each time");
    crate::testing::remove_dir(&home);
}

/// A Terraform run's runner refuses to retire a machine (an apply makes and removes the module's
/// machines): taking the attack box out of a lab on Proxmox or in a cloud asks nothing of it, and
/// the update after it, the module without the box, destroys the box's VM.
#[tokio::test]
async fn retiring_a_machine_of_a_terraform_run_is_left_to_the_update() {
    let home = std::env::temp_dir().join(format!("cyberctf-retire-{}", rand::random::<u32>()));
    let run = Deployment::in_cloud(&home, &home.join("lab"), "t", (crate::runtime::lab::CloudForm::OneVm, "aws"), CloudPlace::default()).unwrap();
    let mut said = Vec::new();
    run.retire("attackbox", &mut |l| said.push(l)).await.unwrap();
    assert!(said.is_empty(), "{said:?}");
    crate::testing::remove_dir(&home);
}

/// A container lab on AWS's container service runs its checks: each runner its module's `checks`
/// output names (a service and its check container), its script handed to the runner's `exec`,
/// which goes through ECS Exec into the service's running task.
#[tokio::test]
async fn a_container_service_labs_checks_run_in_its_check_containers_through_ecs_exec() {
    const OUTPUTS: &str = r#"{"checks":{"value":[{"position":"web","service":"web","container":"isoloom-check","script":".isoloom/cloud-container/checks/web.sh","command":"aws ecs execute-command …"}]}}"#;
    const STATE: &str = r#"{"format_version":"1.0","values":{"root_module":{"resources":[
        {"address":"aws_ecs_service.web","mode":"managed","type":"aws_ecs_service","name":"web","values":{"id":"arn:aws:ecs:eu-west-3:111122223333:service/t/web","cluster":"arn:aws:ecs:eu-west-3:111122223333:cluster/t","name":"web","enable_execute_command":true}}]}}}"#;
    use isothrum_runner::fake::{FakeProcesses, Reply};
    use std::sync::Arc;
    let dir = crate::runtime::test_support::write_lab(
        "version: 1\nname: t\nnetworks: { lan: { cidr: 10.70.0.0/24 } }\nmachines:\n  web: { app: { image: nginx:1.27 }, networks: { lan: 10 } }\nchecks:\n  - { name: web answers, from: web, tcp: web:80 }\n",
    );
    let (module, target) = crate::runtime::lab::cloud_module(&dir, crate::runtime::lab::CloudForm::Service, "aws");
    crate::runtime::lab::prepare(&dir, target).unwrap();
    let checks = module.parent().unwrap().join("checks");
    let script = std::fs::read_dir(&checks).unwrap().next().unwrap().unwrap().path();
    std::fs::write(&script, "echo WEB-RUNNER\n").unwrap();
    let fake = Arc::new(FakeProcesses::model(|call| {
        match (call.program.as_str(), call.args.first().map(String::as_str), call.args.get(1).map(String::as_str)) {
            // The runner's key, which a module may let in.
            (program, ..) if program.ends_with("ssh-keygen") => super::super::scripted_keygen(call),
            ("terraform", Some("version"), _) => Reply::ok(r#"{"terraform_version":"1.10.5"}"#),
            ("terraform", Some("apply"), _) => super::super::scripted_apply(call),
            ("terraform", Some("output"), _) => Reply::ok(OUTPUTS),
            ("terraform", Some("show"), _) => Reply::ok(STATE),
            ("aws", Some("ecs"), Some("list-tasks")) => Reply::ok("arn:aws:ecs:eu-west-3:111122223333:task/t/0123\n"),
            ("aws", Some("ecs"), Some("execute-command")) => Reply::ok(
                "\nThe Session Manager plugin was installed successfully. Use the AWS CLI to start a session.\n\n\nStarting session with SessionId: ecs-execute-command-1\r\nisoloom-check: PASS web answers\r\nisothrum-exit:0\r\n\n\nExiting session with sessionId: ecs-execute-command-1.\n",
            ),
            _ => Reply::ok(""),
        }
    }));
    let home = crate::runtime::paths::runner_home_in(&dir.join("home"));
    let mut config = isothrum_runner::RunnerConfig::new(home.clone());
    config.processes = Arc::clone(&fake) as Arc<dyn isothrum_runner::ProcessRunner>;
    let place = CloudPlace { region: Some("eu-west-3".into()), allowed_cidr: Some("203.0.113.7/32".into()), ..CloudPlace::default() };
    let run = Deployment::in_cloud_with(config, &dir, "t", (crate::runtime::lab::CloudForm::Service, "aws"), place).unwrap();
    run.up(super::super::Inputs::default(), None, &mut |_| {}).await.unwrap();
    let check = run.check().await.unwrap();
    assert!(check.available && check.ok, "{check:?}");
    let results: Vec<(&str, bool, &str)> = check.results.iter().map(|r| (r.name.as_str(), r.ok, r.from.as_str())).collect();
    assert_eq!(results, [("web answers", true, "from web")]);
    let exec = fake.calls().into_iter().find(|c| c.args.get(1).map(String::as_str) == Some("execute-command")).expect("one ECS Exec");
    let at = |flag: &str| exec.args.iter().position(|a| a == flag).map(|i| exec.args[i + 1].as_str());
    assert_eq!((at("--task"), at("--container")), (Some("arn:aws:ecs:eu-west-3:111122223333:task/t/0123"), Some("isoloom-check")));
    super::super::stop_service(&home).await;
}
