//! The commands the webview invokes, registered with Tauri; each window may call only those its
//! capability grants (build.rs, capabilities/). Each is a thin adapter: it turns the webview's
//! arguments and channels into the domain's types and calls the domain's function. The lab and
//! server-host commands live here too (`labs`, `server`, `setup_window`), alongside the rest.
// Tauri builds a command's arguments from the webview's message and hands each over by value: an
// app handle or a window can't be borrowed, so a command that only reads one still takes it.
#![allow(clippy::needless_pass_by_value, reason = "Tauri hands a command its arguments by value")]

mod account;
pub(crate) mod app;
mod cloud;
pub(crate) mod labs;
pub(crate) mod machine;
mod screen;
pub(crate) mod server;
mod settings;
mod setup_window;
mod shared_folder;
mod terminal;
mod tutorial;

use tauri::ipc::Channel;

use crate::AppRuntime;

/// A line sink that sends each line on `logs` (a closed window drops them). An `Fn`, so it also
/// serves where a callback is shared or called through `&`.
fn lines(logs: Channel<String>) -> impl Fn(String) + Send + Sync + 'static {
    move |line| {
        let _ = logs.send(line);
    }
}

/// The app's runtime context (`runtime::Context`): what a command's tools run on, its downloads
/// come from. A cheap clone, so a command keeps it across its awaits.
fn runtime_of<R: tauri::Runtime>(app: &impl tauri::Manager<R>) -> crate::runtime::Context {
    app.state::<crate::runtime::Context>().inner().clone()
}

/// Registers every command the webview invokes.
#[allow(clippy::too_many_lines, reason = "one line per command: a list, not logic")]
pub fn register(builder: tauri::Builder<AppRuntime>) -> tauri::Builder<AppRuntime> {
    builder.invoke_handler(tauri::generate_handler![
        machine::system_check,
        machine::image_download_size,
        machine::docker_use_engine,
        machine::docker_start_engine,
        machine::machine_metrics,
        machine::machine_open_setup,
        machine::machine_restart,
        machine::reopen_at_next_sign_in,
        machine::machine_reboot,
        machine::machine_selftest,
        machine::machine_selftest_prefetch,
        machine::machine_workloads,
        machine::machine_workload_stop,
        machine::machine_storage,
        machine::machine_storage_clean,
        account::auth_login,
        account::auth_login_cancel,
        account::auth_login_device,
        account::auth_status,
        account::auth_logout,
        account::api_query,
        account::agent_info,
        account::confirm_launch,
        machine::install_dependency,
        machine::installed_tools,
        machine::uninstall_dependency,
        cloud::cloud_login,
        cloud::cloud_login_cancel,
        cloud::aws_cli_identity,
        cloud::aws_profiles,
        cloud::aws_login,
        cloud::aws_month_to_date_cost,
        cloud::azure_subscriptions,
        cloud::gcp_account,
        cloud::gcp_billing_accounts,
        cloud::gcp_organizations,
        machine::hyperv_join_admins,
        cloud::oci_config,
        machine::install_vagrant_plugin,
        machine::machine_share_virtualization,
        machine::ovftool_check,
        machine::ovftool_place,
        labs::lab_launch,
        labs::imported_labs,
        labs::lab_launch_local,
        labs::lab_local,
        tutorial::tutorial_start,
        tutorial::tutorial_check,
        tutorial::tutorial_prepare,
        labs::lab_installed,
        labs::lab_remove,
        labs::lab_stop,
        labs::lab_park,
        labs::lab_resume,
        labs::lab_provision,
        labs::lab_status,
        labs::lab_cloud_preview,
        labs::cloud_services_supported,
        labs::lab_requirements,
        labs::lab_placement,
        labs::lab_run_options,
        labs::lab_check,
        labs::lab_tools,
        labs::attack_box_status,
        labs::attack_box_attach,
        labs::attack_box_detach,
        labs::attack_box_sign_in,
        labs::lab_attack_shell,
        terminal::terminal_open,
        terminal::terminal_write,
        terminal::terminal_resize,
        terminal::terminal_close,
        terminal::terminal_window,
        screen::screen_window,
        screen::screen_open_native,
        screen::screen_connect,
        screen::screen_open_rdp,
        screen::screen_password,
        screen::screen_sign_in,
        settings::settings_get,
        settings::settings_change,
        shared_folder::shared_folder_get,
        shared_folder::shared_folder_set,
        shared_folder::shared_folder_open,
        server::server_list,
        server::server_save,
        server::server_save_ssh_key,
        server::server_proxmox_placement,
        server::server_default_ssh_key,
        server::server_remove,
        server::server_set_default,
        server::server_test,
        server::server_public_key,
        server::server_identity,
        server::server_trust_ssh_keys,
        server::server_node_host_keys,
        server::server_trust_node_host_keys,
        server::server_running_labs,
        server::server_capacity,
        server::server_month_to_date_cost,
        server::server_selftest,
        setup_window::server_open_setup,
        labs::busy_labs,
        labs::run_events,
        labs::labs_watch,
        app::restart_app,
        app::linger_quit,
        app::force_quit,
        app::open_settings,
        app::open_log_folder,
        app::save_diagnostics,
        app::managed_settings,
    ])
}

#[cfg(test)]
pub(crate) mod ipc {
    //! The webview's side of the commands in a test: an app with every command registered, its
    //! folders its own (removed when it drops), and a window calling them through Tauri's IPC.

    use serde_json::Value;
    use tauri::http::HeaderMap;
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, get_ipc_response};
    use tauri::webview::InvokeRequest;

    /// The app's own origin, which Tauri trusts: `http://tauri.localhost` on Windows.
    const ORIGIN: &str = if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" };

    /// An app with every command registered and its main window.
    pub(crate) struct Ipc {
        webview: crate::WebviewWindow,
        /// The app, kept for as long as its window calls it.
        _app: tauri::App<crate::AppRuntime>,
        data: std::path::PathBuf,
    }

    impl Ipc {
        pub(crate) fn new() -> Ipc {
            let mut context = tauri::test::mock_context(tauri::test::noop_assets());
            context.config_mut().identifier = format!("com.cyberctf.unit-test.ipc-{}-{}", std::process::id(), rand::random::<u64>());
            let app = super::register(crate::app::services(tauri::test::mock_builder(), crate::testing::context(), crate::testing::account()))
                .build(context)
                .expect("mock app");
            let data = tauri::Manager::path(&app).app_data_dir().expect("app data dir");
            let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default()).build().expect("the main window");
            Ipc { webview, _app: app, data }
        }

        /// What the webview gets calling `cmd` with `args`: its answer, or its error, as JSON.
        pub(crate) fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
            let (callback, error) = (CallbackFn(0), CallbackFn(1));
            let (url, body, invoke_key) = (ORIGIN.parse().expect("the app's origin"), InvokeBody::Json(args), INVOKE_KEY.to_owned());
            let request = InvokeRequest { cmd: cmd.into(), callback, error, url, body, headers: HeaderMap::default(), invoke_key };
            get_ipc_response(&self.webview, request).map(|answer| answer.deserialize::<Value>().expect("a JSON answer"))
        }
    }

    impl Drop for Ipc {
        fn drop(&mut self) {
            crate::store::forget(&self.data);
            let _ = std::fs::remove_dir_all(&self.data);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// The quoted or path-final names between the line starting `start` and the next `end`.
    fn names_between(src: &str, start: &str, end: &str) -> BTreeSet<String> {
        let body = src.split_once(start).map(|(_, rest)| rest).unwrap_or_default();
        let body = body.split_once(end).map(|(list, _)| list).unwrap_or_default();
        body.split(',').map(|n| n.trim().trim_matches('"').rsplit("::").next().unwrap_or_default().to_string()).filter(|n| !n.is_empty()).collect()
    }

    /// build.rs lists the commands the app manifest makes permissions for (each window's
    /// capability is built on them): exactly the ones registered with `generate_handler!`.
    #[test]
    fn the_app_manifest_lists_every_registered_command() {
        let registered = names_between(include_str!("commands.rs"), "generate_handler![", "])");
        let manifest = names_between(include_str!("../build.rs"), "const COMMANDS: &[&str] = &[", "];");
        assert!(registered.len() > 50, "{registered:?}");
        assert_eq!(manifest, registered);
    }

    /// Commands no unit test can call, each with why. Everything else in build.rs's list is
    /// called by name from a test.
    const NOT_UNIT_TESTED: &[(&str, &str)] = &[
        ("restart_app", "restarts this very process"),
        ("open_log_folder", "opens the system's file manager; log_dir is tested"),
        ("lab_requirements", "fetches the spec at the pinned commit (lab_at downloads it); its sizing, lab::requirements, is unit-tested"),
    ];

    /// Whether `code` calls `name(…)` (not `other_name(…)`), or invokes it through Tauri's IPC
    /// (`cmd: "name"`).
    fn calls(code: &str, name: &str) -> bool {
        code.contains(&format!("cmd: \"{name}\""))
            || code.match_indices(name).any(|(at, _)| {
                let before = code[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_');
                !before && code[at + name.len()..].trim_start().starts_with('(')
            })
    }

    /// A command no test calls is one whose argument checks, plumbing and errors nobody checks.
    #[test]
    fn every_command_is_called_by_a_test() {
        let commands = names_between(include_str!("../build.rs"), "const COMMANDS: &[&str] = &[", "];");
        let tests: String = crate::testing::source_scan::crate_sources().into_iter().map(|s| s.tests + "\n").collect();
        let exempt = |c: &str| NOT_UNIT_TESTED.iter().any(|(n, _)| *n == c);
        let untested: Vec<&String> = commands.iter().filter(|c| !exempt(c) && !calls(&tests, c)).collect();
        assert!(untested.is_empty(), "commands no test calls (test them, or add them to NOT_UNIT_TESTED with why): {untested:?}");
        for (name, _) in NOT_UNIT_TESTED {
            assert!(commands.contains(*name), "{name} is no longer a command");
        }
    }

    /// The parameters of command `name` the webview's call gives, in order, each as its name and
    /// type (not the app, a window or the app's state, which Tauri hands it), from its signature
    /// in `src/commands/`.
    fn webview_signature(name: &str) -> Vec<(String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/commands");
        let sources = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs"));
        let signature = sources
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .find_map(|code| code.split_once(&format!("fn {name}(")).map(|(_, rest)| rest.split_once(')').map(|(p, _)| p.to_owned()).unwrap_or_default()))
            .unwrap_or_else(|| panic!("no signature for {name}"));
        let handed = ["AppHandle", "State<", "WebviewWindow", "Window", "Webview"];
        // A comma inside a type's angle brackets (`BTreeMap<String, String>`) doesn't end it.
        let (mut params, mut depth, mut param) = (Vec::new(), 0_i32, String::new());
        for c in signature.chars() {
            match c {
                '<' => depth += 1,
                '>' => depth -= 1,
                ',' if depth == 0 => {
                    params.push(std::mem::take(&mut param));
                    continue;
                }
                _ => {}
            }
            param.push(c);
        }
        params.push(param);
        params
            .iter()
            .filter_map(|p| p.split_once(':'))
            .map(|(n, t)| (n.trim().to_owned(), t.trim().to_owned()))
            .filter(|(_, t)| !handed.iter().any(|h| t.contains(h)))
            .collect()
    }

    /// The parameters command `name` requires of the webview's call: not an optional one.
    fn webview_params(name: &str) -> Vec<String> {
        webview_signature(name).into_iter().filter(|(_, t)| !t.starts_with("Option<")).map(|(n, _)| n).collect()
    }

    /// The name the webview gives parameter `name` under: Tauri's camelCase.
    fn camel(name: &str) -> String {
        let mut parts = name.split('_');
        let first = parts.next().unwrap_or_default().to_owned();
        parts.fold(first, |mut out, part| {
            let mut chars = part.chars();
            out.extend(chars.next().map(|c| c.to_ascii_uppercase()));
            out.push_str(chars.as_str());
            out
        })
    }

    /// A value the webview may give a parameter of type `ty`, for the parameters before the one
    /// a test gets wrong.
    fn a_valid(ty: &str) -> serde_json::Value {
        use serde_json::json;
        match ty {
            _ if ty.starts_with("Option<") => json!(null),
            _ if ty.starts_with("Vec<") => json!([]),
            "String" | "&str" => json!("x"),
            "u16" | "u32" | "u64" => json!(1),
            "bool" => json!(false),
            "Runtime" => json!("DOCKER"),
            // A self-test's kind, a workload's.
            "Kind" | "workloads::WorkloadKind" => json!("docker"),
            "Dependency" => json!("wsl"),
            "ApiOperation" => json!("labs"),
            "Cloud" => json!("azure"),
            "Placement" => json!({ "kind": "docker", "engine": null, "defaultPorts": false }),
            "HostInput" => json!({ "name": "x", "provider": "proxmox", "host": "h", "username": "u" }),
            other => panic!("no valid value for a parameter of type {other}: add one"),
        }
    }

    /// Every command that requires arguments reads them from the webview's call, and refuses one
    /// without them before anything runs: the IPC side of each command, which a call from Rust
    /// never goes through. (A command whose arguments are all optional would run: not called.)
    #[test]
    fn every_command_reads_its_arguments_from_the_webviews_call() {
        let app = super::register(crate::app::services(tauri::test::mock_builder(), crate::testing::context(), crate::testing::account()))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default()).build().unwrap();
        let registered = names_between(include_str!("commands.rs"), "generate_handler![", "])");
        let mut asked = 0;
        for name in &registered {
            if webview_params(name).is_empty() {
                continue;
            }
            asked += 1;
            let request = tauri::webview::InvokeRequest {
                cmd: name.clone(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }.parse().unwrap(),
                body: tauri::ipc::InvokeBody::Json(serde_json::json!({})),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: tauri::test::INVOKE_KEY.to_string(),
            };
            let refused = tauri::test::get_ipc_response(&webview, request).err().map(|e| e.to_string()).unwrap_or_default();
            assert!(refused.contains("missing required key"), "{name} ran without its arguments: {refused:?}");
        }
        assert!(asked > 50, "{asked} commands with arguments");
    }

    /// Every command reads its last parameter from the webview's call too, under its own name:
    /// given the ones before it, one of the wrong type is refused, by name, before anything runs.
    /// (A parameter that takes any JSON value can't be given a wrong one: not asked.)
    #[test]
    fn every_command_reads_its_last_argument_by_name() {
        let ipc = super::ipc::Ipc::new();
        let registered = names_between(include_str!("commands.rs"), "generate_handler![", "])");
        let mut asked = 0;
        for name in &registered {
            let params = webview_signature(name);
            let Some(((last, ty), before)) = params.split_last() else { continue };
            if ty.contains("Value") {
                continue;
            }
            asked += 1;
            let mut args: serde_json::Map<String, serde_json::Value> = before.iter().map(|(n, t)| (camel(n), a_valid(t))).collect();
            // No parameter type here takes a negative fraction.
            args.insert(camel(last), serde_json::json!(-1.5));
            let refused = ipc.invoke(name, serde_json::Value::Object(args)).expect_err(name);
            let refused = refused.as_str().map_or_else(|| refused.to_string(), str::to_owned);
            assert!(refused.contains(&format!("`{}`", camel(last))), "{name} didn't refuse its {last}: {refused}");
        }
        assert!(asked > 50, "{asked} commands with arguments");
    }

    #[test]
    fn a_parameter_is_named_in_camel_case() {
        assert_eq!(camel("lab_id"), "labId");
        assert_eq!(camel("extra_images"), "extraImages");
        assert_eq!(camel("id"), "id");
    }

    /// What opens a window: Tauri's builder, the app's own, and the helpers built on them.
    const OPENS_A_WINDOW: &[&str] = &[
        "WebviewWindowBuilder::new(",
        "WebviewWindowBuilder::from_config(",
        "window::builder(",
        "open_shell(",
        "open_settings_window(",
        "setup_window::open(",
    ];

    /// The synchronous commands in `code` (named after `pub fn`) whose body opens a window.
    fn sync_commands_opening_windows(code: &str) -> Vec<String> {
        code.split("#[tauri::command]")
            .skip(1)
            .filter_map(|after| {
                let item = after.trim_start().lines().skip_while(|l| l.trim_start().starts_with("#[")).collect::<Vec<_>>().join("\n");
                let name = item.strip_prefix("pub fn ")?.split('(').next()?.to_owned();
                let body = item.split("\n}").next().unwrap_or_default();
                OPENS_A_WINDOW.iter().any(|o| body.contains(o)).then_some(name)
            })
            .collect()
    }

    /// A synchronous command runs on the main thread, and a window it opens on Windows waits
    /// for that thread forever: the window stays white (Tauri's docs, wry#583).
    #[test]
    fn every_command_opening_a_window_is_async() {
        let sync: Vec<String> = crate::testing::source_scan::crate_sources().iter().flat_map(|s| sync_commands_opening_windows(&s.code)).collect();
        assert!(sync.is_empty(), "make these commands async: {sync:?}");
    }

    #[test]
    fn a_sync_command_opening_a_window_is_found() {
        let code = "#[tauri::command]\npub fn shell(app: AppHandle) -> Result<()> {\n    window::open_shell(&app)\n}\n\
                    #[tauri::command]\n#[cfg(unix)]\npub fn other(app: AppHandle) {\n    ok()\n}\n\
                    #[tauri::command]\npub async fn settings(app: AppHandle) {\n    open_settings_window(&app)\n}\n";
        assert_eq!(sync_commands_opening_windows(code), ["shell"]);
    }

    #[test]
    fn a_call_is_told_apart_from_a_longer_name() {
        assert!(calls("let x = lab_status (app, id);", "lab_status"));
        assert!(!calls("server_lab_status(app)", "lab_status"));
        assert!(!calls("\"lab_status\",", "lab_status"));
        assert!(calls("InvokeRequest { cmd: \"lab_status\".into(), ..", "lab_status"));
    }
}
