//! What the server and a worker say to each other (SPEC 3.2).
//!
//! The server writes a [`RunFile`], opens a loopback port and starts `maacpfs worker <run file>`. The worker connects,
//! names itself with the token of the file, and from then on both sides send one JSON object a line.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Everything a worker needs for one run. It holds the token, so only the user may read the file, and the worker
/// removes it once it is read.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunFile {
    /// The server's loopback address for this run, `127.0.0.1:<port>`.
    pub channel: String,
    pub token: String,
    #[serde(flatten)]
    pub plan: Plan,
}

/// What is run, and with what.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    #[serde(default)]
    pub mode: Mode,
    /// The MaaCore library file.
    pub library: PathBuf,
    /// MaaCore's user folder: its log and caches.
    pub user_dir: PathBuf,
    /// The GPU for OCR (an index, or a selector such as `webgpu:0`); `None`: the CPU.
    #[serde(default)]
    pub gpu_ocr: Option<String>,
    /// The parents of the `resource` folders, in the order to load them.
    pub resources: Vec<PathBuf>,
    #[serde(default)]
    pub options: InstanceOptions,
    pub connection: Connection,
    #[serde(default)]
    pub tasks: Vec<Task>,
    /// What follows the tasks, unless the run was stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<After>,
    /// Once the tasks have ended, wait for the server's word before `after` (the script after a run).
    #[serde(default)]
    pub hold: bool,
    /// How often the server may mend the connection (adb) when the device does not answer, each followed by one more try.
    #[serde(default)]
    pub reconnects: u32,
    /// A run of the list: the look for a popup left open goes before its tasks (`clears_before` in the worker). Not in a
    /// run started by hand for one thing, where the user has the screen in front of them.
    #[serde(default)]
    pub looks: bool,
}

/// 完成后 as far as MaaCore does it: once all tasks have ended, as MAA's GUI does, not as one more task of the list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct After {
    /// Nothing of it when a task had an error.
    pub skip_on_error: bool,
    /// The device's home screen.
    pub home: bool,
    /// A task that closes the game.
    pub close: Option<Task>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Run the tasks, then end.
    #[default]
    Run,
    /// Connect, run nothing, answer `screencap` and `click` until the channel closes (SPEC 5.4).
    View,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceOptions {
    pub touch_mode: Option<String>,
    pub deployment_with_pause: Option<bool>,
    pub adb_lite_enabled: Option<bool>,
    pub kill_adb_on_exit: Option<bool>,
    pub client_type: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Connection {
    Adb {
        adb_path: String,
        address: String,
        config: String,
        /// The screenshot modes of MuMu and LDPlayer: the name MaaCore knows them by and their settings.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        extras: Option<Extras>,
    },
    PlayCover {
        address: String,
        config: String,
    },
    /// The game's own Windows client, by its window handle.
    Window {
        window: u64,
        screencap: u64,
        mouse: u64,
        keyboard: u64,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Extras {
    pub name: String,
    pub settings: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    /// The server's own id of the task.
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// The name the user gave it; empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub params: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum FromWorker {
    /// The first message.
    Hello {
        token: String,
    },
    /// Library and resources are loaded. `patch`: the number of our patch, 0 for MaaCore as MAA publishes it;
    /// `level`: what that patch can do (`Library::level`).
    Ready {
        core: String,
        patch: u32,
        #[serde(default)]
        level: u32,
    },
    Connected {
        uuid: String,
    },
    /// Something before the run failed; the exit code says which step.
    Failed {
        why: String,
    },
    /// MaaCore's number for a task of the list.
    Appended {
        id: String,
        task_id: i32,
    },
    /// A callback of MaaCore, its JSON untouched.
    Msg {
        code: i32,
        details: Value,
    },
    /// The device does not answer, and the plan allows another try: `GoOn` when the server has done what it can.
    NoConnection,
    /// The tasks have ended and the plan (or `Finish`) said to hold: `GoOn` starts what follows them.
    TasksEnded,
    /// The answer to `screencap`, base64; `None` when there is no picture.
    Image {
        png: Option<String>,
    },
    /// All is done, the worker is about to exit.
    End {
        ok: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ToWorker {
    /// The server knows the worker's process and has it under control: begin. Before that the worker starts nothing, so
    /// no process of its own can escape a stop or a pause.
    Go,
    Stop,
    /// The answer to `NoConnection` and `TasksEnded`.
    GoOn,
    /// End the tasks now, as if the list were done (the time limit of a run): `after` then follows, or not.
    Finish {
        hold: bool,
        after: bool,
    },
    /// In a run: MaaCore's latest picture. In a view: a new one.
    Screencap,
    Click {
        x: i32,
        y: i32,
    },
}

/// The worker's exit codes.
pub mod exit {
    pub const DONE: i32 = 0;
    /// A task ended with an error.
    pub const TASK_ERROR: i32 = 1;
    pub const NO_CONNECTION: i32 = 2;
    /// The library, a resource or a task was refused.
    pub const NOT_LOADED: i32 = 3;
    pub const STOPPED: i32 = 4;
    /// The run file or the channel to the server is unusable.
    pub const NO_SERVER: i32 = 5;
}

/// `AsstMsg` of MaaCore.
pub mod msg {
    pub const INIT_FAILED: i32 = 1;
    pub const CONNECTION_INFO: i32 = 2;
    pub const ALL_TASKS_COMPLETED: i32 = 3;
    pub const TASK_CHAIN_ERROR: i32 = 10000;
    pub const TASK_CHAIN_START: i32 = 10001;
    pub const TASK_CHAIN_COMPLETED: i32 = 10002;
    pub const TASK_CHAIN_STOPPED: i32 = 10004;
    pub const SUB_TASK_ERROR: i32 = 20000;
    pub const SUB_TASK_START: i32 = 20001;
    pub const SUB_TASK_EXTRA_INFO: i32 = 20003;
    pub const REPORT_REQUEST: i32 = 30000;
}
