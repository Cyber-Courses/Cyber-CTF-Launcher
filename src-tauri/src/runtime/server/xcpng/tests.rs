use super::*;
use crate::runtime::server::tls_pin::tests::{FINGERPRINT_A, server_a};

/// A fingerprint no test server offers.
const OTHER: &str = "AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB";

#[tokio::test]
async fn another_kind_of_host_needs_nothing_before_a_run() {
    let t = crate::testing::test_app::TestApp::new();
    let pve = t.host("pve1", "proxmox", serde_json::json!({}));
    assert_eq!(prepare(&crate::testing::context(), &t.dirs(), &pve, Path::new("/nowhere/id_ed25519"), "ssh-ed25519 AAAA").await.unwrap(), None);
    assert!(!ca_path(&t.dirs(), &pve).unwrap().exists(), "nothing written");
}

#[tokio::test]
async fn a_hosts_certificate_is_written_only_once_confirmed_and_while_it_is_the_one_offered() {
    let t = crate::testing::test_app::TestApp::new();
    let (port, requests) = server_a().await;
    let host = |extra: serde_json::Value| {
        let mut h: HostProfile = serde_json::from_value(serde_json::json!({
            "id": "xcp1", "name": "Lab host", "provider": "xcp_ng", "host": "127.0.0.1", "port": port, "username": "root", "insecureTls": true
        }))
        .unwrap();
        if let Some(pin) = extra.get("pin").and_then(|p| p.as_str()) {
            h.tls_fingerprint = Some(pin.parse().unwrap());
        }
        h
    };
    let unconfirmed = pinned_pem(&host(serde_json::json!({}))).await.unwrap_err();
    assert!(unconfirmed.to_string().contains("Confirm the certificate of the XCP-ng host Lab host"), "{unconfirmed}");
    let changed = pinned_pem(&host(serde_json::json!({ "pin": OTHER }))).await.unwrap_err();
    assert!(changed.to_string().contains(FINGERPRINT_A), "the certificate offered is named: {changed}");
    let pem = pinned_pem(&host(serde_json::json!({ "pin": FINGERPRINT_A }))).await.unwrap();
    assert!(pem.starts_with("-----BEGIN CERTIFICATE-----\n") && pem.ends_with("-----END CERTIFICATE-----\n"), "{pem}");
    assert_eq!(requests.load(std::sync::atomic::Ordering::SeqCst), 0, "nothing but handshakes reached the host");
    assert_eq!(ca_path(&t.dirs(), "xcp1").unwrap().file_name().unwrap(), "xcp1.xcp-ng-ca.pem");
}

/// The fake host's root password.
const PASSWORD: &str = "pw";

/// What an XCP-ng 8.3 host's XAPI answers, method by method (its records cut to what is read).
fn xapi(req: &isothrum_runner::fake_https::Request) -> (u16, String) {
    use serde_json::{Value, json};
    let call: Value = serde_json::from_str(&req.body).unwrap();
    let params = call["params"].as_array().cloned().unwrap_or_default();
    let result = match call["method"].as_str().unwrap_or_default() {
        "session.login_with_password" if params.get(1) == Some(&json!(PASSWORD)) => json!("OpaqueRef:s"),
        "session.login_with_password" => {
            let refused = json!({"jsonrpc": "2.0", "error": {"code": 1, "message": "SESSION_AUTHENTICATION_FAILED", "data": ["root", "Authentication failure"]}, "id": 1});
            return (200, refused.to_string());
        }
        "host.get_all_records" => json!({"OpaqueRef:h": {
            "name_label": "xcp-ng", "software_version": {"product_brand": "XCP-ng", "product_version": "8.3.0"},
            "cpu_info": {"cpu_count": "4"}, "metrics": "OpaqueRef:m"
        }}),
        "host_metrics.get_record" => json!({"memory_total": 12_884_365_312_u64, "memory_free": 9_126_412_288_u64}),
        "SR.get_all_records" => json!({
            "OpaqueRef:1": {"name_label": "Local storage", "type": "ext", "content_type": "user", "physical_size": 40_354_775_040_i64, "physical_utilisation": 780_705_792},
            "OpaqueRef:2": {"name_label": "XCP-ng Tools", "type": "iso", "content_type": "iso", "physical_size": -1, "physical_utilisation": -1}
        }),
        "network.get_all_records" => json!({
            "OpaqueRef:b": {"name_label": "Pool-wide network 0", "bridge": "xenbr0", "PIFs": ["OpaqueRef:p"], "other_config": {}}
        }),
        "session.logout" => Value::Null,
        other => panic!("unexpected call {other}"),
    };
    (200, json!({"jsonrpc": "2.0", "result": result, "id": 1}).to_string())
}

/// A saved XCP-ng host on the fake XAPI `api`, its certificate confirmed, with `placement` (its
/// storage repository and uplink network, None for the module's defaults).
fn on(api: &isothrum_runner::fake_https::Server, placement: (Option<&str>, Option<&str>)) -> HostProfile {
    let port: u16 = api.endpoint.rsplit(':').next().unwrap().parse().unwrap();
    let mut h: HostProfile = serde_json::from_value(serde_json::json!({
        "id": "xcp1", "name": "Lab host", "provider": "xcp_ng", "host": "127.0.0.1", "port": port, "username": "root", "insecureTls": true
    }))
    .unwrap();
    h.tls_fingerprint = Some(isothrum_runner::fake_https::fingerprint());
    h.datastore = placement.0.map(str::to_owned);
    h.network = placement.1.map(str::to_owned);
    h
}

#[tokio::test]
async fn a_test_connection_signs_in_and_checks_the_placement_or_its_defaults() {
    let api = isothrum_runner::fake_https::Server::start(xapi).await.unwrap();
    let ok = test(&on(&api, (None, None)), PASSWORD).await;
    assert!(ok.ok && ok.authenticated == Some(true), "{}", ok.message);
    assert_eq!(ok.message, "Signed in to XCP-ng 8.3.0: labs go on Local storage, out through Pool-wide network 0.");
    let named = test(&on(&api, (Some("Local storage"), Some("Pool-wide network 0"))), PASSWORD).await;
    assert!(named.ok, "{}", named.message);
    let sent: Vec<String> =
        api.requests().iter().map(|r| serde_json::from_str::<serde_json::Value>(&r.body).unwrap()["method"].as_str().unwrap().to_owned()).collect();
    assert_eq!(sent.last().map(String::as_str), Some("session.logout"), "the session is ended on the host");
}

#[tokio::test]
async fn a_wrong_password_or_placement_fails_the_test_saying_what_to_change() {
    let api = isothrum_runner::fake_https::Server::start(xapi).await.unwrap();
    let refused = test(&on(&api, (None, None)), "wrong").await;
    assert_eq!((refused.ok, refused.authenticated), (false, Some(false)));
    assert_eq!(refused.message, "The XCP-ng host refused the user root or its password.");
    let wrong = test(&on(&api, (Some("XCP-ng Tools"), Some("SSD net"))), PASSWORD).await;
    assert_eq!((wrong.ok, wrong.authenticated), (false, Some(true)));
    assert!(wrong.message.starts_with("The storage repository \"XCP-ng Tools\" can't hold a VM's disks. There is no network \"SSD net\""), "{}", wrong.message);
    assert!(wrong.message.ends_with("Change it in the host's placement."), "{}", wrong.message);
}

#[tokio::test]
async fn an_unconfirmed_or_unreachable_host_fails_the_test_before_any_password() {
    let api = isothrum_runner::fake_https::Server::start(xapi).await.unwrap();
    let mut changed = on(&api, (None, None));
    changed.tls_fingerprint = Some(OTHER.parse().unwrap());
    let refused = test(&changed, PASSWORD).await;
    assert_eq!((refused.ok, refused.authenticated), (false, None));
    assert!(refused.message.starts_with("Couldn't sign in to the XCP-ng host"), "{}", refused.message);
    assert!(api.requests().is_empty(), "no password went out");
}

#[tokio::test]
async fn the_capacity_is_the_hosts_cpus_and_memory() {
    let api = isothrum_runner::fake_https::Server::start(xapi).await.unwrap();
    let c = capacity(&on(&api, (None, None)), PASSWORD).await.unwrap();
    assert_eq!((c.cores, c.mem_total, c.mem_free), (4, 12_884_365_312, 9_126_412_288));
    let rejected = capacity(&on(&api, (None, None)), "wrong").await.err().unwrap();
    assert!(rejected.to_string().contains("couldn't sign in to the XCP-ng host"), "{rejected}");
    let mut changed = on(&api, (None, None));
    changed.tls_fingerprint = Some(OTHER.parse().unwrap());
    let refused = capacity(&changed, PASSWORD).await.err().unwrap();
    assert!(refused.to_string().contains("Lab host"), "the refusal names the host: {refused}");
}

#[test]
fn a_finding_starts_a_sentence() {
    assert_eq!(capitalized("there is no network"), "There is no network");
    assert_eq!(capitalized(""), "");
}
