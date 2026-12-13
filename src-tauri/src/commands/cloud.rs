//! The cloud accounts' commands: the CLIs' sign-ins and what each CLI can see.

use tauri::ipc::Channel;

use crate::cloud_cli::{self, AzureSubscription, Cloud, GcpBillingAccount, GcpOrganization, OciConfig};
use crate::error::Result;

use super::lines;
use crate::AppHandle;

/// The app's CLI sign-in, from its state.
fn signing_in(app: &AppHandle) -> cloud_cli::CliSignIn {
    tauri::Manager::state::<cloud_cli::CliSignIn>(app).inner().clone()
}

/// Signs in to `provider` through its CLI, the CLI's lines sent on `logs` (see [`cloud_cli::cloud_login`]).
#[tauri::command]
pub async fn cloud_login(app: AppHandle, provider: Cloud, logs: Channel<String>) -> Result<()> {
    let rt = super::runtime_of(&app);
    cloud_cli::cloud_login(&rt, &signing_in(&app), provider, lines(logs)).await
}

/// Cancels the CLI sign-in in progress, if any.
#[tauri::command]
pub fn cloud_login_cancel(app: AppHandle) {
    cloud_cli::cloud_login_cancel(&signing_in(&app));
}

/// Signs in to AWS in the browser (`aws login`), the CLI's lines sent on `logs`.
#[tauri::command]
pub async fn aws_login(app: AppHandle, profile: Option<String>, region: Option<String>, logs: Channel<String>) -> Result<()> {
    let rt = super::runtime_of(&app);
    cloud_cli::aws_login(&rt, &signing_in(&app), profile, region, lines(logs)).await
}

/// The identity the AWS CLI resolves for `profile`, if any.
#[tauri::command]
pub async fn aws_cli_identity(app: AppHandle, profile: Option<String>) -> Option<String> {
    let rt = super::runtime_of(&app);
    cloud_cli::aws_cli_identity(&rt, profile).await
}

/// This month's AWS spend so far, as the AWS CLI's `profile` sees it.
#[tauri::command]
pub async fn aws_month_to_date_cost(app: AppHandle, profile: Option<String>) -> Option<f64> {
    let rt = super::runtime_of(&app);
    cloud_cli::aws_month_to_date_cost(&rt, profile).await
}

/// The AWS CLI profiles configured on this machine.
#[tauri::command]
pub async fn aws_profiles(app: AppHandle) -> Vec<String> {
    let rt = super::runtime_of(&app);
    cloud_cli::aws_profiles(&rt).await
}

/// The Azure subscriptions the signed-in account can see.
#[tauri::command]
pub async fn azure_subscriptions(app: AppHandle) -> Vec<AzureSubscription> {
    let rt = super::runtime_of(&app);
    cloud_cli::azure_subscriptions(&rt).await
}

/// The OCI CLI's default profile.
#[tauri::command]
pub async fn oci_config() -> OciConfig {
    cloud_cli::oci_config()
}

/// The account gcloud is signed in with, if any.
#[tauri::command]
pub async fn gcp_account(app: AppHandle) -> Option<String> {
    let rt = super::runtime_of(&app);
    cloud_cli::gcp_account(&rt).await
}

/// The GCP billing accounts the signed-in user can see.
#[tauri::command]
pub async fn gcp_billing_accounts(app: AppHandle) -> Vec<GcpBillingAccount> {
    let rt = super::runtime_of(&app);
    cloud_cli::gcp_billing_accounts(&rt).await
}

/// The GCP organizations the signed-in user belongs to.
#[tauri::command]
pub async fn gcp_organizations(app: AppHandle) -> Vec<GcpOrganization> {
    let rt = super::runtime_of(&app);
    cloud_cli::gcp_organizations(&rt).await
}

#[cfg(test)]
mod tests {
    use isothrum_runner::fake::{FakeProcesses, Reply};

    use super::*;
    use crate::testing::test_app::Sink;

    #[tokio::test]
    async fn each_cloud_command_answers_through_its_cli_and_none_answering_reads_as_nothing() {
        // Every CLI refuses: the sign-ins fail saying why, the reads find nothing.
        let tools = crate::runtime::providers::testing::fake(FakeProcesses::model(|_| Reply::fail(1, "not signed in")));
        let (t, logs) = (crate::testing::test_app::TestApp::on(tools.context().clone()), Sink::default());
        assert!(cloud_login(t.handle().clone(), Cloud::Azure, logs.channel()).await.is_err());
        assert!(aws_login(t.handle().clone(), Some("dev".into()), None, logs.channel()).await.is_err());
        cloud_login_cancel(t.handle().clone());
        assert_eq!(aws_cli_identity(t.handle().clone(), None).await, None);
        assert_eq!(aws_month_to_date_cost(t.handle().clone(), None).await, None);
        assert_eq!(aws_profiles(t.handle().clone()).await, Vec::<String>::new());
        assert!(azure_subscriptions(t.handle().clone()).await.is_empty());
        assert_eq!(gcp_account(t.handle().clone()).await, None);
        assert!(gcp_billing_accounts(t.handle().clone()).await.is_empty());
        assert!(gcp_organizations(t.handle().clone()).await.is_empty());
        let _ = oci_config().await;
    }
}
