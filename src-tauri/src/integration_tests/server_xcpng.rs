//! A real XCP-ng host through the launcher's own code: its Test connection as the Servers page
//! runs it (on the certificate confirmed first, root's password, a wrong password, a storage
//! repository that isn't there), its capacity, and what a run on it needs before it starts: the
//! confirmed certificate written as the module's CA file, and a key let in to root over SSH, which
//! then signs in with it. `tests/integration/run.sh`'s server tier runs it (`pnpm test:servers`),
//! skipped, naming what is missing, without its settings. Nothing is made on the host but the key
//! in root's `authorized_keys`.
//!
//! ```text
//! CYBERCTF_TEST_XCPNG_HOST=<address> CYBERCTF_TEST_XCPNG_PASSWORD=<root's password> \
//! [CYBERCTF_TEST_XCPNG_SR=<storage repository> CYBERCTF_TEST_XCPNG_NETWORK=<uplink network>] \
//! cargo test --lib -- --ignored --nocapture --exact integration_tests::server_xcpng::an_xcpng_host_passes_the_connection_test
//! ```

use std::time::Duration;

use super::support::{check, knob, var};
use crate::runtime::providers::Provider;
use crate::runtime::server::{HostProfile, xcpng};

/// Host `address` as the setup saves it: root, its API's port, its certificate pinned as `pin`, the
/// storage repository `sr` and the uplink `network`.
fn profile(address: &str, pin: crate::runtime::server::tls_pin::Fingerprint, sr: Option<String>, network: Option<String>) -> HostProfile {
    let mut h = crate::runtime::server::profile::tests::profile(Provider::XcpNg);
    (h.id, h.name, h.host, h.username) = ("xcp-it".into(), "XCP-ng under test".into(), address.to_owned(), "root".into());
    (h.datastore, h.network, h.node) = (sr, network, None);
    (h.insecure_tls, h.tls_fingerprint) = (true, Some(pin));
    h
}

#[tokio::test]
#[ignore = "needs an XCP-ng host; see the module docs"]
async fn an_xcpng_host_passes_the_connection_test() {
    let (Some(address), Some(password)) = (knob("CYBERCTF_TEST_XCPNG_HOST"), knob("CYBERCTF_TEST_XCPNG_PASSWORD")) else {
        return;
    };
    let (sr, network) = (var("CYBERCTF_TEST_XCPNG_SR"), var("CYBERCTF_TEST_XCPNG_NETWORK"));
    let mut f = Vec::new();
    // The certificate, read and confirmed as the player confirms it on first use.
    let pin = isothrum_machine::place::certificate(&address, 443, Duration::from_secs(10)).await.unwrap_or_else(|e| panic!("its certificate is read: {e}"));
    let h = profile(&address, pin, sr.clone(), network.clone());

    let r = xcpng::test(&h, &password).await;
    check(r.ok && r.authenticated == Some(true), format!("root's password passes ({})", r.message), &mut f);
    let r = xcpng::test(&h, "not-the-password").await;
    check(!r.ok && r.authenticated == Some(false), format!("a wrong password is refused ({})", r.message), &mut f);
    let r = xcpng::test(&profile(&address, pin, Some("No such SR".into()), network.clone()), &password).await;
    check(!r.ok && r.message.contains("No such SR"), format!("a storage repository that isn't there is named ({})", r.message), &mut f);
    match xcpng::capacity(&h, &password).await {
        Ok(c) => check(
            c.cores > 0 && c.mem_total >= c.mem_free,
            format!("its capacity is read ({} cores, {} of {} bytes free)", c.cores, c.mem_free, c.mem_total),
            &mut f,
        ),
        Err(e) => check(false, format!("its capacity is read ({e})"), &mut f),
    }

    // A run's preparation, on the host saved as the setup saves it.
    let app = crate::testing::test_app::TestApp::scenario();
    crate::runtime::server::secrets::use_test_file(app.data().join("secrets.json"));
    crate::runtime::server::store::update(&app.dirs(), |s| {
        s.hosts.push(h.clone());
        Ok(())
    })
    .unwrap();
    crate::runtime::server::secrets::set_secret(&h.id, &password).unwrap();
    let (key, public) = crate::runtime::ssh::ensure_key(&crate::runtime::Context::default(), &app.dirs())
        .await
        .unwrap_or_else(|e| panic!("the launcher's SSH key is made: {e}"));
    super::server_lab::trust_on_first_use(&crate::runtime::Context::default(), &address, &[key.as_path()]).await;
    match xcpng::prepare(&crate::runtime::Context::default(), &app.dirs(), &h.id, &key, &public).await {
        Ok(Some((name, path))) => {
            let pem = std::fs::read_to_string(&path).unwrap_or_default();
            check(
                name == xcpng::CA_VAR && pem.starts_with("-----BEGIN CERTIFICATE-----"),
                format!("the certificate is written for the module ({path})"),
                &mut f,
            );
        }
        other => check(false, format!("a run is prepared ({other:?})"), &mut f),
    }
    let known = crate::runtime::ssh::node_known_hosts(&key);
    let signed_in = std::process::Command::new("ssh")
        .args(["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", "-o"])
        .arg(format!("UserKnownHostsFile={}", known.display()))
        .arg("-i")
        .arg(&key)
        .args([&format!("root@{address}"), "xe", "host-list", "--minimal"])
        .output()
        .map(|o| o.status.success());
    check(matches!(signed_in, Ok(true)), format!("the key let in signs in to root ({signed_in:?})"), &mut f);
    assert!(f.is_empty(), "{f:#?}");
}
