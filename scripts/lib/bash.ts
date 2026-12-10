// The bash the repository's shell scripts are run with from TypeScript (the checks, their tests).
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";

/** Git for Windows' bash, next to the git on PATH (`<git>/<mingw>/libexec/git-core` is its exec
 *  path, `<git>/bin/bash.exe` its bash); null when there is none. */
function gitBash(): string | null {
  const r = spawnSync("git", ["--exec-path"], { encoding: "utf8" });
  if (r.status !== 0) return null;
  const bash = path.resolve(r.stdout.trim(), "../../../bin/bash.exe");
  return existsSync(bash) ? bash : null;
}

/** `bash`, except on Windows: there the first `bash` on PATH is often WSL's (System32), which runs
 *  a script in a Linux distribution, or fails with none installed ("execvpe(/bin/bash) failed").
 *  Git for Windows' bash is the one the scripts are written for there. */
export const BASH = process.platform === "win32" ? (gitBash() ?? "bash") : "bash";
