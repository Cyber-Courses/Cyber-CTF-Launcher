//! A screen carried by a command: a container box's desktop, whose VNC server listens inside its
//! container only. The command (an `exec` into the container, `attack_box::desktop_command`)
//! starts the desktop when it isn't up and joins its own input and output to that server; the
//! bridge relays the viewer to them as it does to a VNC port. The command lives as long as the
//! relay: the viewer leaving ends it, and it ending closes the viewer.

use std::process::Stdio;
use std::time::Duration;

use isothrum_runner::ShellCommand;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

use super::bridge;

/// How long the command gets to say the VNC server's first bytes: the desktop starts on the
/// first connection, slower on an emulated CPU.
pub(crate) const START_LIMIT: Duration = Duration::from_secs(90);

/// How much of what the command said on its error output is kept, to say why it failed.
const SAID_LIMIT: usize = 2048;

/// Relays the viewer on `socket` (with `pending` bytes already read) to the VNC server `command`
/// carries; one that doesn't start, or says nothing, closes the viewer's connection saying why.
pub(super) async fn relay(mut socket: TcpStream, pending: Vec<u8>, command: &ShellCommand) -> std::io::Result<()> {
    let (mut child, first) = bridge::or_close(&mut socket, started(command, START_LIMIT).await).await?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(std::io::Error::other("the desktop's command has no input or output"));
    };
    // `child` is ended when this returns (`kill_on_drop`).
    bridge::relay_stream(socket, pending, first, output, input).await
}

/// `command` started, and the first bytes it said, within `limit`: else why not, in the player's
/// words, with what the command said on its error output.
async fn started(command: &ShellCommand, limit: Duration) -> std::result::Result<(tokio::process::Child, Vec<u8>), String> {
    #[expect(clippy::disallowed_methods, reason = "the desktop's stream: a process whose input and output are relayed for as long as the screen is open")]
    let mut cmd = tokio::process::Command::new(&command.program);
    cmd.args(&command.args).current_dir(&command.cwd).envs(command.env.iter().map(|(k, v)| (k, v)));
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes up beside the screen.
    let mut child = cmd.spawn().map_err(|e| format!("the attack box's desktop couldn't be reached: {} didn't start: {e}", command.program))?;
    let said = said(child.stderr.take());
    let mut first = vec![0u8; 1024];
    let read = match child.stdout.as_mut() {
        Some(output) => tokio::time::timeout(limit, output.read(&mut first)).await,
        None => Ok(Ok(0)),
    };
    match read {
        Ok(Ok(n)) if n > 0 => {
            first.truncate(n);
            Ok((child, first))
        }
        Ok(_) => {
            let why = tokio::time::timeout(Duration::from_secs(2), said).await.ok().and_then(std::result::Result::ok).unwrap_or_default();
            Err(if why.is_empty() { "the attack box's desktop didn't start".to_owned() } else { format!("the attack box's desktop didn't start: {why}") })
        }
        Err(_) => Err(format!("the attack box's desktop didn't answer within {} s", limit.as_secs())),
    }
}

/// What the command says on its error output, read to its end so the command never waits on it:
/// its last lines ([`SAID_LIMIT`]), on one line.
fn said(errors: Option<tokio::process::ChildStderr>) -> tokio::task::JoinHandle<String> {
    tokio::spawn(async move {
        let Some(mut errors) = errors else { return String::new() };
        let mut kept = Vec::new();
        let mut chunk = [0u8; 1024];
        while let Ok(n) = errors.read(&mut chunk).await {
            if n == 0 {
                break;
            }
            kept.extend(chunk.iter().take(n));
            let over = kept.len().saturating_sub(SAID_LIMIT);
            kept.drain(..over);
        }
        String::from_utf8_lossy(&kept).split_whitespace().collect::<Vec<_>>().join(" ")
    })
}
