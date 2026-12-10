//! The launcher's hosts and cloud accounts in the terms of Isoloom's Terraform modules (their
//! variables (Isoloom's docs/runner.md), and the Proxmox module's) and of its Vagrantfiles (the ESXi
//! plugin's environment). Isoloom's modules keep their own conventions; the mapping from the
//! launcher's providers, profiles and credentials to them lives here.

use super::names::esxi;
use crate::runtime::providers::Provider;
use crate::runtime::proxmox;
use crate::runtime::server::{DEFAULT_AUTO_STOP_HOURS, HostProfile, size_var};

/// The environment Isoloom's Vagrantfiles read to reach an ESXi host (the `vagrant-vmware-esxi`
/// plugin's settings), from the host's profile and password.
pub fn esxi_env(h: &HostProfile, password: &str) -> Vec<(String, String)> {
    let mut env = vec![
        (esxi::HOSTNAME.to_string(), h.host.clone()),
        (esxi::HOSTPORT.to_string(), h.port.to_string()),
        (esxi::USERNAME.to_string(), h.username.clone()),
        (esxi::PASSWORD.to_string(), password.to_string()),
    ];
    if let Some(v) = &h.datastore {
        env.push((esxi::DATASTORE.into(), v.clone()));
    }
    if let Some(v) = &h.network {
        env.push((esxi::VIRTUAL_NETWORK.into(), v.clone()));
    }
    if let (true, Some(pin)) = (h.insecure_tls, h.tls_fingerprint) {
        env.push((esxi::TLS_FINGERPRINT.into(), pin.to_string()));
    }
    env
}

/// The variables of a lab's Isoloom module on host `h` (a cloud account, a Proxmox or an XCP-ng
/// server), with its secret: where and how big, and how to reach it.
pub fn host_vars(h: &HostProfile, password: &str) -> Vec<(String, String)> {
    if h.provider.is_cloud() {
        cloud_vars(h)
    } else if h.provider == Provider::XcpNg {
        xcpng_vars(h, password)
    } else {
        proxmox_vars(h, password)
    }
}

/// Isoloom's XCP-ng module variables: the API connection, then storage repository and uplink
/// network. The API's certificate is always checked, against the one the player confirmed, which
/// a run writes as the module's CA file (`server::xcpng::prepare`); the control domain's SSH signs
/// in with the runner's key (the module's `ssh_private_key_file`), which the run lets in.
fn xcpng_vars(h: &HostProfile, password: &str) -> Vec<(String, String)> {
    let mut vars = vec![
        ("xcpng_host", h.host.clone()),
        ("xcpng_username", h.username.clone()),
        ("xcpng_password", password.to_string()),
        ("xcpng_insecure", "false".to_string()),
    ];
    if let Some(v) = &h.datastore {
        vars.push(("sr_name", v.clone()));
    }
    if let Some(v) = &h.network {
        vars.push(("uplink_network", v.clone()));
    }
    vars.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

/// A cloud module's variables: region, auto-stop, size, and the account's own placement.
fn cloud_vars(h: &HostProfile) -> Vec<(String, String)> {
    let hours = h.auto_stop_hours.unwrap_or(DEFAULT_AUTO_STOP_HOURS);
    // `auto_stop_hours` is the launcher's own (expiry, reaper); Isoloom's modules take minutes.
    let mut vars = vec![
        ("region".to_string(), h.region().unwrap_or_default().to_string()),
        ("auto_stop_hours".to_string(), hours.to_string()),
        // Saturating: the form caps the hours, but the profile file can hold anything.
        ("auto_stop_minutes".to_string(), hours.saturating_mul(60).to_string()),
    ];
    // The size, under each module's own variable name.
    if let (Some(size), Some(name)) = (h.size(), size_var(h.provider)) {
        vars.push((name.into(), size.to_string()));
    }
    // GCP: the account's labs project (see `gcp`), else a project per lab from the billing
    // account (the module creates and deletes it).
    if h.provider == Provider::Gcp {
        if let Some(p) = &h.gcp_project {
            vars.push(("project".into(), p.clone()));
        } else {
            vars.push(("billing_account".into(), h.cloud_account().unwrap_or_default().to_string()));
            if let Some(org) = h.gcp_org() {
                vars.push(("org_id".into(), org.to_string()));
            }
        }
    }
    // OCI deploys into a compartment (the tenancy root works).
    if h.provider == Provider::Oci {
        vars.push(("compartment_id".into(), h.cloud_account().unwrap_or_default().to_string()));
    }
    vars
}

/// The private key Proxmox's module signs in to the node with, for the snippets (a token setup).
pub const NODE_KEY: &str = "proxmox_ssh_private_key_file";

/// The SHA-256 of the server's certificate the player confirmed, for the runner's requests to its
/// API (`isothrum::server` hands it on as `PROXMOX_VE_TLS_FINGERPRINT`); no module variable.
pub const TLS_PIN: &str = "proxmox_tls_fingerprint";

/// Isoloom's Proxmox module variables: the API connection, then node / storage / bridge.
fn proxmox_vars(h: &HostProfile, password: &str) -> Vec<(String, String)> {
    let mut vars = vec![
        ("proxmox_endpoint", proxmox::terraform_endpoint(h)),
        ("proxmox_username", proxmox::token_user(&h.username).to_string()),
        ("proxmox_insecure", h.insecure_tls.to_string()),
        // Snippets go over SSH to the address the player entered.
        ("proxmox_ssh_address", h.host.clone()),
    ];
    // An API token replaces the password for the API; the snippet upload then signs in to the
    // node with a key: the player's own when the setup signed in with it, else the launcher's
    // (`launch::server_place` adds it).
    if proxmox::is_token(&h.username) {
        vars.push(("proxmox_api_token", proxmox::terraform_token(&h.username, password)));
        vars.push(("proxmox_ssh_username", proxmox::ssh_user(&h.username).to_string()));
        if let Some(key) = &h.ssh_key {
            vars.push((NODE_KEY, key.path.clone()));
        }
    } else {
        vars.push(("proxmox_password", password.to_string()));
    }
    // The certificate the player confirmed for a self-signed server: the runner's own requests
    // (a VM's state, its console) trust it alone, as the launcher's do.
    if let (true, Some(pin)) = (h.insecure_tls, h.tls_fingerprint) {
        vars.push((TLS_PIN, pin.to_string()));
    }
    if let Some(v) = &h.node {
        vars.push(("node", v.clone()));
    }
    if let Some(v) = &h.datastore {
        vars.push(("datastore", v.clone()));
    }
    if let Some(v) = &h.network {
        vars.push(("uplink_bridge", v.clone()));
    }
    if let Some(v) = &h.image_storage {
        vars.push(("image_datastore", v.clone()));
    }
    if let Some(v) = &h.snippet_storage {
        vars.push(("snippets_datastore", v.clone()));
    }
    vars.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::profile_tests::{bare_profile as profile, get, profile as full_profile};

    #[test]
    fn esxi_env_is_the_plugins() {
        let env = esxi_env(&full_profile(Provider::VmwareEsxi), "s3cret");
        let names: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["ESXI_HOSTNAME", "ESXI_HOSTPORT", "ESXI_USERNAME", "ESXI_PASSWORD", "ESXI_DATASTORE", "ESXI_VIRTUAL_NETWORK"]);
        assert_eq!(get(&env, "ESXI_DATASTORE"), Some("ssd1"));
        assert!(get(&esxi_env(&profile(Provider::VmwareEsxi), "x"), "ESXI_DATASTORE").is_none());
        assert!(get(&env, "ESXI_TLS_FINGERPRINT").is_none(), "no pin, none handed on");
    }

    #[test]
    fn an_esxi_host_s_confirmed_certificate_is_handed_to_the_run() {
        use crate::runtime::server::tls_pin::{Fingerprint, tests::FINGERPRINT_A};
        let mut h = full_profile(Provider::VmwareEsxi);
        (h.insecure_tls, h.tls_fingerprint) = (true, Fingerprint::parse(FINGERPRINT_A));
        let env = esxi_env(&h, "s3cret");
        assert_eq!(get(&env, "ESXI_TLS_FINGERPRINT"), Some(Fingerprint::parse(FINGERPRINT_A).unwrap().to_string().as_str()));
        h.insecure_tls = false;
        assert!(get(&esxi_env(&h, "s3cret"), "ESXI_TLS_FINGERPRINT").is_none(), "a trusted certificate pins nothing");
    }

    #[test]
    fn aws_keys_vars_carry_no_proxmox_settings() {
        let h = HostProfile {
            provider: Provider::Aws,
            host: "eu-west-3".into(),
            username: "AKIAIOSFODNN7EXAMPLE".into(),
            datastore: Some("t3.small".into()),
            ..full_profile(Provider::Proxmox)
        };
        let vars = host_vars(&h, "sec");
        assert_eq!(get(&vars, "region"), Some("eu-west-3"));
        assert!(get(&vars, "proxmox_password").is_none());
    }

    #[test]
    fn a_zero_auto_stop_is_zero_minutes_and_no_size_leaves_the_modules_default() {
        let mut h = profile(Provider::Aws);
        h.host = "eu-west-3".into();
        h.auto_stop_hours = Some(0);
        let vars = host_vars(&h, "");
        assert_eq!((get(&vars, "auto_stop_hours"), get(&vars, "auto_stop_minutes")), (Some("0"), Some("0")));
        assert!(get(&vars, "instance_type").is_none());
    }

    #[test]
    fn an_auto_stop_beyond_the_u32_range_saturates_instead_of_wrapping() {
        // The form caps the value at 72, but the profile is read back from a file an older
        // version or a hand edit can hold anything in: it panicked (debug) or wrapped (release).
        let mut h = profile(Provider::Aws);
        h.host = "eu-west-3".into();
        h.auto_stop_hours = Some(u32::MAX / 60 + 1);
        let vars = host_vars(&h, "");
        assert_eq!(get(&vars, "auto_stop_minutes"), Some(u32::MAX.to_string().as_str()));
    }

    #[test]
    fn cloud_terraform_vars_carry_region_and_auto_stop_minutes() {
        let mut h = profile(Provider::Aws);
        h.host = "eu-west-3".into();
        h.auto_stop_hours = Some(3);
        h.datastore = Some("t3.small".into());
        let vars = host_vars(&h, "sec");
        assert_eq!(get(&vars, "region"), Some("eu-west-3"));
        assert_eq!(get(&vars, "auto_stop_hours"), Some("3"));
        assert_eq!(get(&vars, "auto_stop_minutes"), Some("180"));
        // AWS size var is instance_type.
        assert_eq!(get(&vars, "instance_type"), Some("t3.small"));
        // No auto_stop_hours set falls back to the default.
        h.auto_stop_hours = None;
        let vars = host_vars(&h, "sec");
        assert_eq!(get(&vars, "auto_stop_hours"), Some(DEFAULT_AUTO_STOP_HOURS.to_string().as_str()));
    }

    #[test]
    fn cloud_size_var_name_differs_per_provider() {
        let size = |p: Provider, var: &str| {
            let mut h = profile(p);
            h.datastore = Some("sz".into());
            h.host = match p {
                Provider::Azure => "westeurope".into(),
                Provider::Gcp => "europe-west1".into(),
                Provider::DigitalOcean => "fra1".into(),
                Provider::Linode => "eu-central".into(),
                _ => "eu-west-3".into(),
            };
            assert_eq!(get(&host_vars(&h, ""), var), Some("sz"), "{p:?}");
        };
        size(Provider::Azure, "size");
        size(Provider::DigitalOcean, "size");
        size(Provider::Gcp, "machine_type");
        size(Provider::Linode, "type");
        size(Provider::Aws, "instance_type");
    }

    #[test]
    fn gcp_vars_prefer_existing_project_else_billing_account() {
        let mut h = profile(Provider::Gcp);
        h.host = "europe-west1".into();
        h.username = "0X0X0X-0X0X0X-0X0X0X".into();
        h.node = Some("123456789012".into());
        // No project yet: pass billing account and org.
        let vars = host_vars(&h, "");
        assert_eq!(get(&vars, "billing_account"), Some("0X0X0X-0X0X0X-0X0X0X"));
        assert_eq!(get(&vars, "org_id"), Some("123456789012"));
        assert!(get(&vars, "project").is_none());
        // An established project is reused instead.
        h.gcp_project = Some("cyberctf-labs-xyz".into());
        let vars = host_vars(&h, "");
        assert_eq!(get(&vars, "project"), Some("cyberctf-labs-xyz"));
        assert!(get(&vars, "billing_account").is_none());
    }

    #[test]
    fn oci_vars_carry_the_compartment() {
        let mut h = profile(Provider::Oci);
        h.host = "eu-frankfurt-1".into();
        h.username = "ocid1.compartment.oc1..aaaa".into();
        assert_eq!(get(&host_vars(&h, ""), "compartment_id"), Some("ocid1.compartment.oc1..aaaa"));
    }

    #[test]
    fn proxmox_password_vars_build_the_endpoint_and_connection() {
        let mut h = profile(Provider::Proxmox);
        h.username = "root@pam".into();
        h.node = Some("pve".into());
        let vars = host_vars(&h, "pw");
        assert_eq!(get(&vars, "proxmox_endpoint"), Some("https://10.0.0.5:8006/"));
        assert_eq!(get(&vars, "proxmox_username"), Some("root@pam"));
        assert_eq!(get(&vars, "proxmox_password"), Some("pw"));
        assert_eq!(get(&vars, "node"), Some("pve"));
        // A password setup carries no api token var.
        assert!(get(&vars, "proxmox_api_token").is_none());
        assert!(get(&vars, TLS_PIN).is_none(), "a certificate the system's store checks has no pin");
    }

    #[test]
    fn a_self_signed_servers_confirmed_certificate_is_handed_to_the_runner() {
        let mut h = profile(Provider::Proxmox);
        let pin = crate::runtime::server::tls_pin::Fingerprint::of(b"cert");
        (h.insecure_tls, h.tls_fingerprint) = (true, Some(pin));
        assert_eq!(get(&host_vars(&h, "pw"), TLS_PIN), Some(pin.to_string().as_str()));
        h.tls_fingerprint = None;
        assert!(get(&host_vars(&h, "pw"), TLS_PIN).is_none(), "none before the player confirmed one");
    }

    #[test]
    fn xcpng_vars_are_its_modules_with_the_certificate_always_checked() {
        let mut h = profile(Provider::XcpNg);
        (h.datastore, h.network) = (Some("Local storage".into()), Some("Pool-wide network 0".into()));
        let vars = host_vars(&h, "pw");
        let names: Vec<&str> = vars.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["xcpng_host", "xcpng_username", "xcpng_password", "xcpng_insecure", "sr_name", "uplink_network"]);
        assert_eq!(get(&vars, "xcpng_host"), Some("10.0.0.5"));
        assert_eq!(get(&vars, "xcpng_username"), Some("root"));
        assert_eq!(get(&vars, "xcpng_insecure"), Some("false"), "self-signed or not: the run writes its CA file");
        assert_eq!(get(&vars, "uplink_network"), Some("Pool-wide network 0"));
        (h.datastore, h.network) = (None, None);
        let bare = host_vars(&h, "pw");
        assert!(get(&bare, "sr_name").is_none() && get(&bare, "uplink_network").is_none(), "the module's defaults");
        assert!(bare.iter().all(|(k, _)| !k.starts_with("proxmox_")));
    }

    #[test]
    fn proxmox_token_vars_use_api_token_and_ssh_user() {
        let mut h = profile(Provider::Proxmox);
        h.username = "root@pam!cyberctf".into();
        let vars = host_vars(&h, "sec");
        assert_eq!(get(&vars, "proxmox_username"), Some("root@pam"));
        assert_eq!(get(&vars, "proxmox_api_token"), Some("root@pam!cyberctf=sec"));
        assert_eq!(get(&vars, "proxmox_ssh_username"), Some("root"));
        assert!(get(&vars, "proxmox_password").is_none());
    }
}
