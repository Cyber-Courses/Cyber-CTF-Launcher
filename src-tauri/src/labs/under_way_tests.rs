//! A lab's run in the runner service while an operation is under way, as the command line's
//! `labs logs --follow` and a stop see it: the lab run from a folder (`labs`), then driven on the scripted
//! engine's slow side (`runtime::isothrum::compose_engine`).

use std::time::Duration;

use crate::runtime::isothrum::compose_engine::serve_for;
use crate::testing::test_app::TestApp;

const SPEC: &str = "version: 1\nname: web\nnetworks:\n  lab: { cidr: 10.30.0.0/24 }\nmachines:\n  web:\n    networks: { lab: 10 }\n    ports: { web: { port: 80, protocol: http } }\n    app: { image: nginx:1.27 }\n";

/// On this machine's Docker, on free ports.
const HERE: crate::runtime::placement::Placement = crate::runtime::placement::Placement::Docker { engine: None, default_ports: false };

/// A folder of its own holding the lab's spec, as a lab is imported from: the folder's root (kept
/// while the test runs) and the lab's folder.
fn lab_folder() -> (crate::testing::TempDir, std::path::PathBuf) {
    let src = crate::testing::temp_dir("engine-lab");
    let folder = src.join("web");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("isoloom.yml"), SPEC).unwrap();
    (src, folder)
}

/// An operation under way in the runner service is seen busy, journaled and followed to its
/// end by another caller; one following the service's others hears the run leave its state.
#[tokio::test]
async fn an_operation_under_way_is_seen_journaled_and_followed_to_its_end() {
    let docker = crate::runtime::providers::testing::docker_answers();
    let t = TestApp::on(docker.context().clone());
    let dirs = t.dirs();
    let engine = serve_for(&dirs);
    let (_src, folder) = lab_folder();
    crate::labs::run_local((&t.context(), &dirs), "local-web", &folder, HERE, |_| {}).await.unwrap();
    // A resume on a slow engine: under way for a while.
    crate::runtime::park_lab(&dirs, "local-web", crate::runtime::Runtime::Docker, crate::runtime::Park::Shutdown, |_| {}).await.unwrap();
    engine.lock().unwrap().slow_up = Some(Duration::from_secs(3));
    let resumed = tokio::spawn({
        let dirs = dirs.clone();
        async move { crate::runtime::resume_lab(&dirs, "local-web", crate::runtime::Runtime::Docker, |_| {}).await }
    });
    while !crate::runtime::isothrum::run_busy(&dirs, "local-web").await {
        tokio::task::yield_now().await;
    }
    assert_eq!(crate::runtime::isothrum::busy_in_service(&dirs).await.unwrap(), ["local-web"]);
    let journal = crate::runtime::isothrum::journal_of(&dirs, "local-web").await.unwrap();
    assert!(journal[0].ended.is_none(), "the resume, under way: {journal:?}");
    // Its others' follower is told it (it was under way when following began) until it ends.
    let mut told = Vec::new();
    let mut tell = |o| told.push(format!("{o:?}"));
    let others = crate::runtime::isothrum::follow_others(&dirs, &mut tell);
    let mut lines = Vec::new();
    let mut line = |l: String| lines.push(l);
    let followed = crate::runtime::isothrum::follow_under_way(&dirs, "local-web", &mut line);
    tokio::select! {
        r = others => panic!("the service's stream ended: {r:?}"),
        r = followed => r.unwrap(),
    }
    resumed.await.unwrap().unwrap();
    drop(tell);
    assert!(!crate::runtime::isothrum::run_busy(&dirs, "local-web").await);
    // The resume is this process's own: its others' follower never tells it as another's, only
    // that the run left its parked state, and that only when the run left it after the
    // following began (the resume was already under way then, so it may have left it before).
    assert!(told.iter().all(|o| o.starts_with("Left")), "{told:?}");
    // Nothing under way: nothing to follow, nothing to cancel.
    crate::runtime::isothrum::follow_under_way(&dirs, "local-web", &mut |_| {}).await.unwrap();
    crate::runtime::isothrum::end_operations(&dirs, "local-web").await;
}
