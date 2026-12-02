//! What the runtime reaches beyond this computer's own files through, handed down from the entry
//! points (the run service, a command, a window) rather than read from a process-wide setting: the
//! player's app gets [`Context::default`], the real ones; a unit test builds one with fakes
//! (`testing::context`).

use std::sync::Arc;

use super::attack_box::{Pinned, ScriptsSource};
use crate::platform::config::GitHub;

/// The runtime's ways out (see the module).
#[derive(Clone)]
pub(crate) struct Context {
    /// Where the attack box's set-up scripts come from.
    pub(crate) scripts: Arc<dyn ScriptsSource>,
    /// Where the labs' files are downloaded from.
    pub(crate) github: GitHub,
}

impl Default for Context {
    /// The player's: the attack box's scripts from its repository at the pinned commit, the labs
    /// from GitHub.
    fn default() -> Self {
        Context { scripts: Arc::new(Pinned), github: GitHub::default() }
    }
}

impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context").finish_non_exhaustive()
    }
}
