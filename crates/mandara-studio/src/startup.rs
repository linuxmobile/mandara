//! Studio's startup: the window, its config mirror and the single-instance socket.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context as _, Result};
use gpui::App;
use mandara_config::{ShellConfig, TypographyConfig, paths};

/// Studio's typography: what the person chose (a Studio Look or the shared
/// type settings), or the bundled expressive face when nothing is chosen.
/// Only the live view is defaulted; the config is never rewritten.
fn studio_typography(cfg: &ShellConfig) -> TypographyConfig {
    let mut typography = cfg.studio_typography().clone();
    if typography.studio_font.trim().is_empty() {
        typography.studio_font = mandara_ui::fonts::GOOGLE_SANS_FLEX.to_string();
    }
    typography
}

/// The socket a second `mandara studio` hands its section to.
fn studio_socket() -> PathBuf {
    paths::ipc_socket().with_file_name("mandara-studio.sock")
}

/// Longest Studio section request.
const STUDIO_REQUEST_BYTES: usize = 4096;
/// A Studio client has this long, in total, to send its section.
const STUDIO_REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
/// A second Studio waits this long for the first to start listening.
const STUDIO_STARTUP_WAIT: Duration = Duration::from_secs(5);
/// How often a second `mandara studio` asks the starting one whether it is
/// listening yet: fast enough to feel instant, slow enough to cost nothing
/// while a cold start brings up the GPU.
const STUDIO_STARTUP_POLL: Duration = Duration::from_millis(50);

/// Hands `section` to a Studio that is already listening; false if none is.
fn send_to_running_studio(sock: &std::path::Path, section: &str) -> bool {
    use std::io::Write as _;
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(sock) else { return false };
    let _ = stream.set_write_timeout(Some(STUDIO_REQUEST_TIMEOUT));
    stream.write_all(format!("{section}\n").as_bytes()).is_ok()
}

/// Startup step spans under `MANDARA_FRAME_STATS`: the step's span and the
/// total since [`run`] was entered, in milliseconds.
fn mark(started: std::time::Instant, last: &std::cell::Cell<std::time::Instant>, label: &str) {
    let now = std::time::Instant::now();
    if mandara_greeter::pacing::enabled() {
        tracing::info!(
            "studio start: {label} +{:.1} ms (total {:.1} ms)",
            now.duration_since(last.get()).as_secs_f64() * 1000.0,
            now.duration_since(started).as_secs_f64() * 1000.0
        );
    }
    last.set(now);
}

/// Opens Studio: the window, its config mirror and the single-instance socket.
///
/// This is `mandara studio`'s body, here rather than in the shell so the shell
/// binary does not link Studio (docs/architecture/binaries.md). `demo` seeds
/// Studio's demo data before the window opens.
pub fn run(section: Option<String>, demo: bool) -> Result<()> {
    mandara_shell::alloc::init();
    mandara_shell::init_logging();
    let started = std::time::Instant::now();
    let last = std::cell::Cell::new(started);
    mark(started, &last, "entered run");
    if demo {
        crate::app::set_users_demo();
        crate::app::set_time_demo();
    }
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        anyhow::bail!("Mandara Studio requires a Wayland session (WAYLAND_DISPLAY is not set)");
    }
    // Single instance: hand the section to a running Studio and exit.
    let sock = studio_socket();
    if send_to_running_studio(&sock, section.as_deref().unwrap_or_default()) {
        return Ok(());
    }
    // Only the holder of this lock removes and binds the socket, so two
    // Studios starting together cannot both bind it. It is held until exit.
    let lock_path = sock.with_extension("lock");
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).with_context(|| format!("opening {}", lock_path.display()))?;
    if lock.try_lock().is_err() {
        // Another Studio is starting up: it takes the section once it listens.
        let deadline = std::time::Instant::now() + STUDIO_STARTUP_WAIT;
        while std::time::Instant::now() < deadline {
            if send_to_running_studio(&sock, section.as_deref().unwrap_or_default()) {
                return Ok(());
            }
            std::thread::sleep(STUDIO_STARTUP_POLL);
        }
        anyhow::bail!("another Mandara Studio is starting but is not answering ({})", sock.display());
    }
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).with_context(|| format!("binding {}", sock.display()))?;
    std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600)).with_context(|| format!("restricting {}", sock.display()))?;
    let (show_tx, show_rx) = async_channel::unbounded::<String>();
    std::thread::Builder::new().name("mandara-studio-ipc".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            // A client that never finishes its line loses its turn, it does
            // not hold up the next `mandara studio <section>`.
            let section = match mandara_shell::ipc::read_line_bounded(&stream, STUDIO_REQUEST_BYTES, STUDIO_REQUEST_TIMEOUT) {
                Ok(section) => section,
                Err(err) => {
                    tracing::debug!("studio ipc client: {err:#}");
                    continue;
                }
            };
            if show_tx.send_blocking(section.trim().to_string()).is_err() {
                break;
            }
        }
    })?;

    let store = mandara_config::ConfigStore::open_default().context("opening config")?;
    mark(started, &last, "config opened");
    let watcher = store.watch(mandara_shell::CONFIG_WATCH_DEBOUNCE).context("watching config")?;
    // Studio hands heavy pages back when you leave them, and some of that
    // memory is freed after the page's own trim ran: the periodic check
    // returns it too, as it does for the shell.
    mandara_shell::alloc::start_upkeep();
    mark(started, &last, "config watcher started");
    let shell_sock = paths::ipc_socket();
    // Whether the shell answers decides who saves the config. Asked off the
    // startup path (a hung shell would otherwise hold the window back for the
    // whole IPC timeout); until it answers Studio saves edits itself, which
    // is harmless (the shell ignores a file identical to its own).
    let shell_alive = Arc::new(AtomicBool::new(false));
    {
        let alive = shell_alive.clone();
        let sock = shell_sock.clone();
        std::thread::Builder::new().name("mandara-studio-ping".into()).spawn(move || {
            alive.store(mandara_shell::ipc::send(&sock, &["ping".to_string()]).is_ok_and(|r| r.ok), Ordering::Relaxed);
        })?;
    }

    let mirror = mandara_shell::config_mirror::Mirror::start(shell_sock.clone(), shell_alive.clone())?;
    mark(started, &last, "config mirror started");

    let studio_ui = crate::ui_state::load();
    mark(started, &last, "ui state loaded");
    let registry = mandara_shell::build_registry();
    mark(started, &last, "plugin registry built");

    mark(started, &last, "reached gpui run closure");
    mandara_shell::application().with_assets(mandara_ui::MandaraAssets).run(move |cx: &mut App| {
        mandara_core::set_build_info(cx, mandara_shell::build_info());
        let cfg = store.snapshot();
        cx.set_global(mandara_ui::Fonts::resolve(&studio_typography(&cfg), cx));
        mark(started, &last, "fonts resolved");
        cx.set_global(registry);
        let (config, _shell) = mandara_ui::init_state(store, cx);
        mark(started, &last, "state initialized (theme)");
        mandara_ui::icon_theme::set_theme_override(mandara_ui::dux_icons::effective_icon_theme(&cfg));
        let mut typography = studio_typography(&cfg);
        cx.observe(&config, move |config, cx| {
            mandara_ui::icon_theme::set_theme_override(mandara_ui::dux_icons::effective_icon_theme(config.read(cx).get()));
            let next = studio_typography(config.read(cx).get());
            if next != typography {
                cx.set_global(mandara_ui::Fonts::resolve(&next, cx));
                typography = next;
                cx.refresh_windows();
            }
        })
        .detach();

        // Every edit goes to the shell; when it's down, Studio saves itself.
        cx.set_global(mandara_ui::state::ConfigMirror(std::rc::Rc::new(move |before, after| mirror.queue(before, after))));
        let pid_sock = shell_sock.clone();
        let pid_alive = shell_alive.clone();
        cx.set_global(crate::ShellLink(Arc::new(move || {
            let response = mandara_shell::ipc::send(&pid_sock, &["info".to_string()]).ok().filter(|r| r.ok);
            pid_alive.store(response.is_some(), Ordering::Relaxed);
            response?.data?.get("pid")?.as_u64().map(|p| p as u32)
        })));

        let ipc_sock = shell_sock.clone();
        cx.set_global(crate::ShellIpc(Arc::new(move |args| match mandara_shell::ipc::send(&ipc_sock, &args) {
            Ok(r) if r.ok => Ok(()),
            Ok(r) => Err(r.error.unwrap_or_default()),
            Err(e) => Err(format!("{e:#}")),
        })));
        let query_sock = shell_sock.clone();
        mandara_shell::plugin_relay::connect(shell_sock.clone(), cx);
        cx.set_global(crate::ShellQuery(Arc::new(move |args| match mandara_shell::ipc::send(&query_sock, &args) {
            Ok(r) if r.ok => Ok(r.data.unwrap_or(serde_json::Value::Null)),
            Ok(r) => Err(crate::QueryError::Failed(
                        r.error.unwrap_or_default(),
                    )),
            Err(error) => {
                        let unavailable =
                            error.downcast_ref::<std::io::Error>().is_some_and(|error| {
                                matches!(
                                    error.kind(),
                                    std::io::ErrorKind::NotFound
                                        | std::io::ErrorKind::ConnectionRefused
                                )
                            });
                        let message = format!("{error:#}");
                        Err(if unavailable {
                            crate::QueryError::Unavailable(message)
                        } else {
                            crate::QueryError::Failed(message)
                        })
                    }
                },
            )));

        mark(started, &last, "shell hooks installed (plugin relay)");
        crate::run(section.as_deref(), studio_ui, cx);
        mark(started, &last, "window opened (crate::run returned)");

        let changes = watcher.receiver();
        cx.spawn(async move |cx| {
            let mut watcher = watcher;
            while changes.recv().await.is_ok() {
                    watcher = mandara_services::runtime::unblock(move || {
                        if let Err(error) = watcher.refresh() {
                            tracing::warn!("watching config links: {error:#}");
                        }
                        watcher
                    })
                    .await;
                    let task = cx.update(mandara_ui::reload_config_from_disk);
                    let _ = task.await;
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            while let Ok(section) = show_rx.recv().await {
                cx.update(|cx| {
                        crate::open_at((!section.is_empty()).then_some(section.as_str()), cx)
                    });
            }
        })
        .detach();
    });
    crate::ui_state::flush();
    let _ = std::fs::remove_file(studio_socket());
    Ok(())
}
