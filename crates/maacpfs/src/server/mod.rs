//! The server (SPEC section 4): one long-running process for all profiles, with maa-webui's HTTP API under
//! `/<slug>/api/...` for each profile, the user selector at `/`, and the page's files.

pub mod app;
pub mod auth;
pub mod catalog;
pub mod config_cli;
pub mod container;
pub mod copilot;
pub mod device;
pub mod doc;
pub mod emulator;
pub mod error;
pub mod facts;
pub mod generated;
pub mod guards;
pub mod install;
pub mod local;
pub mod log;
pub mod migrate;
pub mod names;
pub mod niuza;
pub mod options;
pub mod page;
pub mod profile;
pub mod release;
pub mod render;
pub mod resource;
pub mod run;
pub mod scheduler;
pub mod selfupdate;
pub mod stagedrops;
pub mod stock;
pub mod store;
pub mod update;
pub mod versions;
pub mod waydroid;

use std::path::{Path, PathBuf};

/// The data folder when none is given (SPEC 4.2): `$XDG_DATA_HOME/maacpfs` or `~/.local/share/maacpfs` on Linux; on
/// Windows a `data` folder beside the program when there is one (the portable zip), else
/// `%LOCALAPPDATA%\MaaCPFS\data`, beside the program the installer puts in `%LOCALAPPDATA%\MaaCPFS`; on macOS
/// `~/Library/Application Support/MaaCPFS`.
pub fn default_data() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(beside) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|folder| folder.join("data"))).filter(|folder| folder.is_dir()) {
            return beside;
        }
        if let Some(folder) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(folder).join("MaaCPFS").join("data");
        }
    }
    if let Some(folder) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute()) {
        return folder.join("maacpfs");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "macos") { home.join("Library/Application Support/MaaCPFS") } else { home.join(".local/share/maacpfs") }
}

/// Runs the server until it is stopped. `host` and `port`, when given, take the place of `server.json`'s. True when
/// it should start again: after the program's own update, or to take changed settings (`/local/api/restart`).
pub async fn serve(data: &Path, host: Option<String>, port: Option<u16>, web: Option<PathBuf>) -> anyhow::Result<bool> {
    std::fs::create_dir_all(data)?;
    let mut settings = app::ServerSettings::load(&data.join("server.json"));
    if let Some(host) = host {
        settings.host = host;
    }
    if let Some(port) = port {
        settings.port = port;
    }
    let address = format!("{}:{}", settings.host, settings.port);
    let app = app::App::open(data, settings, web);
    device::set_tools(data.join("tools"));
    selfupdate::after_start(data);
    if !page::multi_user(data) {
        app.single_profile().await;
    }
    // The program's own releases, once a day from the start, whether or not MaaCore updates by itself (SPEC 12): one
    // request to GitHub with the ETag of the last answer; a younger check is kept as it is.
    let checker = app.clone();
    tokio::spawn(async move {
        loop {
            app::check_release(&checker, Some(std::time::Duration::from_secs(24 * 3600))).await;
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });
    // A planned stop of a device's container that came due while the server was down: one delay from now.
    for profile in app.listed() {
        let config = profile.store.lock().await.config().clone();
        container::after_restart(&profile, &config);
    }
    let listener = tokio::net::TcpListener::bind(&address).await?;
    tokio::spawn(scheduler::run(app.clone()));
    eprintln!("MaaCPFS serves {} profiles on http://{address}/", app.profiles.read().expect("profiles lock").len());
    let (shutdown, quitting, restarting) = (app.shutdown.clone(), app.clone(), app.clone());
    axum::serve(listener, app::router(app).into_make_service_with_connect_info::<std::net::SocketAddr>())
        .with_graceful_shutdown(async move {
            tokio::select! {
                () = stop_signal() => {}
                () = quitting.quit.notified() => {}
            }
            eprintln!("MaaCPFS is shutting down");
            shutdown.send_replace(true);
        })
        .await?;
    Ok(restarting.restart.load(std::sync::atomic::Ordering::SeqCst))
}

/// Ctrl+C, or SIGTERM as systemd stops a service.
async fn stop_signal() {
    #[cfg(unix)]
    {
        let terminate = async {
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(mut signal) => {
                    signal.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            () = terminate => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
