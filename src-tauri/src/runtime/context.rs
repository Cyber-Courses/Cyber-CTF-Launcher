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
    /// Where a tool is looked up by hand (the OVF Tool by its file).
    pub(crate) search_path: SearchPath,
}

/// Where a [`Machine`]'s tools are looked up by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchPath {
    /// This process's `PATH`, read when asked: on Windows the setup refreshes it from the registry
    /// after an install ([`crate::platform::env_path::refresh`]), so a tool installed since the app
    /// started is found without a restart.
    Process,
    /// Nowhere: a test's machine never finds a tool of the computer running it.
    #[cfg(test)]
    Nowhere,
}

impl SearchPath {
    /// The `PATH` to search now.
    pub(crate) fn read(self) -> Option<std::ffi::OsString> {
        match self {
            SearchPath::Process => std::env::var_os("PATH"),
            #[cfg(test)]
            SearchPath::Nowhere => None,
        }
    }
}

impl Machine {
    /// This computer: its tools run by the app's processes ([`crate::platform::processes`]), its
    /// devices, this process's `PATH` as it is when a tool is looked up.
    pub(crate) fn this() -> Machine {
        let os = isothrum_runner::this_host();
        // No package manager: detection doesn't read it; the setup's own installs look it up.
        let host = isothrum_machine::Host::new(os, isothrum_runner::this_arch(), None, isothrum_machine::Devices::here(os));
        Machine { runner: crate::platform::processes::system(), host, tools: ToolSet::MACHINES, search_path: SearchPath::Process }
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

#[cfg(test)]
mod tests {
    use super::SearchPath;

    #[test]
    fn this_machines_path_is_read_when_asked_and_a_tests_is_none() {
        assert_eq!(SearchPath::Process.read(), std::env::var_os("PATH"));
        assert_eq!(SearchPath::Nowhere.read(), None);
        assert_eq!(super::Machine::this().search_path, SearchPath::Process);
    }
}
