//! The command line: `maacpfs serve`, `config`, `migrate`, `run`, `core`, and the hidden `worker` and `ocr-test` the
//! server starts.

use std::{io::Write, path::PathBuf, process::ExitCode};

use crate::{
    engine::{self, Event, Options, Run},
    import,
    lines::Line,
    worker,
};
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use jiff::ZonedDateTime;
use tokio::io::{AsyncBufReadExt, BufReader};

/// MaaCPFS: a local server, an app and a remote web page around MaaCore.
#[derive(Parser)]
#[command(name = "maacpfs", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run one list of tasks; started by the server, never by hand.
    #[command(hide = true)]
    Worker { run_file: PathBuf },
    /// MaaCore reads its test pictures (设置 → 测试 OCR 兼容性); started by the server, never by hand.
    #[command(hide = true)]
    OcrTest { request_file: PathBuf },
    /// Run the list of a maa-cli config folder, as maa-webui writes it, without maa-cli.
    ///
    /// While it runs, a line on the standard input is a command: `pause`, `resume`, `stop`, `click <x> <y>`,
    /// `screencap <file>`.
    Run {
        /// The folder with `profiles/default.json` and `tasks/run.json`.
        #[arg(long)]
        maa_config: PathBuf,
        /// maa-cli's data folder with MaaCore and its resources.
        #[arg(long)]
        maa_data: PathBuf,
        /// maa-cli's cache folder with the tasks that change between releases.
        #[arg(long)]
        maa_cache: PathBuf,
        /// The folder for MaaCore's log and caches.
        #[arg(long)]
        state: PathBuf,
        /// Run only the tasks of this type or name; may be given several times.
        #[arg(long)]
        only: Vec<String>,
        /// Write every callback of MaaCore to this file, a JSON array `[number, details]` a line.
        #[arg(long)]
        record: Option<PathBuf>,
    },
    /// The version of a MaaCore library and the number of our patch in it.
    Core { library: PathBuf },
    /// Take over a maa-webui checkout: its instances become profiles, its gateway's address and options go into
    /// server.json, all timers arrive switched off. Nothing in the checkout is changed.
    Migrate {
        /// The maa-webui checkout (the folder with local.env).
        checkout: PathBuf,
        /// The data folder to fill; it must not be in use. Default: the system's place for it.
        #[arg(long)]
        data: Option<PathBuf>,
        /// Use MaaCore as maa-cli installed it, in place, through links (Linux and macOS).
        #[arg(long)]
        adopt_core: bool,
        /// maa-cli's data folder, for --adopt-core; default: ~/.local/share/maa.
        #[arg(long)]
        maa_data: Option<PathBuf>,
    },
    /// The local settings without the app (server.json): through the running server when there is one.
    Config {
        /// The data folder; default: the system's place for it.
        #[arg(long, global = true)]
        data: Option<PathBuf>,
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
    /// The server: every profile's page and API, the user selector at `/`.
    Serve {
        /// The data folder (profiles, settings, logs); default: the system's place for it.
        #[arg(long)]
        data: Option<PathBuf>,
        /// The address to listen on, instead of the one in `server.json` (default 127.0.0.1).
        #[arg(long)]
        host: Option<String>,
        /// The port, instead of the one in `server.json` (default 6001).
        #[arg(long)]
        port: Option<u16>,
        /// The page's built files (`web/dist`).
        #[arg(long)]
        web: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// The settings, the LAN addresses and whether a password is set.
    Show,
    /// One setting: host, port, allowed_hosts, main, docker, waydroid, systemd_run, containers, activity_url,
    /// copilot_url or stage_table_urls. The value is JSON when it parses as JSON, else text; `null` removes it.
    Set { key: String, value: String },
    /// The page's password, read as one line from the standard input; `--remove` takes it away.
    Password {
        #[arg(long)]
        remove: bool,
    },
}

/// The command line of `maacpfs`, and of the app when it is started with arguments.
pub fn main() -> Result<ExitCode> {
    match Cli::parse().command {
        // Without the async runtime: MaaCore has threads of its own.
        Command::Worker { run_file } => worker::leave(worker::run(&run_file)),
        // It ends as a worker does: MaaCore is loaded in it too.
        Command::OcrTest { request_file } => worker::leave(crate::ocrtest::child(&request_file)),
        Command::Core { library } => {
            let library = unsafe { maacpfs_core::Library::load(&library) }?;
            println!("MaaCore {}", crate::server::install::full_version(&library.version(), Some(library.patch())));
            Ok(ExitCode::SUCCESS)
        }
        Command::Migrate { checkout, data, adopt_core, maa_data } => {
            let data = data.unwrap_or_else(crate::server::default_data);
            let maa_data = maa_data.unwrap_or_else(|| {
                let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute()).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
                base.join("maa")
            });
            let checkout = std::path::absolute(checkout)?;
            for line in crate::server::migrate::migrate(&checkout, &std::path::absolute(&data)?, adopt_core.then_some(maa_data.as_path()))? {
                println!("{line}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Config { data, action } => {
            use crate::server::config_cli;
            let data = data.unwrap_or_else(crate::server::default_data);
            let said = match action.unwrap_or(ConfigAction::Show) {
                ConfigAction::Show => config_cli::show(&data)?,
                ConfigAction::Set { key, value } => config_cli::set(&data, &key, config_cli::parse_value(&value))?,
                ConfigAction::Password { remove } => config_cli::password(&data, remove)?,
            };
            println!("{said}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Serve { data, host, port, web } => {
            let data = data.unwrap_or_else(crate::server::default_data);
            // Taken now: once the update has moved this program aside, the system names the moved file. In an
            // AppImage the image itself, not the program in it.
            let program = match std::env::var_os("APPIMAGE") {
                Some(image) => PathBuf::from(image),
                None => std::env::current_exe().context("the path of this program")?,
            };
            let restart = tokio::runtime::Runtime::new()?.block_on(crate::server::serve(&data, host, port, web))?;
            if let Some(setup) = restart.then(|| crate::server::selfupdate::installer_waiting(&data)).flatten() {
                // Windows, installed: the new installer replaces this program and starts the app.
                crate::server::selfupdate::run_installer(&setup, true).context("cannot start the installer")?;
            } else if restart {
                // The program's own update put the new program in place: it takes this one's place, same arguments.
                let arguments: Vec<_> = std::env::args_os().skip(1).collect();
                #[cfg(unix)]
                {
                    use std::os::unix::process::CommandExt;
                    let error = std::process::Command::new(&program).args(&arguments).exec();
                    anyhow::bail!("cannot start the new program: {error}");
                }
                #[cfg(not(unix))]
                {
                    std::process::Command::new(&program).args(&arguments).spawn().context("cannot start the new program")?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Run { maa_config, maa_data, maa_cache, state, only, record } => {
            let state = std::path::absolute(state)?;
            let installation = import::installation(&std::path::absolute(maa_data)?, &std::path::absolute(maa_cache)?);
            let plan = import::plan(&std::path::absolute(maa_config)?, &installation, state.clone(), &only)?;
            let options = Options::new(std::env::current_exe().context("the path of this program")?, state.join("run"));
            let record = record.map(std::fs::File::create).transpose()?;
            tokio::runtime::Runtime::new()?.block_on(run(plan, options, record))
        }
    }
}

async fn run(plan: crate::protocol::Plan, options: Options, mut record: Option<std::fs::File>) -> Result<ExitCode> {
    let (run, mut events) = engine::start(plan, options).await?;
    let mut input = BufReader::new(tokio::io::stdin()).lines();
    let mut listening = true;
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Some(Event::Line(line)) => print(&line),
                Some(Event::Message { code, details }) => {
                    if let Some(file) = &mut record {
                        writeln!(file, "{}", serde_json::json!([code, details]))?;
                    }
                }
                Some(Event::Ended(ended)) => {
                    // The standard input may still be read by a thread that never ends.
                    std::process::exit(ended.code.unwrap_or(1));
                }
                Some(_) => {}
                None => return Ok(ExitCode::FAILURE),
            },
            line = input.next_line(), if listening => match line {
                Ok(Some(line)) => command(&run, &line).await,
                _ => listening = false,
            },
            _ = tokio::signal::ctrl_c() => run.stop(),
        }
    }
}

async fn command(run: &Run, line: &str) {
    match line.split_whitespace().collect::<Vec<_>>()[..] {
        ["pause"] => {
            if let Err(why) = run.pause().await {
                print(&Line::warn(format!("cannot pause: {why}")));
            }
        }
        ["resume"] => run.resume().await,
        ["stop"] => run.stop(),
        ["click", x, y] => {
            if let (Ok(x), Ok(y)) = (x.parse(), y.parse()) {
                run.click(x, y);
            }
        }
        ["screencap", file] => match run.screencap().await {
            Some(png) => print(&Line::info(format!("screencap: {} bytes, {:?}", png.len(), std::fs::write(file, &png)))),
            None => print(&Line::warn("no picture")),
        },
        _ => print(&Line::warn(format!("unknown command: {line}"))),
    }
}

fn print(line: &Line) {
    println!("{} {:<5} {}", ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S%:z"), format!("{:?}", line.level).to_uppercase(), line.text);
}
