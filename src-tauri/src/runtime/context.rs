//! What the runtime reaches beyond this computer's own files through, handed down from the entry
//! points (the run service, a command, a window) rather than read from a process-wide setting: the
//! player's app gets [`Context::default`], the real ones; a unit test builds one with fakes
//! (`testing::context`).

use std::sync::Arc;

use super::attack_box::{Pinned, ScriptsSource};
use crate::platform::config::GitHub;
use crate::platform::exec::ToolSet;

/// The runtime's ways out (see the module).
#[derive(Clone)]
pub(crate) struct Context {
    /// Where the attack box's set-up scripts come from.
    pub(crate) scripts: Arc<dyn ScriptsSource>,
    /// Where the labs' files are downloaded from.
    pub(crate) github: GitHub,
    /// The computer the tools run on, and what it has.
    pub(crate) machine: Machine,
}

/// The computer the app's tools run on (docker, vagrant, the cloud CLIs, the setup's installs):
/// this one for the player ([`Machine::this`]); a test's, its tools scripted and its devices under
/// a folder of the test's (`runtime::providers::testing`).
#[derive(Clone)]
pub(crate) struct Machine {
    /// What starts its tools.
    pub(crate) runner: Arc<dyn isothrum_runner::ProcessRunner>,
    /// Its OS, CPU and devices (no package manager: the setup looks it up, `providers::machine_setup`).
    pub(crate) host: isothrum_machine::Host,
    /// Whose tools these are: the machine's own, or a test's (a cache of their answers keys by it).
    pub(crate) tools: ToolSet,
    /// The `PATH` a tool is looked up on by hand (the OVF Tool by its file): this process's for
    /// this machine, a test's none.
    pub(crate) search_path: Option<std::ffi::OsString>,
}

impl Machine {
    /// This computer: its tools run by the app's processes ([`crate::platform::processes`]), its
    /// devices, this process's `PATH`.
    pub(crate) fn this() -> Machine {
        let os = isothrum_runner::this_host();
        // No package manager: detection doesn't read it; the setup's own installs look it up.
        let host = isothrum_machine::Host::new(os, isothrum_runner::this_arch(), None, isothrum_machine::Devices::here(os));
        Machine { runner: crate::platform::processes::system(), host, tools: ToolSet::MACHINES, search_path: std::env::var_os("PATH") }
    }

    /// What isothrum-machine reads this machine with.
    pub(crate) fn context(&self) -> isothrum_machine::Context {
        isothrum_machine::Context::new(Arc::clone(&self.runner), self.host.clone())
    }
}

impl Default for Context {
    /// The player's: the attack box's scripts from its repository at the pinned commit, the labs
    /// from GitHub, this computer.
    fn default() -> Self {
        Context { scripts: Arc::new(Pinned), github: GitHub::default(), machine: Machine::this() }
    }
}

impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context").finish_non_exhaustive()
    }
}
