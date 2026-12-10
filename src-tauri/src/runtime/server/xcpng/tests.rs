use super::*;
use crate::runtime::server::tls_pin::tests::{FINGERPRINT_A, server_a};

/// A fingerprint no test server offers.
const OTHER: &str = "AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB";

#[tokio::test]
async fn another_kind_of_host_needs_nothing_before_a_run() {
    let t = crate::testing::test_app::TestApp::new();
    let pve = t.host("pve1", "proxmox", serde_json::json!({}));
    assert_eq!(prepare(&t.dirs(), &pve, Path::new("/nowhere/id_ed25519"), "ssh-ed25519 AAAA").await.unwrap(), None);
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
