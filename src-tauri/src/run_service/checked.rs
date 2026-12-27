//! The checks every caller of the run service makes before it starts an operation (the app's
//! commands, the command line), and the request that imports a lab from a folder.

use std::path::PathBuf;

use super::{AttachPick, OperationId, Request, RunService};
use crate::error::{Error, Result};
use crate::labs;
use crate::platform::AppDirs;
use crate::runtime::paths::lab_dir;
use crate::runtime::placement::Choice;

/// The request that imports and starts the lab in folder `src`, under the id it gets here
/// ([`labs::local_id`]), where the one rule puts it for the player's `choice`: refused for a
/// folder that isn't a lab, and for a place it can't run on.
pub(crate) async fn local_request(on: (&crate::runtime::Context, &AppDirs), src: PathBuf, choice: &Choice) -> Result<Request> {
    let folder = labs::Folder::read(&src)?;
    let placement = folder.place(on, choice).await?;
    Ok(Request::LaunchLocal { lab_id: folder.lab_id, src, runtime: folder.runtime, placement })
}

/// Starts `request` on `service` once it passes the checks every caller of the run service makes
/// (the app's commands, the command line): an operation on an installed lab needs it installed,
/// and a machine name or an image that could reach a command line is refused. The operation's id.
pub(crate) fn start_checked(dirs: &AppDirs, service: &dyn RunService, request: Request) -> Result<OperationId> {
    if !matches!(request, Request::Launch(_) | Request::LaunchLocal { .. }) {
        lab_dir(dirs, request.lab_id())?;
    }
    match &request {
        Request::Provision { machine: Some(m), .. } if !valid_machine_name(m) => return Err(Error::Invalid(format!("invalid machine name `{m}`"))),
        Request::AttachBox { pick: AttachPick { image: Some(image), .. }, .. } => crate::runtime::attack_box::check_image(image)?,
        _ => {}
    }
    service.start(request)
}

/// The longest machine name Isoloom accepts (a DNS label's length).
const MACHINE_NAME_MAX: usize = 64;

/// A machine name as Vagrant and Isoloom spell them: plain characters, dots allowed, not empty.
pub(crate) fn valid_machine_name(m: &str) -> bool {
    !m.is_empty() && m.len() <= MACHINE_NAME_MAX && m.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}
