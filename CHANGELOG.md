# Changelog

All notable changes to Cyber CTF Desktop are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[semantic versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [2.5.2] — 2026-12-27

### Added

- **A lab imported from a folder runs as VMs too, where you choose.** An import always started the
  lab as containers on this computer, so one made of virtual machines, such as GOAD-Light, couldn't
  start. **Import a lab** now reads how the lab runs from its spec and asks where, as for a
  catalogue lab: a hypervisor here, a server or a cloud account. `cyberctf labs install` takes the
  same options as `labs start` (`--provider`, `--host`, …). A place the lab can't run on is
  refused, with the reason, before anything is installed.

### Fixed

- **A VM lab's controller is off again after its checks.** At the end of a VM lab's set-up its
  controller powers itself off. Checking the lab booted it for its checks and left it running,
  holding its memory until the lab stopped. It is now halted again after them, as at the end of the
  set-up; a controller the lab keeps running is left as it is.
- **A refusal says where the lab can't run.** "This lab can't run as Proxmox" now reads "This lab
  can't run on Proxmox", and so for each hypervisor and server.
- **`cyberctf` acts on a lab of VMs as one.** A lab whose spec gives its machines' system once for
  all of them, as GOAD-Light's does, was listed as `DOCKER` by `cyberctf labs list`, and the other
  commands took it for one of containers.
- **GOAD-Light no longer fails on Hyper-V while Windows is still setting itself up.** A Windows
  machine can take more than two minutes to get its address on its first boot, and the start gave
  up on it. It now has 15 minutes. Isoloom 5.1.3.
- **Pausing a lab of VMs on Hyper-V saves them.** The pause could fail and leave the lab running.
  Each VM is now saved as it is and goes on from there when the lab resumes; one already off, such
  as the controller that set the lab up, is left alone. Isothrum 6.2.4.

## [2.5.1] — 2026-12-23

### Fixed

- **A Windows lab isn't offered on Proxmox.** On Proxmox a Windows machine is cloned from a
  Windows template made by hand on the node, which Cyber CTF doesn't make yet, so a start such as
  GOAD-Light's stopped on the missing template. The picker now greys Proxmox out for a lab with
  Windows machines and says why, and a start there (from the app or `cyberctf labs start`) is
  refused before anything is created. ESXi, the hypervisors here and the cloud accounts still run it.
- **The app and `cyberctf` share one runner service.** Each started its own executable as the
  service, which Isothrum took for two builds, so a `cyberctf labs start` replaced the app's
  service, and while it was busy the app couldn't reach the runner. Both now start the command
  line's executable: whichever starts first serves the other, as Docker Desktop and the `docker`
  command share one engine.
- **GOAD-Light's start on libvirt ends ready.** At the end of its set-up the lab's controller
  powers itself off, and libvirt calls it `inaccessible` for a moment as it goes down: the start
  was marked failed, though the lab was ready a moment later. A start now waits up to a minute for
  a machine still between two states. Isothrum 6.2.3.
- **A lab whose set-up prints a lot no longer freezes on Windows.** After some 500 lines of a
  tool's output the run stopped reading it, and the tool blocked: GOAD-Light's set-up stopped
  partway. Isothrum 6.2.3.

## [2.5.0] — 2026-12-20

### Added

- **A catalogue lab's start estimate.** A catalogue lab now shows its author's estimate, "≈ 18 min
  to start", until it has started once on this computer: Cyber CTF serves the `launch_minutes`
  the lab declares.

## [2.4.0] — 2026-12-19

### Added

- **How long a lab takes to start**, on its page beside its level and category: "Last start:
  17 min", how long its last start on this computer took at the kind of place it starts again
  (here as containers or VMs, a server or a cloud account), else its author's estimate, "≈ 18 min
  to start". A start that fails or is cancelled keeps the last good time. An imported lab's
  `.ctf/metadata.json` gives the estimate as `launch_minutes` (1 to 600); catalogue labs show it
  once Cyber CTF serves it.

### Changed

- **Links and mail point at cyberctf.com.** The website moved to www.cyberctf.com (cyberctf.org
  redirects there): the sign-in page and its "You're signed in" tab, the app's homepage, the store
  listings, the support pages and the issue template link there. Send to support, the code of
  conduct and the security policy use contact@cyberctf.com. Pages served from cyberctf.org are
  still accepted, for a tab left open from before the move.
- **On libvirt, a lab's VMs boot at once**, each after the ones it depends on, instead of one
  after the other. GOAD-Light's three Windows Server VMs are up in about 2½ minutes instead of
  about 12. Every other provider still boots them one at a time.

### Fixed

- **A Vagrant lab no longer hangs while its controller installs its packages.** The controller
  (Alpine) downloaded from a mirror that could stall mid-download, leaving the start waiting with
  no end; it now uses Alpine's CDN, with a timeout and three tries.

### Dependencies

- Isoloom 5.1.1.

## [2.3.0] — 2026-12-18

### Changed

- **Container labs start as Docker Compose itself starts them.** A lab no longer brings two
  helper containers of its own (`isoloom-probe` and `isoloom-jobs-done`, which Docker Desktop
  listed beside the lab's machines): a machine is checked with its own tools, and a lab's set-up
  steps run once its machines are up, waited for by Compose. A set-up step that fails says which
  one, and with what code. Docker Compose 2.20 or later is needed (Docker Desktop has shipped it
  since 2023).

### Fixed

- **A lab whose set-up takes more than an hour finishes starting.** A start was stopped at one
  hour, even while its set-up was still going (GOAD-Light's Active Directory forest takes about
  75 minutes). It is now stopped only when it has made no progress for an hour, and in any case
  after six. Isothrum 6.2.1.
- **Windows VMs made for SPICE start on libvirt.** libvirt refused to create a VM whose box adds
  a SPICE channel beside the VNC console the launcher opens, so the lab never started. Isoloom
  5.0.2.
- **The attack box's desktop opens on the first try.** Opening its screen sometimes showed
  "Unable to contact settings server" and needed a few tries: the desktop's session bus ended as
  soon as it started, and two screens opened at once could each start a desktop. The desktop now
  starts once, on a session bus that lasts as long as it does.

### Dependencies

- Isoloom 5.0.2 and Isothrum 6.2.1.
- Rust and npm minor and patch updates, windows-sys 0.101, and CI's actions.

## [2.2.0] — 2026-12-13

### Added

- **Container labs on a cloud's container service.** A container lab whose machines are
  published images can run in a cloud account on its container service instead of on a cloud
  instance: AWS ECS (Fargate), Azure Container Apps or Google Cloud Run. Start lab's "How should
  it run?" step offers it as **Container service** beside One VM and One VM per machine. On AWS
  its checks and shells go through ECS Exec, which needs the AWS CLI's Session Manager plugin: the
  AWS account's setup now offers it as an optional tool, and installs it. A Cloud Run page asks
  for your Google identity. The CLI takes it as
  `cyberctf labs start <lab> --host <account> --container-service`.

- **A Beta badge** on what is still being tested widely: cloud accounts, ESXi servers and
  Parallels. It shows in the server setup, the servers list, the Machine page's providers and
  Start lab's "Where should it run?" step.

- **The AWS CLI's Session Manager plugin** is a tool the setup knows (`session-manager-plugin`),
  for Isothrum's ECS Exec: installed with winget on Windows and AWS's signed package on macOS,
  removed from Settings like the others. On Linux AWS ships it outside any repository, so the
  setup says to install it from AWS's page.
- **A Proxmox VE node without the memory for a lab's VMs** is said as such before anything is
  made: the node, the VMs, what they need and what it has free.

### Fixed

- **A lab in a Google Cloud account runs in the account's labs project.** The project wasn't
  handed to the lab's module, which then made a project of its own and failed for want of a
  billing account. A Cloud Run lab's link now opens its page too.

- **A Fix arriving during an install keeps it.** The setup window's guided steps and Add a
  provider share one setup flow: switching between them while an install runs keeps its log, its
  hold on the steps and its failures, and no second install can start beside it.
- **The container test's image is downloaded once.** It is fetched ahead of the test on the engine
  the test runs on, not on the current one when Add a provider tests another.
- **Restart computer works again after a restart was called off.** A restart scheduled then
  aborted no longer leaves later asks doing nothing until the app restarts; WSL is marked as
  restarted for even when it joins a restart asked for Hyper-V; a second ask while the first is
  still asking hears whether it failed.
- **A cancelled removal reads as one.** A removal step spelled otherwise than `uninstall` no
  longer says "The installation was cancelled".
- **Test results stay current.** The Machine page follows a test recorded in the setup window,
  and a server's VM test keeps its result when its view is left before it ends.
- **Signing in reaches every view.** A sign-in started from a lab page, the Account screen or the
  Settings window now updates the whole window and the other windows, once.
- **Settings rows follow changes made elsewhere.** The hypervisor, attack box and launch rows read
  the setting live instead of the value they opened with.
- **The lab page keeps what it was doing.** A lab started after signing in asks where to run once
  per sign-in (not each time its Start button comes back), starts nothing once another lab is
  open, keeps its deployment panel and its log when the start finishes, and stays open when the
  catalogue can't be read again after a sign-in or sign-out. The Cloud screen reads the catalogue
  for the current sign-in.
- **Keyboard and dialogs.** No app shortcut works behind the onboarding; the arrow keys no longer
  move the focus into a radio group's Custom field; Tab comes back into an open dialog once the
  focus fell to the page; each dialog's labels name its own title.
- **The screen window says why its tunnel closed.** The viewer's own message no longer replaces it.
- **Jump back in waits for a start under way.** A lab another window was starting, or one still
  starting after a reload, offered Resume on the Overview: a second, colliding start. Its button
  now waits, as the lab's row does.

## [2.1.0] — 2026-12-13

### Added

- **XCP-ng hosts as servers.** Servers → Add a server → XCP-ng: the host's address and root's
  password, its certificate and SSH host keys confirmed once, then the storage repository and the
  uplink network labs use (Local storage and Pool-wide network 0 when left empty). Test connection
  signs in and checks both, and the host's row shows its CPUs and memory. Labs run there through
  Isoloom's XCP-ng target, Terraform checking the host against the confirmed certificate only.
  XCP-ng has no VM test yet: its setup ends on the connection test.

- **Container labs run on servers.** A container lab Isoloom builds for Proxmox or ESXi can be
  started on that server, as one VM per machine, like a VM lab. The default server still takes a
  container lab only when it is sent there.

- **The attack box on Proxmox and ESXi.** A lab on a Proxmox or ESXi server gets its Kali attack
  box there, as a VM beside the lab's machines; Stop stops only the box.

- **An ESXi VM's screen opens in the launcher.** The Screen button shows it through the host's
  web console, after the host's self-signed certificate is confirmed once in Servers. A VM's shell
  signs in with the host's password.

- **The attack box has its own Settings tab**: Settings → Attack box holds its shared folder,
  starting it with each lab, its size, its shell, a container box's image and a VM box's
  desktop. Settings → Labs keeps how labs start: launch choices, lab ports and the hypervisor.

- **Size the attack box yourself**: Settings → Attack box → Attack box size sets its CPUs, its memory
  and, for an attack VM, its disk. A field left empty keeps the box's own size (a VM's 40 GB disk,
  the desktop's 4 GB of memory and 2 CPUs). It applies to boxes added from then on: take the box
  out of a lab and add it again to resize it.

- **A System theme**: Settings → Appearance → Theme → System follows your computer's light or
  dark mode, and switches with it.

- **A tutorial: your first lab.** The onboarding's last step, Overview and Labs offer a guided
  first lab, which ships in the launcher and needs no account: one small web server, run in Docker. A
  tour lights each step in turn: the lab's row in Labs, its Start, its network, the attack box
  and its shell, the objective where the flag is pasted, how it was deployed, and how a lab ends
  (Pause or Delete). The lab always gets the Cyber CTF attack box, whatever image Settings
  names, so the tour's command works. What matters in each step's text is in bold. It can be
  skipped at any step. Settings → About →
  Tutorial offers it again.

- **The attack box's shell can open in your own terminal**: Settings → Labs → Attack box shell →
  In your terminal. Open attacker shell then opens the system's terminal app instead of the
  launcher's shell window, which stays the default.
- **Intel Macs set up through MacPorts.** Homebrew no longer supports Intel Macs, so the setup's
  package manager step there points to MacPorts' installer (after Apple's Command Line Tools)
  instead of Homebrew's install line, and installs go through MacPorts once it is found. Apple
  silicon keeps Homebrew.

- **A container attack box can have a desktop**: Settings → Labs → Attack box image → Cyber CTF
  Desktop. The box then has a Screen button on the lab page, showing an XFCE desktop as `player`.
  The desktop starts when its screen is first opened and listens inside the container only: no
  port of it is published. For labs run on this computer. The entry appears once this launcher
  pins the desktop build of the attack image.

- **The network diagram can be turned off**: Settings → Appearance → Network diagram. Lab pages
  then leave it out. A lab can also keep its own diagram hidden, when finding the machines is part
  of the exercise; that needs the catalogue to say so.

- **The hypervisor for VM labs can be asked at each start**: Settings → Labs → Hypervisor for VM
  labs → Ask each time. A VM lab's start on this machine then asks which ready hypervisor to run
  on; "Use this for every VM lab" in that question saves the pick and stops the asking.

- **The setup checks macOS's Command Line Tools**: when Homebrew finds them too old to install
  with, the Package manager step says so and where to update them (System Settings > General >
  Software Update, with a button that opens it), and the Machine page's details list them as out
  of date. Before, nothing said so until an install failed on it, steps later.

- **Vagrant on Linux on Arm**: HashiCorp ships no Vagrant there, so the setup builds it from
  HashiCorp's source (Isothrum 6), and its step says so before the minute or two it takes, instead
  of an empty line.

### Changed

- **"Active now", not "Running now".** The lab list on Overview, Labs, Machine and Cloud holds
  every lab with something underway, starting and stopping included, so its heading says "Active
  now", and Overview counts the labs active on this machine. Each row still says its own state.

- **Both server setups end on a Test VM step.** Proxmox and ESXi alike: once the connection test
  passes, Continue runs a test VM (Finish without it skips it). Run again starts a new run; Done
  shows once the test has ended, and Close leaves a running test going.

- **ESXi's OVF Tool has its own setup step.** The tools step installs Vagrant and its ESXi plugin;
  the next step finds VMware's OVF Tool or says how to get it (with Workstation or Fusion, or the
  standalone download), and checks again by itself until it is there.

- **A lab running on a server or in a cloud is listed among the sidebar's running labs**, and its
  entry follows its status once read.

- **Lab rows keep the lab first.** A running lab's row in Overview and Labs offers Pause or Shut
  down; Delete is a quiet icon beside it, asked first. A lab being started is listed under
  Running now, not under All labs.

- **A start can be cancelled from the lab's header** (asked first).

- **The network diagram goes above the side rail from 1024 px wide** (was 1536 px), so a wide lab
  is drawn at a readable size instead of half size beside the rail.

- **Where it runs marks where a start is heading** ("starting here"), and a lab started on a
  server or in a cloud account no longer says it was built for another CPU.

- **Servers and Cloud match the Machine page**: the default host is marked "Default" with "Use
  by default" on the others, and a cloud account's Edit and Remove are in its ⋯ menu, as a
  server's. The Cloud page has one way to connect a provider at a time: the providers not
  connected yet, then Other provider…, under the accounts.

- **Plainer words**: the Labs table says Container, VM or Cloud, not `docker` or `vm`; Account says
  this machine runs containers and VMs; a ready hypervisor no longer names its Vagrant add-on,
  and one alone is shown as such, not as a list to pick from. The Shared folder and Attack VM
  desktop texts are shorter. "Ask again" shows only when there is something to forget.

- **A key under the lab list** says what each status dot means.

- **The diagram's sideways scrollbar is a slim rounded thumb**, and Where it runs lists what a lab
  needs (vCPU, RAM, disk) in three columns instead of a line that wrapped.

- **Details**: published ports show their full address (`127.0.0.1:8080`), and "Runs on" no
  longer breaks inside the engine's name. Breadcrumbs no longer start with "This machine".

- **A running lab's Deployment card is left out once the launcher has restarted.** How the lab
  was deployed is kept while the launcher runs; after a restart the card was there with nothing
  in it. A start, a stop or a failure brings it back.
- **Container picked while the engine is stopped starts the engine first**, then the lab, once
  it answers. Before, "Where should it run?" started the lab at once, which failed on
  `docker info`. The engine's progress, or why it failed, shows under the header.
- **An interrupted lab shows its network diagram**: what the interrupted start left behind,
  under a note to re-run its setup or clean it up. Before, the page showed only that note until
  the clean-up started.
- **A stopped container engine has a Start button** on the Machine page, in place of Fix: it
  starts the engine from its row, which then says how the start goes.
- **Docker Desktop's sign-in is said to be skippable.** After its agreement, Docker Desktop asks
  for a Docker account, which labs don't need: the install's notes, the engine step and a start
  of Docker Desktop now say to click Skip at the top right of its window.
- **The setup comes back to the front once Docker runs.** After an install the player is in the
  engine's own windows (Docker Desktop's agreement and sign-in); when the engine starts running,
  the onboarding or machine setup window comes forward again (on macOS the Dock icon also asks for
  attention, where macOS keeps another app in front). The windows may now take focus and ask for
  attention, which the main window's bring-to-front already relied on.
- **The setup's Attack machine step is lighter.** Its intro is one sentence; "Start it with each
  lab" and "Shared folder" sit side by side, the shared folder in one line with where it works in
  its tooltip; the Exegol cards say their editions in a few words; macOS's Terminal note joins the
  small print at the bottom.
- **The VM test waits when Vagrant's box server turns it away.** A box download refused with too
  many requests (HTTP 429) is tried again after 30 s, then 60 s. If the server still refuses, the
  step says the server is busy, that nothing is wrong on this computer, and to retry in a few
  minutes, instead of showing Vagrant's error.
- **The onboarding reads lighter.** Each step has one name, the same in the progress line and over
  the step (Attack box, Vagrant, Container test, VM test). The Engine setup, Virtual machines,
  Hyper-V, Vagrant and VM test intros are one sentence or two, and macOS's heads-ups (local network,
  installer windows) are small print under the step instead of more intro. Welcome no longer says
  twice that a lab can be launched from the website; signing in says it.

- **A step that fails with a tool's output says so plainly.** Vagrant's or Docker's error is
  folded under Details, behind one sentence; Cyber CTF's own reasons still show as they are.

- **After a failed test, the button says Skip the container test (or the VM test)**, not Continue.

- **In Light, the attack box's shell reads on its light background.** Its colours were a dark
  terminal's: cyan, yellow, white and dimmed text came out near white. It now has a palette for
  Light, keeps any text readable whatever colour a program asks for, and follows a change of
  appearance while it is open.
- **In Light, the main button is a light-mode button**: a deep emerald with white text and a
  short shadow, where it kept the dark modes' glossy fill and glow.
- **Settings → Labs is three cards**: Labs (what holds for every lab), Containers (lab ports, the
  attack box image) and Virtual machines (the hypervisor, the attack VM's desktop), each with its
  own "Saved" mark. They were one long list, container and VM settings mixed.
- **A dragged machine's link stays on its network's line**: its horizontal run keeps the level the
  other machines' links run on, where it was redrawn halfway down to the machine.
- **The network diagram's scrollbar is a softer grey**: in Light it read as a black bar.
- **A machine's screen window opens a step off the last one**, not exactly over it: two screens
  still loading looked like one that had started over.
- **A lab with a single objective shows it as the card itself**: "Objective", the question, the
  answer and its help, without a row to fold, a "0/1 required" count or a progress bar.
- **One Screen button whatever shows the screen.** A VM whose screen only its hypervisor's app
  shows (Hyper-V's VMConnect) gets the same Screen button as the others, which opens it there;
  "Open in …" stays beside the Screen where both show it. In the Screens card and on the attack
  box card.
- **A network's frame follows its machines in the diagram**: drag a machine and its network's
  frame grows to keep it inside. With several networks, a frame stops before it would cover
  another network or a machine that isn't on it. A machine can go as far as the card shows, and
  the drawing is fitted again once it is dropped; a click no longer changes what is drawn on top.
- **A machine's card no longer shows a dot on its bottom edge**: few links leave from there, and
  it read as a loose end.
- **A published port's link starts from the middle of its dot** and is drawn over its card, its
  label always over the line.
- **The Overview lists labs that are starting in a "Starting now" card**, one row per lab as
  Running now has them ("In progress" when an operation isn't a start).
- **Adding a hypervisor has a step for Vagrant**, as the first setup does: the hypervisor's
  install and its log on one step, Vagrant and its add-on with theirs on the next.
- **Adding a provider that comes from its vendor's site shows one card**, not a card inside a
  card.
- **A lab's address in Details stays on one line:** its Open button goes under it when the card
  is too narrow for both, instead of the address breaking in two.
- **The attack VM desktop setting says when it applies:** to a box added from then on; one already
  in a lab keeps how it was made until it is removed and added again.
- **The labs list no longer repeats "Start your container engine" on each row** while the engine
  is only stopped: the header says it, and a lab's page offers to start it. A row says what a lab
  needs only for what's missing (no engine installed, no permission, no hypervisor).
- **A VM that opens in its hypervisor's app shows just its button** in the Screens card ("Open in
  Hyper-V"), without a note on why there is no screen in the app.
- **The sign-in step of the first setup says what an account is for**: the catalogue, your
  progress on any computer, and launches from the website. Signed in, it shows the account in use.
- **What an install will ask is shown before it starts**, one line per thing with its icon. On
  macOS it says the password window is titled "osascript": Apple's own tool, which the launcher
  uses to run the install as administrator.
- **The machine's self-tests draw what they start**: the test machines and their network, as a
  lab's page does, each machine's state following the test.
- **A lab's web services open in the browser from its page**, with a button beside each address.
- **A running lab's deployment steps are folded away**, behind "Show how it was deployed".
- **Guided mode is one path**: the steps in order, one open at a time, each with its own hints,
  ending at the flag with the challenge's hints.
- **A lab's only challenge is simply shown**, with no arrow to fold it.
- **A running lab's page leads with what to do.** The brief and the objectives come right after
  the diagram, the deployment after them. The attack box's card opens with its shell button, and
  says what the box is only until it runs. A lab's web services open from the Details card, each
  with its own Open button, not from the header or the list's row, and the diagram's published
  ports read `localhost:3200`.
- **A lab ends two ways: Pause or Delete.** The header offers Pause (Shut down only where a lab
  can't be paused) and Delete, which was "Stop & remove". Delete takes the lab's machines, then
  its files on this computer, after one question: the "On this computer" card and its Remove lab
  button are gone. A lab that isn't up has no Delete: the app's copy of it is the app's business.
  An imported lab keeps one, the way to take it out of the app, and its page closes once deleted.
- **The attack box's shell window and a machine's screen window have the system's title bar
  height**, their titles in the app's own font.
- **Leftover files are collected.** A copy of a lab that couldn't be deleted when it was removed
  or updated (a file in it open in another program), an install that never finished and the
  offline source of a lab no longer here are deleted when the app starts and every five minutes
  after, not only at the next removal of the same lab. An installed lab is never touched.
- **A brief that opens with a heading no longer starts with a gap.**

### Fixed

- **A lab no longer reads "Running" in the sidebar and "Not started" on its page.** When a lab's
  status couldn't be read (Docker down, the runner service unreachable), the sidebar guessed it
  ran and the page guessed it didn't. Every screen now goes by one rule: with Docker down, the
  lab's containers aren't running; when nothing else says, the lab reads "Status unknown", with no
  Start that could collide with it, until a read succeeds. The sidebar's entry follows when it
  does: it no longer stays on "status unknown" beside a page that says "Running".

- **Starting Docker Desktop on Linux gives up after its 3 minutes.** The wait for its engine
  asked it 90 times, 2 s apart, without counting how long each ask took: with an engine that
  never came up, each Docker CLI call ran out of its own time and the wait said to be 3 minutes
  could last over an hour. It now ends at its time, an ask still running then cut short.

- **No more macOS warning that Cyber CTF needs an update once VMware Fusion is installed.** On a
  Mac with Apple silicon, every machine check ran the OVF Tool inside VMware Fusion, which is built
  for Intel Macs, and macOS warned that Cyber CTF holds a component its next major release won't
  open. Only the ESXi setup's tools step checks the OVF Tool now.

- **Light theme contrast**: the diagram's port tabs, the Servers default mark and the
  "Starting…" button were under the 4.5:1 minimum.

- **Cancelling a start no longer said "Couldn't start"**, nor cut the stop short.

- **Signing in to AWS works on a computer where the AWS CLI was just installed.** `aws login`
  asks for a region when none is configured, and failed in the cloud setup, which gives it no
  terminal to answer on. The setup now passes it the region chosen in the form.

- **A container lab's network shows the range its machines are in.** The diagram labelled a
  network with the range its spec declares (`10.77.0.0/24`) while the lab's containers sat in
  the Docker range the launcher gave it (`10.79.0.x`).

- **"Install Terraform failed" on a Mac with old Command Line Tools says what to do**: update
  them in Software Update, then install again. It ended on "`brew` exited with exit status: 1"
  under Homebrew's own advice to delete them with `sudo`.
- **Open in Hyper-V (or another hypervisor's app) says it is opening.** The VM is read first and
  the app given a moment to fail, seconds on Hyper-V, with nothing on screen: the button now
  shows "Opening in Hyper-V…" until the window is handed over, and can't be clicked twice.
- **The attack box card follows the lab's own add of the box.** Back on the page of a lab whose
  launch was adding its box, the card said "starts with the lab", and called a Hyper-V lab's Kali
  VM a container: it now shows the box being added, as what the lab runs as.
- **No attacker shell before the lab's start is done.** A container lab's box runs before the
  lab's start ends, and its card offered the shell while the page still said "Starting".
- **A headless Kali VM attack box no longer offers Open screen.** Its screen was only a text
  login prompt; its card now offers the attacker shell alone. A Kali VM with the desktop keeps
  its screen. A headless box added before this version keeps the button until it is added again.
- **The labs' states keep being told after an internal error.** The loops that follow the
  labs' statuses, the runner service and the website agent each ended for good on one such
  error, leaving the pages stale until a restart; they now go on, as the auto-stop already did.
- **A removed imported lab can't come back in the list**, nor a newly imported one be missing:
  the list is read afresh after a removal or an import, never from a read started before it.
- **A lab whose attack box starts with it shows the box's step at once.** Once its machines were
  up, a launch read the run twice more (where it is reachable, for the website alone, and whether
  the box was in), a minute and more each on Hyper-V, before the box's step showed: the page said
  "Starting" under green steps. The box's step now follows the lab's own steps right away.
- **A declined Hyper-V port relay prompt** reads as Hyper-V's elevation refused, with what to do,
  instead of Vagrant's output.
- **A lab's page no longer jumps back to its top.** Opening guided mode, answering or revealing a
  hint moved the keyboard focus back to the page's title, which scrolled the page up and took the
  focus from the field being typed in.
- **Screens no longer shift sideways** between one that scrolls and one that doesn't: the
  scrollbar's place is kept on both sides.
- **Linux: Start Docker Desktop starts it.** The button answered "can't start docker-desktop
  here": Docker Desktop is now started as its user's service, Docker pointed at it and its engine
  waited for. An account that can't use `/dev/kvm` is told the command that joins the `kvm` group
  instead, and the engine step shows that command under Docker Desktop, as it does Docker
  Engine's. An engine that can't be started is named ("Podman"), not given by its id.
- **A lab with a privileged machine starts before it is installed.** CI/CD Goat stopped at
  Preparing with "refused unless whoever runs it allows `privileged`": a lab not yet installed was
  read without the permissions an installed one gets.
- **The quit prompt belongs to the main window.** Closing any other window asked whether to quit,
  and closing twice turned the prompt off for the rest of the session. An app finishing in the
  background stays open once its window is shown again, the Dock icon brings the window back on
  macOS, and a second launch shows a hidden or minimised window.
- **Auto-stop removes the lab's attack box with it.** The attack box stayed set up after the lab
  was destroyed, so the next start added a machine nobody asked for. Auto-stop also looked for the
  lab's folder in the wrong place.
- **An install that fails part-way is still recorded**, so Cleanup offers to remove what it added.
- **A lab's network diagram no longer blinks** each time a machine changes state.
- **A typed answer is no longer wiped** when the lab's progress finishes loading.
- **Removing a lab no longer closes another lab's page** opened meanwhile.
- **Stop cuts a launch short.** A Stop asked while the lab was still launching (its download, a
  cloud lab being created, an image pulled) waited for the whole launch, then tore it down. The
  launch now ends at its next step, and what it began in the runner is cancelled.
- **A Stop no longer reports success for a server or cloud lab whose files were deleted.** Its
  module is generated again and destroyed. When that can't be done (the lab's own files are gone
  too), the Stop fails and says where to remove the lab's VMs or resources by hand.
- **A second launch refused while the lab was busy kept the first launch's values.** It had
  replaced the token and flags the running lab was started with, so its later operations (the
  attack box, a resume, provisioning) ran with values it wasn't launched with.
- **Closing a screen window ends its console.** The viewer kept a live connection to the
  machine's screen after its window closed or its lab stopped.
- **The attack box's shell finds tools installed since the app started**, as labs do: it no
  longer needs a restart after Docker or Vagrant is installed into a new folder. So do a VM's
  native screen and Remote Desktop clients. A shell whose window closed while it opened, or whose
  terminal couldn't be set up, is ended rather than left running.

## [2.0.1] — 2026-12-02

### Fixed

- **Windows: a winget that is there is no longer offered as missing.** winget's first answer in a
  session can take longer than the machine check waits (Windows starts its App Installer), and
  the setup then showed "Get" for a winget already installed. One that started but didn't answer
  in time now counts as installed.
- **Windows: WSL 2 without the Virtual Machine Platform is reported as missing it**, as Docker
  Desktop does, instead of "WSL 2 is on. Restart Windows" when another restart was pending.
- **Starting a stopped attack box starts it, rather than adding a second one.** Start on a box the
  lab had stopped added another box at the next address down with a new password, or, in a lab
  with an access machine, a second `attackbox` that kept the access machine hidden after Stop. The
  box in the lab is now started where it is, and Stop takes it out.
- **A lab on a server or in a cloud account keeps its launch's values.** Adding the attack box,
  setting a machine up again or stopping a lab on Proxmox, ESXi or a cloud account ran with the
  lab's default flags and token instead of the launch's, which could rewrite the player's flags or
  fail on an input with no default. They are kept for every run, as for one on this computer.
- **An auto-stop that can't use a cloud account says so.** A cloud lab past its stop time whose
  account couldn't be read (a locked keychain, an account removed) was only logged, and billed on
  unnoticed; it is now reported as the lab's auto-stop failure. A lab a sweep skipped (another
  operation on it) keeps its last failure on its page instead of losing it.
- **Quitting doesn't wait on the command line's lab operations.** While `cyberctf` started or
  stopped a lab, quitting the app said a lab operation was still running, and finishing in the
  background waited up to an hour for an operation the app can't cut off.
- **Importing another folder's lab of the same name no longer replaces the first.** Two folders
  whose labs have the same name got the same id, and importing the second threw the first lab's
  copy and records away without a word. The import is now refused, saying which folder the lab
  installed here came from: remove that lab first, or rename this one in its `isoloom.yml`.
- **A failed import leaves no staging folder behind** in the app's labs folder.
- **`cyberctf --verbose` redacts its log**, as the app's log file does: an attack box's password,
  a launch's flag or a token in a failing tool's command line no longer reach the terminal.
- **`cyberctf` no longer crashes on an argument that isn't UTF-8**, such as a lab folder's path.
- **One unreadable entry no longer wipes a remembered list.** A last place, self-test or server
  test this version can't read (one a newer version wrote) emptied the whole list at the next
  change; it is now left out, and kept for a version that reads it.
- **Listing a Proxmox server's placement uses its saved password only on that server.** After its
  address was edited in the form, the saved password or token was sent to the new address; the
  form now asks for it.
- **A locked keychain no longer signs you out as "session expired".** A session renewed while the
  keychain couldn't save it (a GNOME keyring that locked) was dropped at the next read the keychain
  refused; once unlocked, the launcher signed in with the old session, which the sign-in service
  refuses. The renewed session is now kept until the keychain takes it.
- **The app and `cyberctf` renewing the session at the same moment no longer sign each other
  out.** After the computer slept, both renewed the same session; the sign-in service refused the
  second, which then deleted the session the first had just saved. The second now uses it.
- **On Windows, a long session is never read half-saved.** A session too long for one credential
  is kept in several; one read while it was being renewed, or after a save that failed midway,
  mixed the old and the new and showed you as signed out. Each save now writes entries of its own,
  and the session read is always a whole one.
- **Renewing the session and signing out no longer make some 30 needless keychain requests**, on
  every system.
- **A session the website refuses is renewed at once.** With the computer's clock behind, or a
  session revoked on the website, every request (the catalogue, your progress, launches from the
  website) failed for up to an hour; the launcher now renews the session and asks again.
- **Signing in through the browser survives a dropped connection.** One connection the system
  failed to hand over ended the sign-in while the browser was still on the sign-in page.
- **The website's check that a lab runs on this computer is read whole.** A request the network
  delivered in two parts was refused, and the website couldn't open the lab's local address.
- **Restart computer does something during the first setup.** On Windows, the button that
  finishes turning WSL 2 on did nothing at all during the first-run setup: its confirmation had no
  dialog to show in, so it was a no at once. Every confirmation asked there was silently a no too.
- **Docker installed from the app is found without a restart.** After Docker Desktop was installed
  from the Machine page, every lab failed with "`docker` is not installed or not on PATH" (the
  runner service kept the PATH it started with), and the guided setup offered "Use Docker Desktop"
  for the engine already in use (the app's own PATH was set at startup). Each tool the app or the
  runner service starts now has the tool folders that exist at that moment on its PATH.
- **The Kali attack box has root again.** With `kalilinux/kali-rolling` as the attack box, `sudo`
  was missing and root's password locked; root now takes the player's password (`su -`) and sudo
  is installed where the image lacks it.
- **An error status from the account API is an error.** A non-success HTTP status whose JSON body
  had no GraphQL errors read as an empty answer; it is now said as the error it is.
- **The self-test shows every step it runs.** A step a run reported outside the test's plan was
  dropped from the checklist; it now shows after the planned ones.
- **A lab brief's tables render.** A Markdown table in a brief showed as one line of pipes.
- **Vagrant installed by the setup is found at once on a Mac.** On a Mac with Apple silicon,
  `/usr/local/bin` doesn't exist until Vagrant's installer makes it, so the check right after the
  install still said Vagrant was missing and its plugin couldn't be installed until a restart.
  Isothrum 3.0.2 looks there before the folder exists.
- **An install button says where it is.** After Installing…, it reads Checking… while the
  machine is checked again, and Check again if the check still misses what was installed.
- **Sign-in ends on cyberctf.org.** The browser tab goes on to the website's "You're signed in"
  page instead of staying on the 127.0.0.1 address.
- **A VM self-test's box download shows a clean progress line**, without stray `ESC[K` or a 0 B/s
  rate.
- **A running lab's step in the sidebar changes at most once a second.**
- **A setting too wide to sit beside its text wraps below it.**
- **Quitting while a lab operation runs ends as soon as it does**, instead of checking every 2 s.
- **The command line keeps its own output out of the tools it starts**, and refuses an unknown tool
  or a plugin's removal before asking anything.

### Changed

- **The brief comes before the objectives on a lab's page, and a lab without one has no Brief
  panel.**
- **The restart after turning on WSL 2 or Hyper-V says it restarts the computer** (Restart
  computer), not Windows or WSL.
- **The attack box added with a lab is a step of its own** in the lab's start.

## [2.0.0] — 2026-11-23

### Added

- **A command line, `cyberctf`.** The labs (list, show, status, install, start, stop, park,
  resume, remove, logs), the attack box, the machine check and the whole guided setup (its plan
  with `--dry-run`, then each step run and reported), the tools, the servers, the cloud CLIs, the
  account and the storage, without the app's window and through the same code as the app. It runs
  with no display (a server, a fresh VM, CI) and beside the open app; `--json` gives one versioned
  JSON object a line, and its exit codes tell a failure (1) from a usage error (2) and from
  something to put right first (3). See docs/players/cli.md.
- **Save diagnostics.** Settings > About saves one file to attach to a bug report: the version,
  the OS, the machine check, the installed labs, the lab operations the runner service journals
  and the end of the app's and the runner service's logs, with tokens, passwords, keys, flags,
  launch values and e-mail addresses removed and the home folder written `~`. **Send to support** saves it and opens a mail to support to attach it to.

- **A VM lab runs on UTM again, one VM per machine.** Isoloom's `vagrant` target has a UTM
  provider again: each lab network is an isolated vmnet network its VMs are attached to (the Mac
  and the other networks don't see it), each machine boots a UTM box (Debian 12 and Ubuntu 24.04
  are built in). The start opens UTM and waits for it to answer before Vagrant drives it, and
  says when macOS doesn't let Cyber CTF control UTM. A lab whose machines have no UTM box
  (Windows, other Linux) is refused on UTM with Isoloom's reason, in the picker and at the start.
  Needs UTM 4.6.5 or later from GitHub or Homebrew (the App Store build has no vmnet) and
  vagrant_utm 0.2.0 or later, which the guided setup installs.
- **An .rpm for Fedora and RHEL.** The AppImage needs libfuse2, which a bare Fedora lacks; the
  release now ships `.rpm` packages beside the `.deb` (#322).

### Changed

- **Updates are signed with a new key.** The old updater key is gone, so a 1.x install can't
  update itself to 2.0.0: download 2.0.0 once from the releases page, and later versions update
  themselves again.
- **A Mac's apps install with nothing left to drag.** Docker Desktop, Vagrant, VirtualBox and UTM
  install from their vendor's disk image or package as an administrator (Isothrum's
  `Note::InstallingFromVendor`); the step says so, and Docker Desktop's says it accepts the Docker
  Subscription Service Agreement for the player, with its link.

- **The launcher keeps its own state in one place.** The player's settings (the attack box's
  image, auto-start and desktop, the hypervisor, the Docker engine, how labs take ports, a
  dual-form lab's form, the last test results and each lab's last start) moved from the window's
  storage into the launcher's store, `launcher.sqlite3`, beside the servers and the install id: the
  command line and the background work read the same settings as the window, and every window
  follows a change at once. The window's storage keeps only the theme, the language and the
  onboarding. The first start after an update from 1.9 takes in what 1.9 kept (`server.json`,
  `shared-folder.json`, `install-id`) once, then removes those copies. The settings 1.9 kept in the
  window's storage are not carried over: set them again in Settings.

- **A cloud-services lab is its own Terraform module and a lab file of the launcher's.** Isoloom
  3.0 produces no such lab: the lab's author writes the module (`cloud/*.tf`) and `cloud/lab.yml`
  beside it (the cloud, the hourly cost, the module's values, the variable this machine's IP goes
  in, the outputs the lab page shows, its checks and its message). Every value the module needs is
  checked before anything is created. The labs still need a build with the `cloud-services`
  feature.

- **Saved servers, cloud accounts and the records of what Cyber CTF installed are not carried
  over from earlier versions.** The launcher keeps its settings in a store of its own now and
  doesn't read the files earlier versions wrote. After updating, add your Proxmox, ESXi and cloud
  accounts again; Settings no longer lists the tools and images an earlier version installed, so
  Clean up won't remove those. Stop the labs running on a server or in a cloud account before you
  update: without their saved account, Stop and the auto-stop can't remove them afterwards, and
  a cloud lab left running keeps costing.

- **Lab operations report their progress as they happen.** Starting, stopping, pausing and the
  attack box show their steps from the operation's own events instead of reading them every few
  seconds, and a window opened or reloaded mid-operation picks them up where they are. A failed
  operation shows its id, to quote when you ask for help (#379).

- **A release ships what built.** One platform's failed build, a missing signing secret or a
  Store hiccup no longer stop the whole release: the release notes name the platform missing,
  what lacks a secret ships unsigned (as 1.8.9 did), and the Store submission stays its own step.

- **The runner's failures reach every language by their code (#381).** A step stopped for
  taking too long, a tool too old, Hyper-V's elevation refused, a lab that didn't become ready,
  machines removed outside the app, nothing left to resume, a lab that can't be paused: each now
  reaches the window as a code with its values, said in the player's language, not as English
  text.

### Removed

- **Docker in a VM.** A lab now runs as true containers or true VMs, never as containers inside a
  helper VM (Isoloom no longer generates its `docker-vm` target). The run options and the place
  picker no longer offer "Docker in a VM", nor the attack box in one; a container lab picked on a
  hypervisor here runs as one VM per machine, and a container lab is no longer offered on an ESXi
  or Proxmox server. A lab 1.9 left running in a helper VM gets no handling of its own: the lab
  reads as it is published, Stop clears what Cyber CTF recorded of the run, and the VM itself is
  left for you to remove in your hypervisor's app. Stop such labs before you update.

### Fixed

- **A Windows Docker Engine just after boot is found running.** Its first `docker info` could
  run past the time the launcher waits, and Docker was reported missing. Isothrum 3.0.1 asks once
  more when a Docker call runs out of time.
- **Links and support mail point at cyberctf.org.** The site and its mail live there; Send to
  support, the README, the support pages and the Store listings named cyberctf.com, which has
  neither.
- **A VM lab starts on a Proxmox server whose lab bridge only its node reaches.** Terraform signs
  in to the lab's router to wait for each machine's set-up, and on such a bridge (a NAT bridge)
  the router was out of the launcher's reach: the start waited until it timed out. While a start,
  stop, update or machine removal applies the lab there, the launcher now holds an SSH tunnel to
  the node (with its own key, the node's confirmed host key), and Isoloom's module goes through
  it. The tunnel ends with the operation.

- **A killed app's tools end with it, and none is left suspended (#299, #301).** On Windows a
  tool is now created inside its kill-on-close job object, not suspended and put there after: an
  app ended as it started one (Task Manager's End task, a crash) left that tool suspended in no
  job for good. A tool inherits its own standard handles only. On macOS and Linux, where nothing
  ends a tool's process group when the app dies, the tools an app killed outright left running
  are ended at the next start, from a ledger in the app's data folder (kept on Windows too, as a
  backstop).

- **Labs launched from the website at once each keep their co-location check.** A launch ended the
  previous launch's check server, whatever its lab, so the website could no longer confirm that
  the first lab ran on this computer. Each lab now keeps its own until its check is answered, it
  expires, the lab stops or the lab is launched again.

- **On a Mac without Homebrew, the tools installed from their vendors' packages can be removed.**
  The Vagrant VMware Utility (which installs without Homebrew), Vagrant, Docker Desktop and UTM
  were refused with "Homebrew is needed to remove this tool"; only Homebrew's own packages need it.
- **An update install no longer proceeds when the labs' state couldn't be read.** A failed read
  of the operations in flight was answered as "none", and the install, which quits every Cyber
  CTF process, went ahead; it now says the state is unknown and waits.
- **Auto-stop reports a listing failure as its own.** A sweep that couldn't list the runs was
  reported as a lab named "runner" that couldn't be destroyed.
- **The Windows NSIS installer builds again.** The uninstall hook named its script with a forward
  slash, which makensis reads as part of the file pattern, so every NSIS build since the fix
  of the hook's folder (2026-11-12, in 1.9.0) ended on "no files found"; the MSI built.

- **A tool the setup installed through dnf is removed through dnf.** Cleanup's Remove on Fedora
  ran `apt-get remove` through pkexec, which ended on `apt-get: not found` and kept the record.
- **QEMU installed by winget reads as installed.** Its installer adds nothing to PATH and the
  launcher didn't look in its folder, so the setup offered to install it again every pass.

- **A proxy's credentials no longer show to other local users during a guided install.** On Linux
  the proxy variables (`https_proxy=http://user:password@host`) went on pkexec's command line,
  which any account on the computer could read while the password prompt was up. They are now
  handed over in an owner-only file in a private folder, removed with the step, which the install
  script reads as data.

- **A shared folder whose name has an accent written as a combining mark no longer blocks the
  attack box.** Its name went into the box's spec with an escape YAML refuses, so a folder named
  "Café" in the decomposed form macOS file APIs give made adding the attack box fail every time
  ("unknown escape"). The folder, the network names and the image are now quoted as YAML reads
  them.

- **Windows: the attack box's terminal opens under a profile whose name has `&`.** With an account
  named `Tom&Jerry`, Open shell split its script's path at the `&` and showed "not recognized".
  The script's path stays quoted for both cmd.exe that read it, and the shell's command line
  quotes any word holding a character cmd.exe reads as its own (`&|<>^()`).

- **A failed libvirt or QEMU install fails its setup step.** On Debian, Ubuntu and Fedora, the
  install script went on to the group step after `apt-get` or `dnf` failed (apt's lock held, the
  network down), so the step read as done and the next machine check showed the tool missing with
  no error. The scripts now stop at the first failing command, and wait for apt's lock as the
  other installs do.

- **VirtualBox installs on a Linux that isn't in English.** The install read apt's package
  candidates by their English label, which apt translates: under a French locale the kernel
  headers read as missing from the package sources and Ubuntu's own VirtualBox was missed. apt is
  now asked in English.

- **The deploy steps show the step that is actually running.** "Get images" stayed running under
  the machines' later lines and under a green Ready, and adding the attack box turned it running
  again. The running step is now the one holding the latest line, and what runs after Ready
  (adding the attack box) is a step of its own below it.

- **Destructive confirmations and warnings use the app's own dialog.** Removing a lab and seven
  other confirmations opened the system's dialog, which looked foreign to the rest of the app;
  they now open the app's dialog, and a warning has a single OK.

- **A screen that refused its password keeps saying so.** The connection noVNC closes right after
  a refused password replaced the message with "didn't answer", which sent the player looking for
  a network problem.

- **A double click on a machine's Screen keeps the window it opened.** The second click took the
  first window's session and then closed it, so the open window said it had no session; it now
  brings the open window forward.

- **A double click on Install update installs once.** Two downloads and installs ran at once, and
  two restarts; a second click now joins the install under way, in Settings and in the banner.

## [1.9.0] — 2026-11-13

### Added

- **The guided setup installs on Fedora, and the distributions built on it, through dnf.** Docker
  Engine from Docker's Fedora repository, Vagrant and Terraform from HashiCorp's (the release
  before it when HashiCorp hasn't published for this Fedora yet), VirtualBox from RPM Fusion,
  libvirt and QEMU from the distribution's own, each repository's key pinned, as the setup does
  through apt on Debian and Ubuntu. The cloud CLIs and VMware's utility stay apt-only for now:
  the setup says to install them by hand. The AppImage needs FUSE 2 on Fedora.
- **What a player does that breaks a lab, catalogued and tested.** [docs/contributing/testing/resilience.md](docs/contributing/testing/resilience.md)
  lists each disruption (a machine removed, stopped or powered off outside the app, the app or its
  deploy worker killed, Docker or the hypervisor stopped, files deleted, a double Start, Stop
  during Start, the network, the computer's sleep and clock), what the app must do and which test
  holds it. New integration scenarios (`resilience-*` in `tests/integration/run.sh`) do each
  disruption with the player's own tool on the real Docker or hypervisor; those that stop more
  than their own lab run only where `CYBERCTF_TEST_RESILIENCE_THROWAWAY=1`. New desktop specs:
  `stop-during-start`, `double-start`, `close-mid-deploy`, `kill-worker`.
- **The integration runner records a lab the launcher refuses on a hypervisor as skipped.** A VM
  scenario whose lab can't run on the hypervisor it is given (a VM on a network, on UTM) checks the
  launch's own refusal before it starts anything, and is recorded `skip` with the launcher's words,
  where it was a failure in a few seconds.
- **The attack box's credentials, on the lab page and its screen.** The box's `player` account
  now has a password, made by the launcher for each box it adds (20 random lowercase letters and
  digits without look-alikes, in four groups), so a prompt no longer leaves the player stuck: a
  desktop box's screen locker or login after a logout, a VM's console login, `su`, SSH. The lab
  page's attack box card has a **Credentials** row (`player` and the password, masked until
  **Show**, copied with a click), and the box's Screen window a **Sign-in** popover in its toolbar.
  The password is kept in the OS keychain (`attack-box:<lab>`), forgotten with the box, and
  redacted from the logs; the box gets only its SHA-512 crypt hash (RustCrypto's `sha-crypt` 0.6.0,
  MIT OR Apache-2.0), in a root-only file its set-up
  hands to `chpasswd` on standard input, never on a command line. `sudo` still asks for none. A box
  added before this has no password and shows no row.
- **Open in VirtualBox (or the lab's own hypervisor app).** Beside a running VM's Screen, on the lab
  page and the attack box, a button opens it in its hypervisor's own app where this computer has
  it: VirtualBox, Hyper-V's Virtual Machine Connection, virt-viewer (else remote-viewer), VMware
  Fusion or Workstation, Parallels Desktop, UTM, or the web console of ESXi or Proxmox VE in the
  browser; vagrant-qemu has no app, so none is offered. The runner says what opens it
  (`native_console`); the launcher runs the first way this computer has, without a shell. The
  built-in viewer stays the default.
- **Remove lab, on a lab's page.** A stopped lab's page has **On this computer > Remove lab**: an
  imported lab always, a catalogue lab once it has been started here. It asks first, naming the
  lab, then deletes the app's copy of it and everything the app keeps for it (the runner's run
  folder, an older launcher's emptied Terraform deployments, the deploy worker's job, logs and
  verdicts, leftover update copies, a catalogue lab's offline source, its attack box's password
  in the keychain) and goes back to the Labs list with a toast. The folder an imported lab came
  from is never touched, and a catalogue lab's progress stays in the account. It is disabled
  ("Stop the lab first") while anything of the lab is up, parked or left over, or an operation
  runs on it, and the core's new `lab_remove` refuses it then too. A file held open in the copy
  refuses the removal with nothing deleted; what can't be deleted after that (the password, when a
  locked keychain keeps it) is listed with why, the lab removed all the same.
- **A lab machine's screen, in its own window.** The lab page's Screens list each VM whose run
  offers a graphical console, with a Screen button (and why one has none: Parallels, VirtualBox
  without its extension pack, a cloud Linux VM), and the attack box's card has one. A VNC screen
  (libvirt, QEMU, VMware, Proxmox) is drawn in the window by noVNC 1.6.0 (vendored, MPL-2.0)
  through the window's own loopback WebSocket bridge: one viewer, a one-time token, the app's own
  `Origin` and the bridge's `Host` only, and that window's content security policy lets it reach
  that port alone. A Remote Desktop (VirtualBox's, a cloud Windows VM's through an SSH tunnel)
  opens in the system's client (Remote Desktop Connection, Windows App, FreeRDP, Remmina) on a
  `.rdp` file with no password; its password is copied on request. A new `screen-windows`
  capability grants those windows their three commands only.
- **The attack VM's desktop (Settings).** A VM attack box stays headless by default, or gets
  Kali's XFCE desktop with LightDM signing `player` in (about 1 GB more to download, 3 GB more on
  its disk, 4 GB of memory and 2 CPUs), which its Screen shows. A container box stays headless.
- **A lab page for a lab imported from a folder, built from what the folder defines.** An
  imported lab (`local-<name>`) is listed under **Imported from a folder** on the Labs screen, and
  its entry under **Running** in the sidebar, its row on the Overview and the command palette open
  its page, which none of them did. The page reads the lab's own `.ctf/` folder from the installed
  copy: `metadata.json` gives the title, description, difficulty, category and capabilities (else
  the title is the spec's name and the rest is left out, with no empty slots), and
  `objectives.json` the objectives, shown read only with a note that progress is tracked for
  published labs (no section without it). A file that can't be read is named on the page with
  why. Without `.ctf/`, the page is the lab itself: its state, deployment, network, where it runs,
  the attack box, and Stop, Open in browser and the shell. Nothing on it is asked of Cyber CTF,
  which doesn't know the lab, and it never asks to sign in; a stopped one starts again by
  importing its folder again.
- **Two ways to get VMware's OVF Tool for ESXi, and a third to use one already downloaded.** The
  ESXi setup's OVF Tool row links to VMware Fusion (macOS) or Workstation (x64 Windows and Linux),
  both free and shipping the tool, and to the standalone download. **Use a downloaded OVF Tool…**
  takes the folder the download unpacked to and copies it into the launcher's own `tools/ovftool/`
  folder, on its `PATH` without a restart; on macOS only once the program and its libraries are
  verified as signed by VMware (team `EG7KH642X6`), lifting the quarantine from that copy only.
  It says when the Intel-only macOS tool needs Rosetta. The row shows the version found and where
  (Fusion's or Workstation's copy first, then the launcher's, then `PATH`), and Workstation's
  bundled copy on Windows is now found.
- **An MSI installer for Windows x64**, for all users of a machine and for deployment with
  Intune, Configuration Manager or Group Policy: `msiexec /i Cyber.CTF_<version>_x64_en-US.msi /qn`.
  The NSIS installer (per user, `/S`) stays.
- **Each release says what it contains and where it comes from**: `SHA256SUMS` of every file, a
  build provenance attestation of each (`gh attestation verify <file> --repo
Cyber-Courses/Cyber-CTF-Launcher`), CycloneDX SBOMs of the Rust and npm dependencies, and
  `THIRD_PARTY_NOTICES`, also shipped inside the installed app and the Store package.
- **An administrator guide** (`docs/admins/admin-guide.md`): silent install and removal, updates, the
  network endpoints and local ports, proxy and certificate behaviour, what works offline, the
  files, keychain items and machine changes, what is sent to Cyber CTF, and a clean uninstall per
  platform. The docs are reorganised by purpose (`docs/README.md`), with a getting-started
  tutorial, troubleshooting, a configuration reference, a versioning and support policy and the
  release process; the README is rewritten for users and IT, and the architecture moved to
  `docs/contributing/architecture.md`.
- **Governance files**: `SECURITY.md` (private vulnerability reporting, response times),
  `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md` (Contributor Covenant 2.1), `SUPPORT.md`, `CODEOWNERS`,
  issue forms and a pull request template.
- **A log level switch, and secrets kept out of the logs.** `CYBERCTF_LOG` (`error`, `warn`,
  `info`, `debug`, `trace`) sets the level of the log files for a run (`info` without it). Every
  log line, and every command a setup log shows, has its tokens, passwords in URLs, values under
  secret-sounding names, JWTs and AWS access key ids replaced by `[redacted]`.
- **A machine-wide policy for administrators.** An administrator can turn launcher features off
  for everyone on a computer: the website agent (`DisableWebsiteAgent`), the in-app updater
  (`DisableUpdater`), one-click tool installs (`DisableToolInstalls`), labs on cloud accounts
  (`DisableCloudLaunches`) and labs with privileged machines (`RefusePrivilegedLabs`). The launcher
  reads it at start from the OS's managed location: `HKLM\SOFTWARE\Policies\CyberCTF\Launcher`
  (`REG_DWORD`s) on Windows, the `org.cyberctf.desktop` managed preferences (an MDM profile) on
  macOS, `/etc/cyberctf/policy.json` on Linux. Settings, under About, lists what it turns off, and
  an operation it refuses says which setting did. A setting it doesn't know is logged and ignored;
  one whose value isn't a boolean, or a policy that can't be read, is logged and treated as on.
  `docs/admins/policy.md` has the reference.
- **The attack box on every form a lab runs in but ESXi.** The attack box is one more machine of
  the lab, wherever it runs: on Docker, in a VM on this machine, as VMs here, on a Proxmox
  server, or in a cloud account (containers on one VM, or one VM per machine); not yet on an ESXi
  host. Beside containers it is a container
  from the attack box image in Settings; among VMs it is a Kali VM with Kali's headless toolset
  (installed on its first start, about 16 minutes), named `attackbox`. On an Arm Mac it runs
  natively (Kali's arm64 image; a Debian VM made Kali). Its status, address and shell are the
  lab's own; starting or stopping it changes the running lab without restarting the rest. A lab
  that declares where the player sits (its own access machine) gets the box there, in place of
  that machine.
- **The launcher checks a cloud account's sign-in before it changes a lab there.** Before a lab
  in AWS, Azure, Google Cloud or Oracle Cloud starts, changes or stops, the launcher asks that
  cloud's CLI whether its sign-in still holds; when it ran out, it says how to sign in again
  (`aws login`, `az login`, …) and changes nothing, where Terraform used to fail halfway and leave
  part of the lab behind. A failure that says the same reads the same way.

- **Docker installs on Kali and the other Debian derivatives.** A distribution built on Ubuntu or
  Debian (Mint, LMDE, …) gets Docker's repository for the release it is built on. Where Docker's
  repository has no packages for the release (Kali's rolling one, Devuan's, a Debian or Ubuntu
  newer than Docker serves yet), the distribution's own Docker is installed instead: `docker.io`
  and its Compose, from the distribution's signed archive. The player joins the `docker` group
  either way.
- **Hyper-V can be turned on from the setup.** It used to be a link to Microsoft's guide. The
  setup turns the feature on through Windows' own servicing tool, after the UAC prompt, and asks
  for the restart that starts it; on Windows Home, which has no Hyper-V, it says so first.
- **A new AWS account starts on the AWS CLI's browser sign-in** (`aws login`). An AWS CLI older
  than 2.32, which doesn't have it, is named with where to update it; a profile already signed in
  and access keys still work.

### Removed

- **The attack VM box in Settings.** It chose the Vagrant box of a lab's own attack VM; the
  attack box among VMs is now always Kali, made by the launcher.

### Changed

- Bundles Isothrum 2.1.7: an operation cut before its end (the app closed during an attach) no
  longer loses the lab's anonymous volumes, the next operation removes what it orphaned; a
  Docker that answers no version fails the start as a stopped one; ESXi's `powered_on` reads as
  running. (2.1.6: retiring the attack box or detaching an access machine removes its volumes.)
- Bundles Isoloom 2.1.9 and Isothrum 2.1.5 from crates.io, which write and read the run
  manifest's version 1. Their changelogs list what changed; for the launcher: stopping or
  updating a lab removes the anonymous volumes a recreate inherited or orphaned (Docker's data
  volumes, which every start, update and stop left behind), a box for the ESXi provider is downloaded as the
  build vagrant-vmware-esxi boots, a VM lab's status gets more time on Hyper-V and VirtualBox,
  a container lab
  runs on the computer's own CPU architecture unless its spec pins one (a Linux Arm host ran
  nothing: `exec format error`), a lab's start no longer pulls an image the lab builds itself, a
  read-write shared folder in a VirtualBox VM, and now on QEMU too, is writable by the attack
  box's player (QEMU refused every account but the VM's first with "Operation not permitted"),
  a lab's image download that the network cut is tried again, a VM lab on QEMU downloads each box once
  (its libvirt build, which vagrant-qemu boots) instead of twice, two copies of one VM lab
  run side by side on QEMU (each network's hub took ports from the lab's name, so the second
  copy's start failed), an attack box added to a running VM lab on QEMU no longer cuts the
  lab's machines off their network (the network's hub was started again on new ports, and the
  box reached nothing), a lab started on its own ports whose port another lab or program
  already holds starts on a free one instead of failing "port in use", a container lab that
  keeps a volume no longer leaves an anonymous Docker volume behind at each start and stop (a
  database image's own data volume), a VM lab on QEMU on Linux checks for `mkisofs` before it
  creates anything instead of failing at its first VM, and a VM lab on QEMU stops even when its
  network's hub has already exited (its stop failed "No such file or directory" on the hub's pid
  file after an attack box was added and removed).

- **A desktop attack VM never locks its screen.** Kali's screen lockers don't start for `player`,
  the screen never blanks, and the session doesn't lock on suspend or a switch of user, so the
  player isn't locked out mid-exercise; a login prompt that still shows takes the box's password.

- **A Windows lab with a flag or another input runs on no cloud.** Isoloom sets a Windows
  machine in the cloud up during Terraform's apply, before the runner delivers its inputs, so AWS
  and Azure (the clouds that took it) now show as refused in the launch picker with that reason,
  and its VMs run on this computer or on ESXi. The ways a lab runs, and its requirements, are
  Isoloom's own answer (`Lab::possible`), the one its generator gives.
- **The launcher draws its own title bar on Linux and Windows, built into the window as on
  macOS.** Every window (the main one, Settings, the setup windows, the attack box shells) opens
  without the system's frame. There is no separate bar: as on macOS, the sidebar runs to the
  window's top and the page's own header (the breadcrumb and engine status in the main window)
  is the title bar, with minimize, maximize/restore and close in its top-right corner, the
  height of the header, in the chosen appearance (Dark, Black or Light), the close button red
  under the pointer. They are reachable from the keyboard and labelled in the app's language.
  Under XFCE and other window managers that draw the frame from their own theme, a dark launcher
  no longer sits in a white frame. The header drags the window, a double-click on it maximizes
  or restores it, and the window still resizes from its edges, clear of the buttons; on Windows
  it keeps the system's shadow and thin border, on Linux a hairline draws its edge. Close goes
  through the same check as the system's button: with a lab deploying, the launcher still asks
  first. A crash screen has the header too, so a crashed window can still be moved and closed.
- **On a Linux without apt or dnf, an install says to install the tool by hand.** On openSUSE
  or Arch the setup used to ask for the password, then fail with `apt-get: not found`; it now
  stops before anything runs.
- **Every root script's apt waits up to ten minutes for the dpkg lock.** A fresh Debian or
  Ubuntu runs unattended-upgrades at first boot, and the guided setup's Vagrant install died on
  its lock; the scripts' apt now waits for it (`DPkg::Lock::Timeout`).
- **libvirt's install brings what the vagrant-libvirt plugin builds against** (`libvirt-dev`, a
  compiler, `pkg-config`, `ruby-dev`), where the plugin's install failed building, and adds the
  player to the `libvirt` and `kvm` groups. Until the next login, which those groups need, the
  machine check shows libvirt as not ready and the setup asks to log out and back in.
- **Removing something asks in the system's own dialog.** Removing a cloud account or a server,
  Stop & remove, removing a tool or the downloads, and restarting Windows for WSL ask in a native
  dialog, and only go ahead on its yes.
- **The Cloud page lists only the connected accounts**, with each provider not connected offered
  apart as a Connect button with its logo. Removing an account or a server drops that one saved
  host, and refuses when more than one has its id.
- **The ESXi VM test runs a real VM.** It used to check only that the host's SSH port answered.
  It now runs a throwaway one-machine lab on the host the way a lab runs there: Vagrant's
  `vmware_esxi` through the Isothrum runner, with the host's settings and password. The steps
  are: reach the host; prepare the test lab; upload the test VM to the datastore with the OVF
  Tool, its box named with its architecture; start the VM; the VM gets an address on the host's
  network; reach it over SSH; run a command inside it; remove everything the test created. The
  teardown runs even after a failure and says what is left when it fails. A test cut short
  keeps its folder, and the next test removes its VM first. Before anything reaches the host,
  the test checks that this computer has the `vagrant-vmware-esxi` plugin and the OVF Tool, as
  the Machine page finds them, and says which one is missing.
- **`pnpm release-check` runs every check CI runs on a pull request but the Terraform templates'
  validation**: it gained the docs' links, the build, the generated bindings check, clippy for
  Linux and Windows (with `rustup`), `cargo deny`, shellcheck and actionlint (when installed), the
  actions' SHA pins, the Store listings' check and `pnpm audit --prod`. A runner it runs as a step
  (clippy for the other platforms, the desktop end-to-end) that skipped some of its own steps
  reads `skip`, not `ok`.
- **Licensed under the Apache License 2.0** (`LICENSE`, `NOTICE`).
- **A tag build refuses to ship unsigned installers.** The release stops before building when a
  Windows (Azure Artifact Signing), macOS (Developer ID, notarization) or updater signing secret is
  missing, where Windows installers used to ship unsigned, and it verifies every signature it made
  (`Get-AuthenticodeSignature`, `codesign --verify --deep --strict`, `spctl`). The signing tool is
  pinned to a version.
- **The Homebrew cask is kept in this repository** (`packaging/homebrew/cyberctf.rb`) and its
  `zap` also removes the logs and the web view data; it says what zap leaves (the keychain items,
  the shared folder).
- **Dependencies are checked and kept current**: `cargo deny` (advisories, Apache-2.0-compatible
  licences, crates.io only) and `pnpm audit --prod` in CI, Dependabot for the crates, the npm
  packages and the pinned actions, and a link check of the docs (`pnpm check:docs`).

- **The accessibility check fails on serious issues too.** The axe check in the web end-to-end
  tests failed only on critical issues and contrast; it now fails on serious ones as well, and
  covers the launch prompt and Settings as an administrator manages it. The one serious issue it
  found, the command palette's results list scrolling out of keyboard reach, is fixed: the list is
  a tab stop of its own.
- **Docker Desktop's licence is said where the app offers it.** The one-click Docker install on
  macOS and Windows, and Docker Desktop's card, say it needs a paid subscription in larger
  companies, and name the engines Cyber CTF also runs labs on: Colima and Podman (free) and
  OrbStack (free for personal use).
- **The webview loads remote images from one host.** Its content security policy allowed images
  from any `https:` address; it now allows the app's own, `data:` and
  `https://avatars.githubusercontent.com` (the account picture of a GitHub sign-in). Any other
  picture shows the account's initials.
- **Corporate proxies reach the tools the app starts.** On macOS, an app opened from the Finder
  doesn't get the shell's proxy: when no proxy variable is set, the system proxy (MDM-set or from
  System Settings, as `scutil --proxy` reports it) is passed to docker, vagrant, terraform, git
  and the cloud CLIs as `HTTP(S)_PROXY`/`NO_PROXY`, with this machine's own addresses bypassed (a
  PAC file can't be, and the log says so). On Linux, one-click installs run through
  pkexec, which clears the environment: the proxy variables are now handed to them. The ESXi relay
  on macOS keeps a run's `no_proxy` entries instead of replacing them. A proxy variable set to
  nothing counts as unset, so the system proxy still applies.
- **No vendor install script runs as root on Linux.** The one-click installs of Azure CLI and
  gcloud set up Microsoft's and Google's apt repositories, and VirtualBox's Oracle repository, each
  with its signing key checked against a fingerprint pinned in the app, as Docker's and
  HashiCorp's already were; Docker on a distro outside the Debian family says where to get it
  instead of running get.docker.com. gcloud is now a system package (`google-cloud-cli`)
  rather than a per-user SDK in `~/google-cloud-sdk`; removing it from Cleanup removes both.
  Every vendor's repository is set up the same way: its key in `/etc/apt/keyrings/<name>.gpg`
  and its source, for this machine's architecture, in `/etc/apt/sources.list.d/<name>.list`.
- **Every lab launched from the website asks on this computer first.** Only a launch onto a cloud
  account used to ask; one here or on a server ran unattended. Now each one shows the lab's name,
  where it would run (this computer, a server or a cloud account, by name) and, when the lab has
  privileged machines, that they get kernel-level access; it runs only once approved here, and a
  decline or no answer within three minutes refuses it. A launch the policy refuses is refused
  before it is asked about.
- **The in-app updater stays out of a package manager's way.** A copy installed by a Homebrew
  cask, a Debian package or the Microsoft Store is updated there, so the app no longer checks for
  or offers its own update (the updater plugin isn't started); Settings says where its updates
  come from. The `DisableUpdater` policy turns it off the same way.
- **Tests, scripts and docs, reorganised.** End-to-end tests are under `e2e/` (`web/` with
  Playwright, `desktop/` with WebDriver), the integration tests (real labs on real tools) in
  `src-tauri/src/integration_tests/`, run by tier with `pnpm test:integration`; the Windows
  installer smoke moved to `packaging/`.
  The suite runners share `scripts/lib/suite.sh` and take `--help`; `docs/` has an index, how labs
  run (`running-labs.md`) and the testing guide (`docs/testing/`).
- **"Add a provider" on the Machine page is a provider picker.** It opened the lab-type guide,
  which on a set-up machine had nothing to add (both paths "ready", Review alone). It now opens
  "Add a provider": the container engines and hypervisors this machine can run but doesn't
  have, each with its logo, a note and its install (the one-click install where Cyber CTF has
  one, else where to get it and a re-check), its install log, and, once the machine check finds
  it, its own test right there and "Use by default" once the test passes; a hypervisor also asks
  for Vagrant and its plugin first. With nothing left to install it says so. The lab-type guide
  stays for the first run.
- **The lab page shows where a lab runs, with its logo.** The network diagram's host card
  showed "Your machine · 127.0.0.1 · host" and a laptop whatever the lab ran on. It now carries
  the logo and name of what runs the lab: the container engine for containers here (the one
  the lab was started on, recorded at launch, else the one the Docker CLI points at), the
  hypervisor for VMs here, the server and its kind (Proxmox VE, VMware ESXi) with its address,
  or the cloud with its region and the account's name. The header's "on …" and Details' "Runs
  on" say the same thing: "on this machine · OrbStack", "on this machine · QEMU", "on homelab ·
  Proxmox VE", "on AWS · eu-west-3". A container lab's status now names the engine it runs on
  instead of a bare "docker".
- **The Machine page lists its providers.** The Health/Setup switch and the setup
  checklist are gone: the page shows this machine's health and every container engine and
  hypervisor found on it as a row, each with its own state (the machine check now asks every
  Docker CLI context in turn with `docker --context <c> info`, so Docker Desktop, OrbStack,
  Colima, Docker Engine or Podman side by side each read running or stopped, not only the one
  the CLI points at; the current engine and the hypervisor labs run on are marked). Every
  running engine and every ready hypervisor has its own Test: the container test runs on that
  engine's Docker context, the VM test on that hypervisor, and each row keeps its own last
  result ("tested 5 min ago", or failed and why), the lab type's own readiness following only
  the engine or hypervisor labs run on. "Use by default" on a row points Docker at that engine
  or makes that hypervisor the Settings choice. Only what is installed is listed, in the
  Providers panel and in Details alike: nothing for the engines and hypervisors this machine
  lacks; adding one is what "Add a provider", in the header as the Servers page's "Add server",
  is for (see above). A row's Fix still opens its setup step directly.

### Fixed

- **VM labs on QEMU start on Linux.** Vagrant gives each QEMU VM its lab network on a small disk it
  builds with `mkisofs`, which the guided setup didn't install, so every VM lab on QEMU failed at
  its first VM ("The executable 'mkisofs' Vagrant is trying to run was not found"). The QEMU
  install on Linux now adds `genisoimage`, which has it. Where QEMU is there without it, QEMU reads
  as not installed on the Machine page and in the setup, saying "QEMU VMs need mkisofs", and its
  install brings it.

- **The lab page shows the lab busy while the attack box is added or removed.** Adding or removing
  the box brings the lab's run up to date, which takes a while and can restart some of the lab's
  machines. The page showed nothing in flight meanwhile, so the lab could flicker to "not running"
  and its other actions stayed offered. Both are now lab operations like a start or a stop: the
  page, the sidebar and the list say "Adding the attack box…" or "Removing the attack box…", offer
  nothing that would collide, and an update of the app waits for them.

- **The Overview no longer piles up `docker` processes while Docker doesn't answer.** It read the
  machine's usage every 3 s whether or not the last read had ended, and each read asks Docker how
  many containers run: with Docker Desktop still starting, about eight `docker ps` waited at once.
  It reads one at a time now, as the Machine page did (#300).

- **The guided setup installs Docker Desktop on a clean Windows 11.** Its installs asked every
  source winget has, the Microsoft Store's too, and that source's certificate check fails on a
  fresh App Installer (`0x8a15005e`, "The server certificate did not match any of the expected
  values"), which stopped Docker Desktop's install, as it would have any other tool's. The setup's
  installs and removals now ask winget's own source alone (`--source winget`), which has every
  package the setup installs (#296).

- **Docker 26 and older no longer read as running when their daemon doesn't answer.** Debian's
  `docker.io` (26.1.5 on Debian 13) and other Docker 26 or older CLIs exit without an error from
  `docker info` when the daemon is stopped or unreachable. The machine check took that as Docker
  running, so the header said it was ready while every lab failed to start, and the container
  self-test passed its engine step. An empty answer now counts as none: the app asks
  `docker version` for the reason and says Docker isn't running, or isn't open to this account
  (#291).

- **The guided setup on Linux sets up libvirt or QEMU where KVM holds the CPU's virtualization,
  not VirtualBox.** Since Linux 6.12, KVM turns VT-x or AMD-V on as soon as its module loads, on
  any machine that has it, so no VirtualBox VM can start ("VT-x is being used by another
  hypervisor"). The machine check now says so for VirtualBox, installed or not, with the way out
  (libvirt or QEMU, or unloading KVM for VirtualBox); the guided setup starts on a hypervisor that
  can run here, never installs VirtualBox there, and never asks for a restart for it. Before, it
  installed VirtualBox, asked for a restart for its driver, then found it couldn't run (#290).

- **A lab removed outside the app no longer blocks its re-import.** When a lab's containers or VMs
  are removed outside Cyber CTF (`docker compose down` by hand, a clean-up tool, a VM deleted in its
  hypervisor's app), its page already said it wasn't running, but a re-import, an update, a
  removal or a start elsewhere was refused as "still running" until Stop. The app now checks first:
  when nothing of the lab is left where it ran, it clears the lab's record and goes ahead. When
  anything is left, even stopped, the refusal stands (#276).

- **VirtualBox on Linux gets the running kernel's headers, and is ready only with its driver
  loaded.** The guided setup's VirtualBox install on Debian, Ubuntu and Kali now brings the headers
  of the kernel the computer runs (with the compiler and the flavour's header package), without
  VirtualBox's recommends (a PDF viewer, Qt's translations, X11 tools). On a machine not restarted
  since a kernel update, whose package sources no longer have the running kernel's headers, it
  brings the newer kernel with its headers and the setup asks for a restart, after which the
  driver is built. The machine check no longer reads an installed VirtualBox as ready while its
  kernel driver isn't loaded: it says what to install, build or sign, or that a restart is due.
  Before, the newest kernel's headers came instead, the driver couldn't be built, and VirtualBox
  looked ready until a VM failed to start (#279).

- **QEMU on Linux runs labs with KVM.** The guided setup's QEMU install adds the player to the group
  `/dev/kvm` belongs to (`kvm` on Debian, Ubuntu, Kali and openSUSE) and asks for the new login that
  applies it, as the libvirt install and the docker group do. The machine check reads QEMU as ready
  on Linux only once this account can open `/dev/kvm`, saying which group to join otherwise. Before,
  QEMU looked ready and every lab's VM was refused: "Could not access KVM kernel module: Permission
  denied" (#277).
- **The VM self-test proves what a lab needs on QEMU.** Its test VM boots with the hypervisor's
  acceleration, as the labs' VMs do, instead of falling back to software emulation without KVM,
  where it passed and no lab could start; when no hypervisor is ready it says what keeps the
  preferred one from running VMs (#278).

- **The tools a killed deploy worker ran are ended by the lab's next operation.** A worker killed
  mid-start (Activity Monitor, Task Manager, a crash) left its `docker compose up` or `vagrant up`
  running to its end, and the next start waited on Vagrant's machine lock. With Isothrum's ledger
  of each operation's tools, the next operation on the lab (a Stop, a start again) ends what the
  killed one left first, and nothing it didn't start.

- **A lab VM deleted in Proxmox's web UI shows gone.** A Proxmox lab's page read its run's own
  Terraform state, which still held the VM: it read as running until the next stop. The status
  now asks the server's API where each VM stands, signed in with the server's saved token or
  password: a VM removed there shows gone, as a container removed outside the app does (the health
  banner, Reset), and one powered off there shows off. An ESXi lab's status already asked its host.

- **A server that refuses its saved credentials says so, with the way to fix it.** A Proxmox API
  token revoked, or an ESXi host's password changed, showed only as the step's raw failure. The
  runner now reports the server's refusal (`server_auth_failed`), and the lab page says "Cyber CTF
  can't sign in to <server>: its token was revoked or its password changed. Update it in Servers."
  (the server by its name in Servers), with **Open server settings**, on a failed start, stop or
  park and on a status that can't be read, in every language.

- **A container stopped outside the app can be started again from the lab page.** A Docker lab
  with a container stopped by `docker stop` or Docker Desktop's Stop was offered Reset only, though
  a resume brings it back as it is (Compose starts its stopped services). The health banner now
  offers **Start them** on a Docker lab too, while every machine that went down is still there;
  a container removed outside the app can't be resumed, so the banner offers Reset alone then, on
  a VM lab too.

- **A VM box download that stalls or fails says so as the box.** The boxes a Vagrant start boots
  are downloaded in a step of their own (`boxes-<step>`); one that stopped making progress or
  failed was told as "the lab's images". It now reads "Downloading the lab's VM box stopped making
  progress (nothing new for 15 minutes) …" or "Couldn't download the lab's VM box: <Vagrant's
  reason> …", with the network hint, in every language.

- **A clock jump no longer makes a starting lab's worker read as lost.** A deploy worker was
  recognised by its start time, which Linux computes from the wall clock: once the clock jumped
  (NTP, set by hand, a VM restored), the live worker read as another process, its pidfile was
  swept and its start settled as lost while it ran on. It is now recognised by its boot and its
  start within it, as the kernel stored them (Linux: `/proc/<pid>/stat` and the boot id; macOS:
  the start stored at the fork and `kern.bootsessionuuid`; Windows: the creation time and the boot
  number). Pidfiles written before keep the start-time match.

- **A lab whose deploy worker was killed reads as failed, and its launch token is removed.** A
  worker killed mid-start (Activity Monitor, Task Manager, a crash, the computer switched off)
  wrote no verdict: the lab read as running on whatever its start had brought up, set up or not,
  and its job file, with the launch token in it, stayed on disk. The app now writes the verdict a
  dead worker left out when it finds it (following it, listing the running workers, or reading
  the lab's status): "The deploy stopped before it finished…", the lab's last launch failed, the
  job file removed, and the failure says to stop the lab to clear what it left. Isothrum's runner
  now also takes a run whose operation's process died as failed, so its next start clears what
  it left instead of saying the lab already runs.
- **A machine removed outside the app is shown gone.** A container removed with `docker rm -f`
  (or a VM deleted in its hypervisor) while its lab ran disappeared from the lab page, which drew
  a healthy lab without it and offered no way back; it is now shown `gone`, with the page's health
  banner and its reset. A resume no longer brings the lab back without it (Isothrum): it says
  which machines are gone, and a start again builds the lab afresh.
- **Docker quit while a lab starts says so.** A container lab whose Docker stopped during its
  start said "`lab step up` failed: Cannot connect to the Docker daemon…"; it now says Docker isn't
  running and to start it, as the start's own check does.
- **A running lab whose generated files were deleted can still be stopped.** Deleting the lab's
  `.isoloom-<n>/` folder while it ran made its page read it as stopped, and its Stop said "Nothing
  to remove" and left its containers or VMs running. The files are made again from the lab's
  spec; with the lab's whole folder gone, the Stop says what may still run, by name.
- **"Sign in to start" on a lab's page goes on into the start again.** Once signed in, the
  catalogue is read again for the account, and while it loaded the lab's page was swapped for a
  loading one and back, which dropped the start the player had asked for: they were left in front
  of the Start button they had already pressed. The open lab's page now stays while the catalogue
  reloads, and "Where should it run?" opens as soon as the sign-in goes through.
- **A slow download of a container lab's images no longer reads as Docker running out of
  resources.** Starting a lab with the attack box (an 11 GB image) on a slow connection was stopped
  with "The lab's `up` step didn't finish within 30 minutes … check the resources of Docker, the
  hypervisor or the server", and every retry hit the same wall. The runner now pulls a container
  lab's images before starting its containers, with no time limit while the download moves; the
  lab page shows that download under **Get images**. A download that stops moving for 15 minutes
  says "Downloading the lab's images stopped making progress", and one that fails says "Couldn't
  download the lab's images:" with Docker's reason, in the app's six languages, with the network
  hint. A step that runs out of time still says to check the network and the resources.
- **A lab's status no longer turns red while another process is adding a VM.** With the attack
  box's start provisioning `attackbox` in the deploy worker, the page's status poll failed with
  Vagrant's lock refusal, `MachineActionLockedError` ("An action 'read_state' was attempted on
  the machine 'attackbox', …"). The runner now reports that machine as busy, the others as last
  read: the page says it is being set up (not down), offers no screen for it meanwhile, and reads
  it again on the next poll.
- **The Screen button is offered only for a screen that is there now.** A VM's screen is offered
  once it runs and the runner found its console answering; otherwise the page says why (a
  vagrant-qemu VM started before screens were given one says to restart it). A screen asked for
  while the lab was being changed no longer waits on Vagrant's locks.
- **The screen window never spins for good.** The bridge gives the VM's screen 10 s to accept and
  15 s to speak, and the viewer 30 s to show it; past that, the window says where the screen
  didn't answer (`The VM's screen didn't answer at 127.0.0.1:5903.`) with Try again.
- **Why a hypervisor can't run labs is said in the app's language.** The Machine page, the
  setup's VM step and Settings showed the core's English reason in every language; they now say
  it in the six. **Allow my account** is offered only when the account lacks the right to manage
  Hyper-V, not for any Hyper-V that isn't ready (Vagrant missing, say).
- **A lab's Stop in the list offers the lab page's Shut down for a VM lab run here.** The row
  judged whether a lab can be shut down by where it runs, never in a VM here; it now asks the same
  controls the lab page does.
- **A lab check that couldn't run says so.** When a machine of a running lab went down, a check
  that failed to run (the runner busy, the lab out of reach) read as the lab no longer solvable.
- **A launch with nowhere to run is refused before anything is downloaded**, saying why: a
  cloud lab with no account picked, a VM lab with no hypervisor here (both in the app's
  language), one VM per machine with no hypervisor here or on a server rather than a cloud
  account, ESXi or Proxmox picked with no host, and a start on a cloud account the policy turns
  off (`DisableCloudLaunches`).
- **A failure read back after a reload gets its hint.** A deploy that ran through a window reload
  or a relaunch is known by its error's code, so its hint (a port taken, Docker not running, …)
  shows whatever the error's wording.
- **A lab page says why its objectives couldn't be read**, instead of showing only the lab's
  question as for an older backend.
- **Settings names the installed tools as the setup installed them** (Docker Engine on Linux,
  Docker Desktop elsewhere), and an operation the app ran itself shows in the sidebar as what it is
  (a shutdown, a resume or a provisioning run, not a pause or a launch).
- **An empty machine name is refused** before a provisioning run starts.

- **The attack box's shell opens as the player's own account, `player`, on every form.** It
  opened as whatever account the way in logs in as: root in a container, `vagrant` in a VM (on
  Windows' Hyper-V as elsewhere), a cloud image's user on a server or in a cloud account. The box
  now has `player` everywhere, with a home and sudo without a password: the attack box image is
  built with it, a container box makes it where it starts (its image may predate it) and a VM box
  at the end of its set-up; the shell opens as it through Isothrum's console as a named account
  (`exec --user` into a container, a `sudo -i` login on a VM). Where the shared folder belongs to
  a user the box doesn't have (a Linux computer's), `player` takes that user's uid, and joins the
  folder's group, so it writes there. Root stays the image's own user, and the lab's other
  machines open as before.

- **VMware Fusion and Workstation no longer read "Needs setup" again after the setup finishes.**
  Vagrant drives them through two parts, the `vagrant-vmware-desktop` plugin and HashiCorp's
  Vagrant VMware Utility (a system service), but the setup only linked to the utility and the
  machine check never looked for it, while the steps, the Machine page and the VM test each judged
  "set up" by a hypervisor of their own choosing. The machine check now lists what each hypervisor
  still needs (Vagrant, its plugin, the utility installed and its service answering on
  `127.0.0.1:9922`), it is ready only when that list is empty, and the setup steps, their "done"
  and the Machine page read that list. The setup installs the utility from HashiCorp's signed
  package, pinned with its SHA-256: on macOS checked again as root, as signed by HashiCorp's
  Developer ID (team `D38WU7D763`) and notarized, then installed with macOS's password prompt; on
  Windows checked again elevated, with its Authenticode signature, then installed with `msiexec`
  through UAC; on Linux from HashiCorp's apt repository, its key pinned. A failed install says so on
  its row, a row's **Fix** sets up that hypervisor and tests it, and a machine check made while an
  install ran no longer stands for minutes after it.
- **Every window follows the appearance from the moment it opens.** The attack box shell and the
  setup windows set no theme: on Windows their title bar opened white over the dark app, and
  they kept the colours they opened with when the appearance changed in Settings. Each window now
  opens in the main window's theme and follows a change made in another window, its page and the
  theme of what the system still draws for it (the taskbar's, its dialogs').
- **A VM lab's page no longer says it can't read the lab while the lab's own start, attack box or
  set-up is under way.** Vagrant refuses to read a VM's state while it boots and provisions it,
  for minutes, and the page's status poll, after a minute of retries, showed a red "Couldn't read
  the state of" the lab with Vagrant's `MachineActionLockedError`, though the start carried on
  (VirtualBox, QEMU, Hyper-V alike). With the runner reporting such a run as starting (or as last
  read, while the attack box is added) without asking Vagrant, the read succeeds; and a read that
  fails while one of the lab's own operations runs is no longer shown as a failure, the
  operation's progress being what the page shows then.
- **A long step of a server's VM test no longer looks frozen.** The ESXi test's upload of its
  VM sat for many minutes on one line with no sign of life: the OVF Tool redraws its progress
  (`Disk progress: 8%`) in place, which the runner never passed on as a line. With the runner
  reading those redraws, the upload step now shows **Uploading: 8%** as it moves (and so does a
  lab's machine step on the lab page while its VM uploads to ESXi). Every step of a server's VM
  test shows how long it has been running, then how long it took, and the upload step says up
  front that each test uploads the VM's image, with its size once the box is on this computer
  (about 2.4 GB for Debian 12), which can take several minutes.
- **A lab an older version left on its own Terraform is no longer said to be removable.** When the
  Isothrum runner couldn't take over such a cloud or Proxmox deployment, the notice said Stop and
  the auto-stop would still remove it, but nothing did and a cloud lab kept billing. The notice
  now says so and to delete it in the cloud console or on the Proxmox server, and a Stop that
  leaves it up says the same instead of reporting the lab stopped. A deployment whose run record
  can't be read is no longer handed over without its auto-stop time; that is said too.
- **A lab run on Rancher Desktop keeps its engine.** The lab page took it for the current engine
  and named it "Docker"; the engines and their names now come from the core.
- **A Stop fails when the lab's server marker can't be removed**, instead of reporting the lab
  stopped while its status, stop and the server's removal still went to that server.
- **An updated lab no longer inherits where its old copy ran**, which could send its status and
  Stop to a server it never ran on.
- **Azure's Test says when it couldn't ask Azure** (signed out, throttled, no network) instead of
  saying the lab size isn't offered in the region.
- **A launch on a chosen container engine says when Docker's contexts can't be listed**, not that
  the engine has none.
- **The Cloud page says why a Stop failed or was refused**, also when another operation on the lab
  was running.
- **The Downloads panel says when what Cyber CTF downloaded can't be read**, instead of showing
  "No lab downloads yet". **The Azure account setup says why its subscriptions couldn't be read.**
- **Try again on a failed machine check keeps spinning until the check answers**, and can't be
  pressed again meanwhile.
- **A Mac is offered the hypervisor made for its CPU by the core**: VirtualBox is no longer
  offered for install on Apple Silicon, nor UTM on an Intel Mac (one already installed stays).
- **A Proxmox user with a `!` but no realm is no longer taken for an API token**; a token is
  `user@realm!name`, as the core reads it.
- **A lab page's memory needs are in the decimal GB the rest of the app uses** (1024 MB now reads
  1.1 GB).
- **A lab's objectives no longer show another lab's progress** when a re-read answers after
  switching labs.
- **The Cloud page finds the labs running on an account by the account itself**, not its name, so
  a server with the same name no longer counts.
- **An auto-stop that finds no account recorded for a lab says so in the player's language.**
- **A VM lab on Hyper-V no longer fails to start while the app is open.** The sidebar's and the
  Machine page's count of running VMs asked `vagrant global-status --prune`, which reads every
  VM's state live; on Hyper-V that holds each VM's Vagrant lock for a moment, so a lab's own
  Vagrant command landing then was refused ("another process is already executing an action on
  the machine") and the start failed. The count now reads Vagrant's index as it is, and skips a
  record whose lab folder is gone.
- **A Proxmox server's key setup no longer says to run `echo '' >> ~/.ssh/authorized_keys`.**
  When the launcher's public key couldn't be read, the instruction to authorize it on the node
  added an empty line; it now says the key can't be read and to set the server up again.
- **A server's or cloud account's secret that the keychain can't read says what to do.** On
  Linux the sign-in already said to start and unlock a keyring; a server's password or an
  account's keys said only "keychain: …". Both now give the same advice.
- **Stop on the Machine page says why when it fails.** A lab or test that couldn't be stopped
  stayed in the list with no word; the failure is now shown.
- **A Google Cloud account that can't launch no longer passes Test or reads as signed in.** The
  setup and Test checked gcloud's own sign-in, while every launch first checks the
  application-default sign-in Terraform uses: when that one ran out alone, Test passed and the
  setup said "signed in as …", but each launch was refused with "sign in again". Test's first
  check and the setup now ask what a launch asks, on AWS too.
- **A damaged record of the tools Cyber CTF installed is no longer erased.** A record that
  couldn't be read counted as no tools, and the next install or removal saved that over it, so
  Cleanup stopped offering every tool recorded before. It is now left as it is and logged, and a
  removal says it can't read it. It is written as Storage's record is, under a file lock and
  synced to disk.
- **A session that can't be read no longer reads as signed out.** When the keychain couldn't be
  read (locked, say) or a token couldn't be renewed, the catalogue loaded as anonymous, without
  the player's progress, and the website agent forgot this machine's registration, with nothing
  in the log. The catalogue now says why it couldn't load, the agent keeps its registration and
  logs that it waits, and a piece of a long session the keychain couldn't read is that error, not
  a missing session.
- **A lab operation never reports the last run's result as its own.** When the last run's
  result file couldn't be removed (a permissions problem, a file held open on Windows), the new
  run's worker started anyway and the app read the old result at once. The operation now runs
  inside the app instead, and a job file (which holds the lab's launch token) that can't be removed
  is logged.
- **A lab whose last start failed no longer reads as running when its verdict is a plain
  message.** A deploy worker's verdict was read two ways: following the start counted a plain
  message (an older version's form) as a failure, but the lab's status counted it as success, so
  the lab showed as running. Both read it the same way now.
- **A lab whose start failed before its download finished no longer also reports "The attack box
  couldn't be added with the lab".** With the attack box set to start with each lab, the end of
  such a start read the lab's status, which refused a lab that isn't installed. A lab that isn't
  installed now reads as not running, and nothing is added.
- **A deploy worker that stops without a result says how.** The error names how its process
  ended (its exit code, and what a crash's code means, or the signal that killed it) and the last
  line it wrote, and the app's log says where its output is. A panic in a lab operation is now its
  result ("the deploy worker crashed: …") instead of leaving the lab starting for good; a worker
  that can't read its job, or can't start, says so as its result. Starting a lab again keeps the
  failed run's output in `deploys/<lab>.previous.log` instead of emptying it.
- **Signing in as another account mid-launch no longer reports the first one's machine
  online.** While a website launch ran, the heartbeat kept sending the agent registered for the
  account signed in before, with the new account's sign-in. It now waits until this machine is
  registered for the account signed in.
- **A relay to an ESXi host that can't start says so in the log.** On macOS, the loopback relays
  Vagrant reaches an ESXi host through (SSH, HTTPS, the WinRM proxy for Windows guests, the
  ovftool wrapper) failed silently when one couldn't start, as did a relay that couldn't reach
  the host; each is now logged.
- **Adding the attack box to a lab in a UTM VM no longer leaves the lab down.** Adding a machine
  restarts the lab's VM for its new settings; when UTM refused the boot with its passing
  "Application isn't running (-600)" after the VM had shut down, the update was tried again and
  refused ("This lab isn't running"), so the box was never added and the lab stayed stopped. When
  the refused attempt left the lab down, the launcher now starts it again on its current files,
  which brings the new machine with it; otherwise it tries the same operation once more, as
  before.
- **A lab's "ready" notification names where it runs.** A lab launched from the website on a
  server or a cloud account was announced as "now running on this machine"; it now names the
  server or account. A container lab started from the app on a cloud account said "running on
  your server"; it now says "in your cloud account".
- **A launch on a cloud account the launcher can't read says its budget wasn't checked.** An
  account missing from the saved hosts, or a `server.json` that couldn't be read, passed the
  monthly budget check as under budget, without a word; the launch log now says the budget wasn't
  checked and why.
- **A server's secret that the keychain won't give is no longer read as never entered.** A
  locked keychain, or its unlock prompt dismissed, made a saved host ask for its password again
  ("enter the host's password") and an AWS account's budget check say its keys were never stored.
  Both now say the keychain couldn't be read, and why. While the keychain waits on its prompt, the
  rest of the app keeps running. In a development build, a secrets file that can't be read is an
  error, where saving one host's secret used to erase every other's; it is written whole and
  owner-only from the start.
- **The attack box beside a container lab run as VMs failed on a missing Vagrant box.** On a lab
  deployed "one VM per machine" on this machine, "Start attack box" sent the attack box image
  (`cyberctf/attack-box@sha256:…`) where the runner expected a Vagrant box, and Vagrant Cloud
  answered 404. Among VMs the attack box is now the Kali VM the launcher makes (see Added), and
  the panel calls it an attack VM.
- **Labs made by an earlier version keep working after an update.** A lab's generated files hold
  a run manifest of the version that wrote them, and this version reads manifest version 1 only,
  so a lab left running or paused across the update couldn't be stopped, paused, checked or
  shown, and its old Terraform deployment couldn't be handed to the runner. Its files are now
  generated again for where it runs before any of those, with its instance and the launcher's
  own settings. A lab whose files can't be generated any more (its `isoloom.yml` gone) says to
  remove it and add it again, and that what it still runs is on the Machine page.
- **Sign out says when the keychain kept the session.** A keychain that refused to delete it
  (locked, its unlock prompt dismissed) went unnoticed: the app showed signed out, and the next
  start signed the player in again. Sign out now says it couldn't, and the app stays signed in.
- **An answer to a website launch that came too late says it started nothing.** Approving just
  as the three minutes ran out closed the prompt as if the lab were starting; nothing started and
  nothing said so. The prompt now says the request expired, and it counts down from when the
  launcher stops waiting rather than from when it was shown.
- **The Proxmox server test follows its steps when a credential is named like the provider.**
  The run hides a saved secret's value in every line it logs; a token or password containing
  "proxmox" hid the start of the lines that end each step, and the test showed its first step
  until it finished. Steps are now read from what can't be hidden.
- **Settings shows whether the website really sees this machine.** Every signed-in machine read
  "Online", even with the website agent turned off by the `DisableWebsiteAgent` policy or before
  it had registered. Settings now shows it online, registering, or turned off by the
  organization, and follows it as it changes; the sidebar's online dot on the account follows it
  too.
- **Settings says when it couldn't read something.** A machine check, version or agent read that
  failed looked like one still running ("Checking hypervisors…", "Registering…") for good. It
  now says what failed and why, with a way to check the machine again.
- **A failed quit says so.** "Quit anyway" or "Finish in background" that failed only enabled
  its buttons again; it now says it couldn't quit, and why.
- **The VM test removes a test VM an earlier run left behind.** A test VM left running that
  Vagrant no longer knew (its state lost, as with the app's data at an uninstall) held its disk,
  and every later VM test failed at `vagrant up` ("the file is being used by another process" on
  Hyper-V) until someone removed it by hand. The test now finds it by its name and removes it
  first, on Hyper-V when all its disks are in the test's folder and on VirtualBox when its
  description names that folder; a VM of the same name that is anyone else's is left alone, and
  the test says so. The NSIS uninstaller removes a Hyper-V test VM the same way before it deletes
  the app's folders.
- **Setting the machine up checks it far less often.** The guided setup and the onboarding
  checked the machine every 5 seconds, each check starting `vagrant` twice (a second or two of CPU
  each on Windows) and the WSL probe, and logging a WSL line every time. They now check when they
  open, when their window comes back to the front, after an install, and otherwise once a minute
  (every 5 seconds only while a check is failing). Vagrant's version and plugins are kept 10
  minutes (forgotten when the app installs or removes a tool), the running-VMs scan 30 seconds,
  and the WSL check is logged when its result changes.
- **What the policy turns off isn't offered.** The launch picker offered a cloud account under
  `DisableCloudLaunches`, and every place for a privileged lab under `RefusePrivilegedLabs`, and the
  tool install and remove buttons stayed on under `DisableToolInstalls`; each refused only once
  clicked. The picker now shows those places as refused, with the setting that refuses them (a VM
  lab's "VM" row on this machine too), and the buttons are disabled with a line saying why. Resuming a paused or shut-down lab with a
  privileged machine is refused under `RefusePrivilegedLabs` too, where it used to boot it again.
- **Browsing the launch picker leaves Settings' hypervisor alone.** Picking a hypervisor for a
  container lab's VM in the "Where should the lab run?" dialog, even one then cancelled, made it
  the Settings choice, and the next launch skipped the question. Only "Don't ask again" saves it
  now, with the rest of the path.
- **A UTM start is tried once more when UTM is too busy to answer.** Vagrant's UTM plugin reads
  a VM's forwarded ports through Apple events, and a busy UTM let one time out ("AppleEvent timed
  out (-1712)"), failing the start. That is now taken as passing, like "Application isn't running
  (-600)": the log says so and the start (or the update of a running lab) is tried once more.
- **Removing a server or account says when its secret stays in the keychain.** A keychain that
  refused to delete the host's password or token went unnoticed: the host was removed and its
  secret stayed behind. The secret now goes first, and when it can't, the host stays and the
  page says why.
- **Stopping containers from the Machine page says when Docker couldn't be asked.** A stop of a
  lab's leftover containers that Docker refused to list (its socket denied to this account) read
  as done while they kept running. It now fails with Docker's answer.
- **Signing in or out no longer shows the other state's labs for a moment.** The catalogue and
  the completed labs of before the change stayed on the Labs and Home screens until the new
  catalogue answered; the screens now wait for it.
- **A tool a stop cuts short never outlives the launcher.** The lab engine now asks a tool it
  cuts short to stop (Terraform then saves its state) and gives it time; a deploy worker being
  stopped waits for it, up to 15 seconds, and ends what is left before it exits, and the app
  ends any still stopping when it quits.
- **A cloud-services lab gets the account's region, subscription or project.** The lab's own
  Terraform module was never given where the account works when its provider names none: the AWS
  region (`AWS_REGION`), the Azure subscription, the Google Cloud project and region. They are now
  given from the picked account, unless the lab's `cloud.env` sets them, and a lab brought over
  from an earlier version keeps the region it was applied in.
- **A lab whose state can't be read says why.** When reading a lab's state failed (Docker not
  running, its run record unreadable, its files no longer able to be generated again), the lab
  page went on showing the last state it had read, with no word of it. It now says, at the top,
  that the state couldn't be read and why, until a read succeeds.
- **An update waits for a lab that is stopping or pausing, not only one that is starting.** The
  update install quits every Cyber CTF process, but it waited only for starts, resumes and
  provisioning runs: a Stop (which runs in the app) could be cut off mid-teardown, leaving a cloud
  lab's resources billing. The update and the quit prompt now ask the same rule, which counts
  every lab operation in flight.
- **A Docker install that can't reach Docker's server says so instead of installing the
  distribution's Docker.** On Ubuntu, Debian and their derivatives, any failure of the check of
  Docker's repository (no network, a proxy, a timeout) read as "Docker's apt repository has no
  packages" for the release, and the distribution's older `docker.io` went in. Only an answer that
  the release isn't served does that now; anything else stops, saying download.docker.com couldn't
  be reached.
- **A read that failed is said as one.** When a cloud lab's estimate couldn't be read, the launch
  dialog said "This lab gives no cost estimate" on the click that starts billing; a brief that
  couldn't be read read as "No briefing for this lab yet"; and a Machine page whose list of what
  runs couldn't be read said "Nothing running", dropping the list it had shown. Each now says it
  couldn't read it, and why; the Machine page keeps the list last read.
- **On Linux, Vagrant comes from HashiCorp's repository.** The guided setup installed the
  distribution's Vagrant, which is older than labs need (Debian 13 ships 2.3.8), so every VM lab
  then refused it. Where HashiCorp has no packages for the release, the setup says so and links
  to Vagrant's install page.
- **On Linux, an attack box with the shared folder starts on libvirt.** The libvirt install now
  brings `virtiofsd` where the release packages it; libvirt's shared folders need it, and the
  attack box failed to start without it.
- **On a bare Linux the setup installs curl first.** Debian's minimal image has no curl, so the
  Vagrant install failed saying HashiCorp had no packages for the release, and the other vendor
  installs failed the same way. A vendor repository that can't be reached is now said as such,
  not as a release it doesn't serve, and Vagrant's refusal names Vagrant's install page, not
  Terraform's.
- **The attack box is added with a libvirt lab.** At the end of a launch, the lab page's status
  read and the attack box's ran two `vagrant status` of the same VMs at once; Vagrant refused one
  (its machine index was locked) and the box "couldn't be added with the lab". A run's status is
  now read one read at a time, and no Vagrant runs while an operation holds the run.
- **A cancelled cloud sign-in says it was cancelled, with Retry.** For AWS, Azure and Google
  Cloud, a CLI sign-in the player cancelled read like a failed one, its log left on screen; it
  now hides the log, says "Sign-in cancelled" and offers Retry, while a sign-in that failed keeps
  its log and why.
- **The Azure VM size check tells "not offered in this region" from "refused to your
  subscription".** It names the regions where the size can be had (never the one checked) or,
  for a size refused almost everywhere, the sizes the subscription can use there, and reads each
  list once a session.
- **A hypervisor chosen in Settings or the Machine setup applies in the main window at once.**
  Both are windows of their own, and the main window's header, Machine page and lab list kept the
  choice they had read until it was reopened. They now follow a change made in any window.

### Security

- **The release app no longer carries the GUI test hooks.** Two components the WebDriver tests
  use, one of which starts the lab folder a `localStorage` key names, were mounted in every
  build. They are now built only into a development frontend, or a build made for those tests
  (`NEXT_PUBLIC_WDIO=1`).
- **The development servers listen on this computer alone, and the app's serves its window
  only.** `pnpm dev`, the server `pnpm tauri dev` loads, listened on every network interface, so
  any device on the network could load the interface, Next's dev endpoints and the source maps.
  It now listens on 127.0.0.1 (`devUrl` is `http://127.0.0.1:3206`), and a browser that opens it
  gets a notice instead of a page that crashed on its first Tauri call. The browser preview on
  sample data is its own command, `pnpm dev:web` (127.0.0.1:3207, `?mock`), the only server
  built with the dev mock; Playwright runs against it. A release still has no server: the app
  embeds the static export.
- **Kali's archive keys are checked before a Debian attack VM trusts them.** Where Kali has no VM
  image for the computer's CPU, the attack VM is a Debian VM made Kali; it downloaded Kali's
  archive keyring straight into apt's keyrings, trusted on TLS alone. The keyring is now checked
  against the fingerprints of Kali's archive keys pinned in the launcher, and the set-up stops,
  installing nothing from Kali, when it holds any other key.
- **rustls-webpki 0.103.16** (RUSTSEC-2026-0382: certificate paths through distrusted
  intermediates could be accepted).
- **A chain of symlinks in a lab can no longer reach outside the lab's folder.** Each link in a
  lab's archive or imported folder was judged by its path alone, so two links that each read as
  inside the lab (`sub/a -> ..` and `b -> sub/a/../secret`) together pointed beside it, and a
  lab's files, built into its images and mounted in its machines, could read the app's data. The
  links are now made once the rest of the lab is written, and each is kept only when what it
  resolves to on disk is inside the lab's folder; a link left out is said in the log.

## [1.8.9] — 2026-11-08

### Added

- **A VM lab on this machine gets an attack VM, on QEMU too.** "Start attack box" on a lab
  running as VMs on a local hypervisor now adds an attack VM to the running lab through the
  Isothrum runner, as GNS3 adds a node to a live topology (the runner writes its definition into
  the run's state and boots it alone, through the hook every Vagrantfile Isoloom 1.0.9 writes;
  a spec's own `access` machine is used when it declares one): the panel shows its address on
  the lab network, "Open shell" is `vagrant ssh` into it, Stop destroys it alone with the lab left
  up. Until a box is picked in Settings, the lab's default box for this machine's CPU runs (Kali
  on x86, the Debian cloud image on an Apple Silicon Mac, where Kali's box has no build and
  emulated it is far too slow). On QEMU the lab's controller is no longer offered as the attacker
  in its place.

- **A container lab running in a VM on this machine gets a working attack box.** "Start attack
  box" on a lab in its helper VM (Isoloom's docker-vm, UTM included) now stands the box up as a
  container inside that VM, on the lab's network there, through the Isothrum runner (which
  refused it before: "hot-adding an ad-hoc access VM … isn't supported"); the panel shows its
  address, "Open shell" goes through the VM into it (`vagrant ssh … docker exec …`, with the run's
  state folder, which the in-app and system terminals now pass on), and Stop takes it out. On
  UTM, a hot-add that met UTM's passing "Application isn't running (-600)" is tried once more,
  as a start is.
- **A lab with both forms can run here as one VM per machine.** A container lab whose Isoloom
  spec also has a VM recipe per machine (the backend's `docker` and `vm` flags both set, e.g.
  `supplier-portal-api`) gets a third place in "Where should it run?": "This machine, one VM per
  machine", next to its containers and the one helper VM. It runs through Isoloom's vagrant
  target like a VM lab, on a ready hypervisor that form runs on (not UTM: its Vagrant plugin gives
  a VM no private network, and Isoloom refuses it there); status, stop, pause, shut down and
  provisioning follow the form the lab was started in, whatever the catalogue calls it.

### Fixed

- **"Start attack box" no longer says a running lab on UTM isn't running.** The runner read
  UTM's `started` VM state as unknown, so the box's start found no running target and failed with
  "This lab isn't running. Start it first." two seconds after the lab came up; with the runner's
  fix (`started` reads as running) and a container read in the VM that is tried once more when
  it misses, the box starts on the running lab.
- **The AWS account test confirms the launch permission instead of warning on every account.**
  Its dry run of `ec2 run-instances` used a made-up image id, which AWS refuses as malformed
  before it looks at the permission at all, so a properly signed-in account read "Needs
  attention" with `InvalidAMIID.Malformed`. The dry run now targets the region's latest Amazon
  Linux image (the SSM public parameter; a well-formed unknown id when that can't be read), and
  an answer AWS only gives once the request is authorized counts as the permission passing.
- **"Connect" on the Cloud page's Azure and Google Cloud rows opens the setup on that provider.**
  It opened "Set up cloud provider" at "Choose a cloud provider" with Amazon Web Services picked
  whatever row was clicked. The click is the choice: the setup now skips that step and opens on
  the row's provider, at its tools and sign-in. "Set up cloud provider" at the top keeps the full
  flow.
- **A lab on UTM waits for UTM to be open and answering before `vagrant up`.** Vagrant's UTM
  plugin reads the VM's state and its forwarded ports from the UTM app through Apple events, and
  a UTM not running yet, or one macOS doesn't let Cyber CTF control, failed the start mid-way
  with "Application isn't running (-600)". UTM is now opened first and waited for; an Automation
  refusal is named with its way out.
- **Setup checks the versions of UTM and its Vagrant plugin, not only their presence.** A
  `vagrant_utm` older than 0.2.0 reads as not installed, so setup installs it again (which
  updates it), and a UTM older than 4.6.5 (the oldest the plugin drives) is named as too old.
- **A UTM start is tried once more on UTM's passing "Application isn't running (-600)".** UTM
  answers that to a VM customization right after an import now and then, while it runs and
  answers everything else; the half-created VM is removed and the start runs again, instead of
  failing the lab on a one-off.
- **A container lab in a VM stays known as such after a retried start.** Removing the
  half-created VM of a failed first attempt also forgot that the lab runs in a local VM, so once
  the retry succeeded the page read it as plain Docker: not running, no machines, "Shut down"
  offered, the attack box refusing. Each attempt marks it again; the page and the Deployment
  panel now also say "a VM on this machine" for such a lab, whatever the picker last held.
- **Pause, Resume, Stop and the attack box wait for the lab's own checks instead of failing.**
  The page's periodic status check holds the run for a few seconds, and a Pause clicked meanwhile
  failed with "Another operation on this lab is already in progress". The player's operations now
  wait up to a minute for the run to be free.
- **The Machine page's Setup summary names the hypervisor chosen in Settings.** It named the
  first installed one (QEMU) while the header, the Health view and the labs used UTM.
- **Switching the hypervisor is one click.** The hypervisor chosen in Settings never reached the
  header, which named the first ready one (QEMU before UTM), and the Machine setup's pick wasn't
  saved as the choice at all. Both follow the choice now, and "Where should it run?" carries a
  switch inside its "in a VM" option when several hypervisors are ready; its pick is saved as
  the choice.

## [1.8.8] — 2026-11-07

### Fixed

- **A lab whose launch failed no longer shows as running.** A failed launch can leave a lab's
  machines up; the page then showed the "Running" badge and a full, healthy topology diagram even
  though the deployment had failed. A failed launch now reads as not running for local labs too (it
  was masked only for server and cloud labs), so the page shows "Failed to start", no diagram, and
  routes to the Stop & clean up path.
- **QEMU docker-in-VM labs no longer collide on the helper VM's SSH port.** Bundles Isoloom 1.0.8
  and the Isothrum runner 1.0.4: the QEMU helper VM's SSH forward takes a free host port picked
  ahead of time, and the cloud-docker `AcceptEnv` drop-in directory is created before it is written.

## [1.8.7] — 2026-11-06

### Fixed

- **"VM on this machine" is no longer offered for a container lab on a Hyper-V-only machine.**
  Running a container lab in a VM (docker-in-VM) is not supported on Hyper-V, so offering it there
  only failed at launch; the place now reads as unavailable where Hyper-V is the only hypervisor.

## [1.8.6] — 2026-11-06

### Fixed

- **A container lab runs as a VM on QEMU, not only VirtualBox/VMware/libvirt.** Bundles Isoloom
  1.0.7: the docker-in-VM helper box is now `generic/debian12`, which has a build for every local
  hypervisor, so "VM on this machine" works on a QEMU-only machine. (Not on Hyper-V, which
  Isoloom's docker-in-VM doesn't support: 1.8.7 stopped offering it there.)

## [1.8.5] — 2026-11-06

### Fixed

- **A container lab whose ports are all fixed starts with "the lab's default ports".** Choosing
  that option passed `ISOLOOM_PUBLISH_FIXED`, which an all-fixed lab's manifest did not declare, so
  the start failed with "isn't a param of this manifest". Bundles Isoloom 1.0.6, which declares it
  for any lab that publishes a port.
- **A cloud lab delivers its launch values to the containers.** A cloud start failed with
  `CTF_LAUNCH_TOKEN ... is not set`; Isoloom 1.0.6 now has the cloud VM accept the forwarded values.
- **"VM on this machine" is offered on any ready hypervisor.** A container lab runs as docker-in-VM
  inside a generic helper VM, so it no longer needs its own provider list to include the hypervisor
  you have ready (e.g. QEMU): the place reads as ready and the launch targets it.

### Changed

- **"Where it runs" colours only the icon** of a place you could set up (the label and hint stay
  neutral), the "default ports" warning is one line, and the "connect an account" hint no longer
  shows a literal `{clouds}`.

## [1.8.4] — 2026-11-05

### Fixed

- **The VM self-test now boots on QEMU.** It fetched its test box with `vagrant box add --provider
qemu`, but `generic/alpine319`'s qemu box is a libvirt image mislabeled, so the add failed
  ("Provider of box: libvirt"). The test now adds and lists the box under the libvirt provider for
  QEMU: the vagrant-qemu plugin boots a libvirt box's disk directly, and that box bakes in the
  vagrant user, so the VM comes up with working SSH without cloud-init (which vagrant-qemu does not
  seed). This mirrors how the Isoloom engine runs its QEMU labs.

## [1.8.3] — 2026-11-05

### Added

- **"Where it runs" shows what you could set up.** A place the lab supports but your launcher
  isn't configured for — a server with none connected, a cloud account with none connected, or a
  VM with no local hypervisor installed — now shows in amber with a short hint ("Connect a
  server", "Connect an account", "Install a hypervisor"), distinct from a place the lab can't run
  on at all.

### Changed

- Bundles Isoloom 1.0.5 and Isothrum 1.0.3: a lab run as a VM on this machine now gets a free
  host port picked for each published port instead of its own fixed number, so a lab that
  publishes a privileged port (80/443) starts as a VM without administrator rights and two labs
  that publish the same port no longer collide.

## [1.8.2] — 2026-11-05

### Added

- **The website can tell which launcher each machine runs.** When it registers and on every
  heartbeat, the launcher now reports its own version and the machine's OS (e.g. `macos 15.1`,
  `windows 11`), so an outdated launcher can be spotted. The OS falls back to its family alone
  (`linux`) when its version can't be read.

### Removed

- **"Hosted by Cyber CTF" is gone.** Running a lab hosted by Cyber CTF is no longer offered as a
  place to run it; a lab runs on your own machine, on a server, or in your cloud account.

## [1.8.1] — 2026-11-05

### Fixed

- **A port clash now names what is holding the port.** When a lab can't start because a host
  port is already taken, the message says which program holds it and its process id, so you can
  stop that program and start the lab again.
- **"Retry with random ports" no longer appears for a lab run as a VM on this machine.** A VM
  forwards the lab's fixed ports to this machine, so random ports can't move them; freeing the
  port is the fix. The button also no longer quietly turns a VM start into a plain container one.

## [1.8.0] — 2026-11-05

### Added

- **A lab can be run more than one way, and you choose.** When a lab's spec describes both a
  container form and a VM form, the launcher now offers a place for each — as containers, as one
  VM per machine locally, on a server, or in the cloud — instead of only the single way it was
  published with.

### Fixed

- **The system-requirements line works on every platform.** The `lab_requirements` command was
  missing from the app's permission manifest, so the pre-launch "Needs" panel could fail to load;
  it is now granted. French, Spanish, German, Portuguese (Brazil) and Japanese also gain the
  requirements strings that were English-only.

### Changed

- Bundles Isoloom 1.0.4: a lab's `setup:` step now runs with the project mounted at the same path
  on every target, so one spec sets a dual-form lab up identically as a container or a VM.

## [1.7.0] — 2026-11-03

### Added

- **A lab now shows what it needs to run.** The pre-launch panel gains a "Needs" line with the
  minimum CPU, memory and disk, as a range from the lab's lightest form (its machines as
  containers) to its heaviest (one VM per machine). It is read from the lab's own spec, so it is
  right for each lab.

### Fixed

- **UTM no longer opens on its own.** The running-labs scan asked `utmctl` on every pass, and on
  macOS that launches the UTM app when it isn't already open. It now asks only when UTM is already
  running.
- **Installing QEMU on an Apple Silicon Mac no longer fails** with "unknown or unsupported macOS
  version". Homebrew is updated first, which an older Homebrew on a newer macOS needs before it can
  install anything.

### Changed

- Bundles Isoloom 1.0.3 (per-target resource sizing, behind the new requirements line).

## [1.6.0] — 2026-11-03

### Changed

- **A smoother sign-in.** Signing in now brings the launcher back to the front
  once the browser step is done and resumes whatever asked you to sign in, with
  a real waiting state while it completes. An expired session is called out
  plainly, your account picture is shown once you are in, and the sign-in page
  matches the launcher's own look; the browser tab it opens closes itself.

### Security

- Updated Next.js to 16.4.3.

## [1.5.3] — 2026-10-28

### Fixed

- **The on-demand attack box no longer shows as a second, unnamed "running
  lab" in the sidebar.** The attack box runs as a container named
  `cyberctf-<id>-isoloom-access` (no Compose project), which the sidebar's
  workload scan read as a separate lab id and displayed by its raw id
  (e.g. "51bb8765 96d7 49d6 862c …") instead of grouping it under its lab. It
  now groups correctly, so only the lab itself is listed. The main "Running
  now" panel was never affected.

## [1.5.2] — 2026-10-28

### Changed

- Bundles Isoloom 1.0.2. A lab may now publish a pre-built Docker image it also
  builds (the Compose build+image combo): the launcher uses the published image
  when it can pull it and only builds locally when it cannot, so those labs start
  without a local build. Also brings libvirt boxes for Windows Server 2016/2019,
  so those Windows VM labs deploy on vagrant-libvirt (KVM).

## [1.5.0] — 2026-10-18

First public release: a thin desktop shell over the Isothrum runner.

### Added

- Runs every lab — on the player's own machine (Local), on a server (Server) or
  in a cloud account (Cloud) — through the Isothrum runner. The launcher keeps
  no lab runtime of its own; Isoloom reads each lab and converts it to the right
  infrastructure files, and Isothrum runs them.
- The lab's on-demand attacker box is the runner's access machine, hot-added
  into and removed from a running lab. There is no separate attacker runtime.
- Bundles Isoloom and Isothrum 1.0 and reads the 1.0 spec format only.
- Engine-compatibility gating: a lab is shown only when its format and its
  minimum engine versions match the bundled Isoloom and Isothrum.
- Per-objective flags are delivered to the lab as files, never as environment
  variables.
