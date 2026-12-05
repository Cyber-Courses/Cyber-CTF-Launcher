import { invoke } from "@tauri-apps/api/core";
import { invokeStreaming, invokeUnit } from "@/lib/tauri/invoke";
import type { AzureSubscription, CloudLoginProvider, GcpBillingAccount, GcpOrganization, OciConfig } from "@/lib/tauri/generated";
import { CLOUD_PROVIDERS } from "@/lib/tauri/generated/ProviderNames";

export type { AzureSubscription, CloudLoginProvider, GcpBillingAccount, GcpOrganization, OciConfig };

/** Every cloud labs run in, in the launcher's order (the backend's `Provider::CLOUDS`). */
export { CLOUD_PROVIDERS };

/** The cloud accounts a lab can run in (the backend's `Provider::CLOUDS`). */
export type CloudProvider = (typeof CLOUD_PROVIDERS)[number];

/** Whether `provider` is a cloud account's, not this machine's or a server's. */
export const isCloudProvider = (provider: string | null | undefined): provider is CloudProvider =>
  !!provider && (CLOUD_PROVIDERS as readonly string[]).includes(provider);

/** Signs in to a cloud provider using its CLI's own auth (browser flow): AWS, Azure or GCP. */
export const cloudLogin = (provider: CloudLoginProvider, onLog: (line: string) => void) => invokeStreaming("cloud_login", { provider }, onLog);

/** Cancels the CLI sign-in in progress (`cloudLogin` or `awsLogin`), which then rejects. */
export const cloudLoginCancel = () => invokeUnit("cloud_login_cancel");

// --- AWS ---

/** The identity the AWS CLI resolves for a profile (or the default chain), or null. */
export const awsCliIdentity = (profile?: string) => invoke<string | null>("aws_cli_identity", { profile: profile ?? null });

/** AWS CLI profiles configured on this machine. */
export const awsProfiles = () => invoke<string[]>("aws_profiles");

/** This month's AWS spend so far (USD) as the AWS CLI's profile sees it (the setup form, before
 *  the account is saved), or null if unavailable. A saved account's is `serverMonthToDateCost`. */
export const awsMonthToDateCost = (profile?: string) => invoke<number | null>("aws_month_to_date_cost", { profile: profile ?? null });

/** Browser sign-in for an AWS profile (or the default) via `aws login`, streaming output.
 *  `region` goes to the CLI, which asks for one (and fails here) when none is configured. */
export const awsLogin = (profile: string | null, region: string | null, onLog: (line: string) => void) =>
  invokeStreaming("aws_login", { profile, region }, onLog);

// --- Azure ---

/** Subscriptions the signed-in Azure account can see (`az account list`). Empty if not signed in. */
export const azureSubscriptions = () => invoke<AzureSubscription[]>("azure_subscriptions");

// --- Google Cloud ---

/** The active gcloud account email, or null if the CLI isn't signed in. */
export const gcpAccount = () => invoke<string | null>("gcp_account");

/** Billing accounts the signed-in GCP user can see (for the per-lab projects). */
export const gcpBillingAccounts = () => invoke<GcpBillingAccount[]>("gcp_billing_accounts");

/** Organizations the signed-in GCP user belongs to (empty = personal / no-org account). */
export const gcpOrganizations = () => invoke<GcpOrganization[]>("gcp_organizations");

// --- Oracle Cloud ---

/** Reads ~/.oci/config (DEFAULT profile) for the OCI setup prefill. */
export const ociConfig = () => invoke<OciConfig>("oci_config");
