//! The servers, cloud and account commands, through the functions the Servers and Cloud pages'
//! and the sign-in's commands call.

use serde::Serialize;
use serde_json::{Value, json};

use super::args::{Account, Cloud, CloudArg, Servers};
use super::{Answer, Context, Exit, Failure, Output, id_of, to_json};
use crate::account::auth::AuthStatus;
use crate::cloud_cli::{self, AzureSubscription, OciConfig};
use crate::runtime::server::hosts::{HostList, host_list, save_default};
use crate::runtime::server::{connection_test, setup};

/// Runs a servers command.
pub(super) async fn servers(command: Servers, ctx: &Context, out: &mut Output<'_>) -> Exit {
    let rt = &ctx.runtime;
    match command {
        Servers::List => {
            let answer = host_list(&ctx.dirs).map_err(Failure::from);
            out.show(answer, servers_text)
        }
        Servers::Show { id } => {
            let answer = host_list(&ctx.dirs).map_err(Failure::from).and_then(|l| to_json(&l)).and_then(|l| one_host(&l, &id));
            out.finish(answer, |h| serde_json::to_string_pretty(h).unwrap_or_default())
        }
        Servers::Test { id } => {
            let answer = connection_test::test_connection(rt, &ctx.dirs, &id).await.map_err(Failure::from);
            out.show(answer, |r| format!("{}: {}", if r.ok { "ok" } else { "FAILED" }, r.message))
        }
        Servers::Remove { id } => {
            let answer = match ctx.confirm(out, &format!("Remove the saved server {id}")) {
                Ok(()) => setup::remove(&ctx.dirs, &id).await.map(|()| json!({ "removed": id })).map_err(Failure::from),
                Err(e) => Err(e),
            };
            out.finish(answer, |_| "Removed.".to_owned())
        }
        Servers::SetDefault { id, none } => {
            let answer = if id.is_none() && !none {
                Err(Failure::usage("name the server, or --none"))
            } else {
                save_default(&ctx.dirs, id.clone()).map(|()| json!({ "default": id })).map_err(Failure::from)
            };
            out.finish(answer, |_| "Done.".to_owned())
        }
        Servers::PublicKey => {
            let answer = crate::runtime::ssh::public_key(rt, &ctx.dirs).await.map(|k| json!({ "publicKey": k })).map_err(Failure::from);
            out.finish(answer, |k| k["publicKey"].as_str().unwrap_or_default().to_owned())
        }
    }
}

/// The saved host `id` of the list `l`.
fn one_host(l: &Value, id: &str) -> Answer {
    let host = l["hosts"].as_array().into_iter().flatten().find(|h| h["id"] == id).cloned();
    let mut host = host.ok_or_else(|| Failure::not_ready(format!("no saved server or cloud account `{id}`")))?;
    if let Some(h) = host.as_object_mut() {
        h.insert("default".into(), json!(l["default"] == id));
    }
    Ok(host)
}

/// The host list as text: one a line, the default marked.
fn servers_text(l: &HostList) -> String {
    let rows: Vec<String> = l
        .hosts
        .iter()
        .map(|h| {
            let mark = if l.default.as_deref() == Some(h.id.as_str()) { "*" } else { " " };
            format!("{mark} {:<24} {:<14} {}", h.id, id_of(&h.provider), h.name)
        })
        .collect();
    if rows.is_empty() { "No server or cloud account is saved.".into() } else { rows.join("\n") }
}

/// Runs a cloud command.
pub(super) async fn cloud(rt: &crate::runtime::Context, command: Cloud, out: &mut Output<'_>) -> Exit {
    match command {
        Cloud::Status => {
            let answer = cloud_status(rt).await;
            out.show(Ok(answer), cloud_text)
        }
        Cloud::Signin { cloud, profile } => {
            let mut on_line = |line: String| out.event(&json!({ "event": "line", "line": line }), Some(&line));
            // The command line's one sign-in, which nothing else cancels.
            let signing_in = cloud_cli::CliSignIn::default();
            let done = match cloud {
                CloudArg::Aws => cloud_cli::aws_login(rt, &signing_in, profile, None, &mut on_line).await,
                CloudArg::Azure => cloud_cli::cloud_login(rt, &signing_in, cloud_cli::Cloud::Azure, &mut on_line).await,
                CloudArg::Gcp => cloud_cli::cloud_login(rt, &signing_in, cloud_cli::Cloud::Gcp, &mut on_line).await,
            };
            out.finish(done.map(|()| json!({ "signedIn": true })).map_err(Failure::from), |_| "Signed in.".to_owned())
        }
    }
}

/// What each cloud CLI is signed in as: the Cloud page's accounts.
#[derive(Serialize)]
struct CloudStatus {
    /// The AWS CLI.
    aws: AwsStatus,
    /// The Azure CLI.
    azure: AzureStatus,
    /// The Google Cloud CLI.
    gcp: GcpStatus,
    /// The OCI CLI's configuration.
    oci: OciConfig,
}

/// What the AWS CLI is signed in as, and its profiles.
#[derive(Serialize)]
struct AwsStatus {
    /// The identity its default profile signs in as, when it does.
    identity: Option<String>,
    /// Its profiles.
    profiles: Vec<String>,
}

/// The Azure subscriptions the Azure CLI reaches.
#[derive(Serialize)]
struct AzureStatus {
    /// Its subscriptions.
    subscriptions: Vec<AzureSubscription>,
}

/// The account the Google Cloud CLI is signed in as.
#[derive(Serialize)]
struct GcpStatus {
    /// The account, when it is signed in.
    account: Option<String>,
}

/// What each cloud CLI is signed in as: the Cloud page's accounts.
async fn cloud_status(rt: &crate::runtime::Context) -> CloudStatus {
    CloudStatus {
        aws: AwsStatus { identity: cloud_cli::aws_cli_identity(rt, None).await, profiles: cloud_cli::aws_profiles(rt).await },
        azure: AzureStatus { subscriptions: cloud_cli::azure_subscriptions(rt).await },
        gcp: GcpStatus { account: cloud_cli::gcp_account(rt).await },
        oci: cloud_cli::oci_config(),
    }
}

/// The cloud status as text: one cloud a line.
fn cloud_text(c: &CloudStatus) -> String {
    let or_none = |v: &Option<String>| v.clone().unwrap_or_else(|| "not signed in".to_owned());
    [
        format!("aws: {}", or_none(&c.aws.identity)),
        format!("azure: {} subscriptions", c.azure.subscriptions.len()),
        format!("gcp: {}", or_none(&c.gcp.account)),
        format!("oci: {}", if c.oci.configured { "configured" } else { "not configured" }),
    ]
    .join("\n")
}

/// Runs an account command.
pub(super) async fn account(command: Account, ctx: &Context, out: &mut Output<'_>) -> Exit {
    match command {
        Account::Status => {
            let status = crate::account::auth::auth_status(&ctx.account).await;
            out.show(Ok(status), account_text)
        }
        Account::Signin { browser } => {
            let status = if browser {
                crate::account::auth::auth_login(&ctx.account, |url| {
                    out.event(&json!({ "event": "signInLink", "url": url.as_str() }), Some(&format!("Open this link to sign in: {url}")));
                })
                .await
            } else {
                crate::account::auth::auth_login_device(&ctx.account, |code| {
                    let code = serde_json::to_value(code).unwrap_or(Value::Null);
                    let text = format!(
                        "Go to {} and enter the code {}",
                        code["verificationUri"].as_str().unwrap_or_default(),
                        code["userCode"].as_str().unwrap_or_default()
                    );
                    out.event(&json!({ "event": "deviceCode", "code": code }), Some(&text));
                })
                .await
            };
            out.show(status.map_err(Failure::from), account_text)
        }
        Account::Signout => {
            // The values the account's runs were launched with go with the session.
            let done = crate::account::auth::auth_logout(&ctx.account).await.inspect(|()| crate::runtime::launch_values::forget_all(&ctx.dirs));
            out.finish(done.map(|()| json!({ "signedOut": true })).map_err(Failure::from), |_| "Signed out.".to_owned())
        }
    }
}

/// The account's status as text.
fn account_text(s: &AuthStatus) -> String {
    if s.logged_in {
        format!("Signed in as {} <{}>", s.name.as_deref().unwrap_or_default(), s.email.as_deref().unwrap_or_default())
    } else {
        s.keychain_error.as_deref().map_or_else(|| "Signed out.".to_owned(), |why| format!("Signed out ({why})"))
    }
}
