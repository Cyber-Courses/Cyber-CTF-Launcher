//! Restarting Linux from the setup: a group the account joined after its user session started
//! (kvm, for Docker Desktop) applies only to a new session, and a session that lingers outlives
//! signing out, so a restart is the one way that always works. logind lets the user of an
//! active local session restart without sudo (`systemctl reboot`).

use crate::error::Result;

/// Restarts this Linux computer now (`systemctl reboot`). Linux only.
pub async fn machine_reboot(rt: &crate::runtime::Context) -> Result<()> {
    restart(rt).await
}

#[cfg(target_os = "linux")]
async fn restart(rt: &crate::runtime::Context) -> Result<()> {
    crate::platform::exec::run(&*rt.machine.runner, "systemctl", &["reboot"], None).await.map(drop)
}

/// Off Linux, refused at once: nothing to wait for.
#[cfg(not(target_os = "linux"))]
fn restart(_: &crate::runtime::Context) -> std::future::Ready<Result<()>> {
    std::future::ready(Err(crate::error::Error::Invalid("Restarting from Cyber CTF this way is only available on Linux.".into())))
}

#[cfg(test)]
mod tests {
    use isothrum_runner::fake::{FakeProcesses, Reply};

    use super::*;
    use crate::runtime::providers::testing::{Faked, fake};

    fn machine(reply: Reply) -> Faked {
        fake(FakeProcesses::model(move |_| reply.clone()))
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn linux_restarts_through_systemd() {
        let tools = machine(Reply::ok(""));
        machine_reboot(tools.context()).await.unwrap();
        assert_eq!(tools.lines(), ["systemctl reboot"]);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_refused_restart_says_so() {
        let tools = machine(Reply::fail(1, "Access denied"));
        assert!(machine_reboot(tools.context()).await.is_err());
    }

    #[cfg(not(target_os = "linux"))]
    #[tokio::test]
    async fn restarting_this_way_is_refused_off_linux() {
        let tools = machine(Reply::ok(""));
        assert!(machine_reboot(tools.context()).await.is_err());
        assert_eq!(tools.lines(), [] as [String; 0]);
    }
}
