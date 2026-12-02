use std::collections::HashSet;

use isothrum_client::v1::{OperationId, phase_event};
use isothrum_runner::{Op, OperationPhase, RunName, RunnerConfig};

use super::{Others, OthersTold};
use crate::testing::service::serve;

/// What `others` tells of `events` (each with whether its operation is this process's), in words.
fn told(others: &mut OthersTold, events: &[(isothrum_runner::Event, bool)]) -> Vec<String> {
    let mut said = Vec::new();
    for (event, mine) in events {
        others.take(event, *mine, &mut |o| {
            said.push(match o {
                Others::Began { operation, run, op } => format!("began {operation} {op:?} of {run}"),
                Others::Line { operation, .. } => format!("line {operation}"),
                Others::Step { operation, step } => format!("step {operation} {}", step.step),
                Others::Ended { operation, error } => format!("ended {operation}{}", if error.is_some() { " failed" } else { "" }),
                Others::Left { run } => format!("left {run}"),
            });
        });
    }
    said
}

/// The `operation` event of operation `id`, an `up` of run `web`, saying `phase`.
fn phase(id: i64, phase: OperationPhase) -> isothrum_runner::Event {
    phase_event(&RunName::new("cyberctf-web").unwrap(), (Op::Up, OperationId(id)), phase, None, None)
}

#[test]
fn another_process_s_operation_is_told_begun_then_ended() {
    let mut others = OthersTold::since_now(HashSet::new());
    let said = told(&mut others, &[(phase(7, OperationPhase::Started), false), (phase(7, OperationPhase::Ended), false)]);
    assert_eq!(said, ["began 7 Up of cyberctf-web", "ended 7"]);
}

#[test]
fn another_process_s_operation_s_steps_and_lines_are_told() {
    let mut others = OthersTold::since_now(HashSet::new());
    let of_7 = |kind: isothrum_runner::EventKind| {
        let mut event = phase(7, OperationPhase::Started);
        event.kind = kind;
        event
    };
    let step = of_7(isothrum_runner::EventKind::Step { step: "images".into(), state: isothrum_runner::StepState::Started, label: None, count: None });
    let line = of_7(isothrum_runner::EventKind::Log { step: "up".into(), stream: isothrum_runner::Stream::Stdout, line: " web Pulling".into() });
    let said = told(&mut others, &[(phase(7, OperationPhase::Started), false), (step, false), (line, false)]);
    assert_eq!(said, ["began 7 Up of cyberctf-web", "step 7 images", "line 7"]);
}

#[test]
fn an_operation_of_ours_is_never_told() {
    let mut others = OthersTold::since_now(HashSet::new());
    let said = told(&mut others, &[(phase(8, OperationPhase::Started), true), (phase(8, OperationPhase::Ended), true)]);
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn an_operation_of_ours_told_before_its_id_was_ours_is_told_ended_once_it_shows_to_be_ours() {
    // The stream carried its start before `operate` had its id: told as another's. Its end is
    // ours to tell, and without this one it stayed in flight, its lab busy and starting for good.
    let mut others = OthersTold::since_now(HashSet::new());
    let said =
        told(&mut others, &[(phase(9, OperationPhase::Queued), false), (phase(9, OperationPhase::Started), true), (phase(9, OperationPhase::Ended), true)]);
    assert_eq!(said, ["began 9 Up of cyberctf-web", "ended 9"]);
}

/// The connection the app keeps to its home's service, found dead (the service killed or
/// restarted since: a broken pipe) is made again once, to the service that answers now; the
/// call goes through rather than failing (the attack box "couldn't be added with the lab").
#[tokio::test]
async fn a_connection_to_a_service_gone_since_is_made_again_once() {
    let root = crate::testing::temp_dir("reconnect");
    let home = root.join("isothrum");
    let first = serve(RunnerConfig::new(&home));
    assert_eq!(super::records(&home).await.unwrap(), [], "a fresh home records nothing");
    drop(first);
    // The service is gone, and another serves the home: the kept connection is dead.
    let _again = serve(RunnerConfig::new(&home));
    assert_eq!(super::records(&home).await.unwrap(), [], "connected again, and answered");
    super::POOL.forget(&home).await;
}

/// Regression: every operation this process queued stayed among its own for the life of the
/// process, one id more each time. The last ones are kept, and the newest is always among them.
#[test]
fn the_operations_of_ours_kept_are_the_last_ones_not_every_one() {
    let base = i64::from(rand::random::<u32>()) << 20;
    for id in base..base + i64::try_from(super::OURS_KEPT).unwrap() * 3 {
        super::queued(id);
    }
    let last = base + i64::try_from(super::OURS_KEPT).unwrap() * 3 - 1;
    assert!(super::OURS.lock().unwrap().len() <= super::OURS_KEPT);
    assert!(super::ours(isothrum_client::v1::OperationId(last)), "the newest");
    assert!(!super::ours(isothrum_client::v1::OperationId(base)), "the oldest let go");
}
