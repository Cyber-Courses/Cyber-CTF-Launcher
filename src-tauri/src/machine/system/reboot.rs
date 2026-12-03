//! Restarting Linux from the setup: a group the account joined after its user session started
//! (kvm, for Docker Desktop) applies only to a new session, and a session that lingers outlives
//! signing out, so a restart is the one way that always works. logind lets the user of an
//! active local session restart without sudo (`systemctl reboot`).

use crate::error::Result;

/// Restarts this Linux computer now (`systemctl reboot`). Linux only.
#[cfg_attr(not(target_os = "linux"), allow(clippy::unused_async, reason = "it awaits the restart on Linux"))]
pub async fn machine_reboot() -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        crate::platform::exec::run("systemctl", &["reboot"], None).await.map(drop)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err(crate::error::Error::Invalid("Restarting from Cyber CTF this way is only available on Linux.".into()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use isothrum_runner::fake::{FakeProcesses, Reply};

    use super::*;
    use crate::runtime::providers::testing::{Machine, host};

    fn machine(reply: Reply) -> (Machine, Arc<FakeProcesses>) {
        let tools = Arc::new(FakeProcesses::model(move |_| reply.clone()));
        (Machine::set(Arc::<FakeProcesses>::clone(&tools), host(std::path::Path::new("/nonexistent/cyberctf-test-machine"))), tools)
    }

    fn lines(tools: &FakeProcesses) -> Vec<String> {
        tools.calls().iter().map(|c| std::iter::once(c.program.as_str()).chain(c.args.iter().map(String::as_str)).collect::<Vec<_>>().join(" ")).collect()
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn linux_restarts_through_systemd() {
        let (_machine, tools) = machine(Reply::ok(""));
        machine_reboot().await.unwrap();
        assert_eq!(lines(&tools), ["systemctl reboot"]);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_refused_restart_says_so() {
        let (_machine, _tools) = machine(Reply::fail(1, "Access denied"));
        assert!(machine_reboot().await.is_err());
    }

    #[cfg(not(target_os = "linux"))]
    #[tokio::test]
    async fn restarting_this_way_is_refused_off_linux() {
        let (_machine, tools) = machine(Reply::ok(""));
        assert!(machine_reboot().await.is_err());
        assert_eq!(lines(&tools), [] as [String; 0]);
    }
}
