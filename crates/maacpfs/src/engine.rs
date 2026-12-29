//! One run, seen from the server: start a worker, follow it, pause it, stop it (SPEC 3.2).

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use jiff::ZonedDateTime;
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream, tcp::OwnedWriteHalf},
    process::{Child, Command},
    sync::{mpsc, oneshot, watch},
    time::{Instant, sleep_until, timeout, timeout_at},
};

use crate::{
    lines::{Line, Outcome, Reader},
    platform::ProcessTree,
    protocol::{FromWorker, Plan, RunFile, Task, ToWorker, exit},
};

#[derive(Clone, Debug)]
pub struct Options {
    /// This program: the worker is `<program> worker <run file>`.
    pub program: PathBuf,
    /// Where the run file is written. Only the user may read this folder.
    pub run_dir: PathBuf,
    /// How long the worker may take to connect to the server.
    pub start_limit: Duration,
    /// How long a worker may take to stop, or to exit after its last message, before everything it started is ended.
    pub stop_limit: Duration,
    /// How long a pause lasts at most.
    pub pause_limit: Duration,
    /// How long to wait for the rest of the output and for reports under way once the worker has exited.
    pub drain_limit: Duration,
}

impl Options {
    pub fn new(program: PathBuf, run_dir: PathBuf) -> Self {
        Self { program, run_dir, start_limit: Duration::from_secs(15), stop_limit: Duration::from_secs(20), pause_limit: Duration::from_secs(300), drain_limit: Duration::from_secs(10) }
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Line(Line),
    /// MaaCore is loaded; `patch` is the number of our patch, 0 for MaaCore as MAA publishes it, and `level` what it
    /// can do.
    Ready {
        core: String,
        patch: u32,
        level: u32,
    },
    Connected {
        uuid: String,
    },
    Appended {
        id: String,
        task_id: i32,
    },
    /// A callback of MaaCore.
    Message {
        code: i32,
        details: Value,
    },
    /// The device does not answer and the plan allows another try: [`Run::go_on`] once something was done about it.
    NoConnection,
    /// The tasks have ended and the worker holds: [`Run::go_on`] starts what follows them.
    TasksEnded,
    /// The last event.
    Ended(Ended),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended {
    /// `None`: ended by a signal, or never started.
    pub code: Option<i32>,
    /// Whether the run was asked to stop.
    pub stopped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Running,
    Stopping,
    Ended,
}

#[derive(Clone, Debug)]
pub struct Status {
    pub phase: Phase,
    /// While paused: when the run continues by itself.
    pub paused: Option<Pause>,
}

#[derive(Clone, Debug)]
pub struct Pause {
    pub until: Instant,
    pub at: ZonedDateTime,
}

enum Control {
    Stop,
    GoOn,
    Finish { hold: bool, after: bool },
    Pause(oneshot::Sender<Result<(), &'static str>>),
    Resume(oneshot::Sender<()>),
    Screencap(oneshot::Sender<Option<Vec<u8>>>),
    Click(i32, i32),
}

/// A run under way. Dropping it does not end the run.
#[derive(Clone)]
pub struct Run {
    control: mpsc::UnboundedSender<Control>,
    status: watch::Receiver<Status>,
}

impl Run {
    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }

    /// The status as it changes: the phase, and a pause as it begins and ends.
    pub fn watch(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }

    /// Ask MaaCore to stop. A paused run continues first. After `stop_limit` the worker is ended.
    pub fn stop(&self) {
        let _ = self.control.send(Control::Stop);
    }

    /// The answer to [`Event::NoConnection`] and [`Event::TasksEnded`].
    pub fn go_on(&self) {
        let _ = self.control.send(Control::GoOn);
    }

    /// End the tasks as if the list were done: with `hold` [`Event::TasksEnded`] follows, with `after` what the plan has
    /// for the time after the tasks. A paused run continues first.
    pub fn finish(&self, hold: bool, after: bool) {
        let _ = self.control.send(Control::Finish { hold, after });
    }

    /// Freeze the worker and what it started. Again while paused: nothing changes, the end stays.
    pub async fn pause(&self) -> Result<(), &'static str> {
        let (sender, answer) = oneshot::channel();
        let _ = self.control.send(Control::Pause(sender));
        answer.await.unwrap_or(Err("no task is running"))
    }

    pub async fn resume(&self) {
        let (sender, answer) = oneshot::channel();
        let _ = self.control.send(Control::Resume(sender));
        let _ = answer.await;
    }

    /// The picture MaaCore took last, or a new one from a view, as PNG. `None` while paused or without a picture.
    pub async fn screencap(&self) -> Option<Vec<u8>> {
        let (sender, answer) = oneshot::channel();
        let _ = self.control.send(Control::Screencap(sender));
        answer.await.ok().flatten()
    }

    pub fn click(&self, x: i32, y: i32) {
        let _ = self.control.send(Control::Click(x, y));
    }
}

/// Start a worker for this plan. Its events end with [`Event::Ended`].
pub async fn start(plan: Plan, options: Options) -> io::Result<(Run, mpsc::UnboundedReceiver<Event>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let token = random_hex()?;
    let tasks = plan.tasks.clone();
    let run_file = RunFile { channel: listener.local_addr()?.to_string(), token: token.clone(), plan };
    std::fs::create_dir_all(&options.run_dir)?;
    let file = options.run_dir.join(format!("run-{}.json", &token[..12]));
    write_private(&file, &serde_json::to_vec(&run_file)?)?;

    let mut command = Command::new(&options.program);
    command.arg("worker").arg(&file).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    ProcessTree::prepare(&mut command);
    let started = command.spawn().and_then(|child| Ok((ProcessTree::of(&child)?, child)));
    let (tree, child) = started.inspect_err(|_| {
        let _ = std::fs::remove_file(&file);
    })?;

    let (events, receiver) = mpsc::unbounded_channel();
    let (control, controls) = mpsc::unbounded_channel();
    let (status, watcher) = watch::channel(Status { phase: Phase::Starting, paused: None });
    let supervisor = Supervisor { options, tree, tasks, events, status, reader: Reader::default(), stopped: false, killed: false, end_by: None, pictures: Vec::new() };
    tokio::spawn(async move {
        supervisor.run(child, listener, token, controls).await;
        // The worker removes it once it is read; one that never got that far leaves it.
        let _ = std::fs::remove_file(&file);
    });
    Ok((Run { control, status: watcher }, receiver))
}

struct Supervisor {
    options: Options,
    tree: ProcessTree,
    tasks: Vec<Task>,
    events: mpsc::UnboundedSender<Event>,
    status: watch::Sender<Status>,
    reader: Reader,
    stopped: bool,
    /// The worker was ended by force: it has no exit code then, on any system.
    killed: bool,
    /// When the worker is ended by force.
    end_by: Option<Instant>,
    /// Who waits for a picture, in the order of the questions.
    pictures: Vec<oneshot::Sender<Option<Vec<u8>>>>,
}

type Commands = mpsc::UnboundedSender<ToWorker>;

impl Supervisor {
    async fn run(mut self, mut child: Child, listener: TcpListener, token: String, mut controls: mpsc::UnboundedReceiver<Control>) {
        let (output, mut lines) = mpsc::unbounded_channel();
        for stream in [child.stdout.take().map(|pipe| Box::new(pipe) as Box<dyn AsyncRead + Send + Unpin>), child.stderr.take().map(|pipe| Box::new(pipe) as _)].into_iter().flatten() {
            tokio::spawn(read_output(stream, output.clone()));
        }
        drop(output);
        // Reports are sent beside the run and say how they went when they are done.
        let (reports, mut report_lines) = mpsc::unbounded_channel();

        let (commands, outbox) = mpsc::unbounded_channel();
        let (inbox, mut messages) = mpsc::unbounded_channel();
        let connection = tokio::spawn(connect(listener, token, outbox, inbox));
        let start_by = Instant::now() + self.options.start_limit;

        let exited = loop {
            let starting = self.phase() == Phase::Starting;
            let pause_end = self.status.borrow().paused.as_ref().map(|pause| pause.until);
            tokio::select! {
                biased;
                Some(message) = messages.recv() => self.message(message, &commands, &reports),
                Some(control) = controls.recv() => self.control(control, &commands),
                Some(line) = lines.recv() => self.line(line),
                Some(line) = report_lines.recv() => self.line(line),
                status = child.wait() => break status,
                () = sleep_until(start_by), if starting => {
                    self.line(Line::error(format!("the worker did not answer within {} s", self.options.start_limit.as_secs_f32())));
                    self.killed = true;
                    self.tree.kill();
                    self.set_phase(Phase::Stopping);
                }
                () = sleep_until(pause_end.unwrap_or(start_by)), if pause_end.is_some() => self.resume(true),
                () = sleep_until(self.end_by.unwrap_or(start_by)), if self.end_by.is_some() => {
                    self.line(Line::warn(format!("the worker did not end within {} s; ending it by force", self.options.stop_limit.as_secs_f32())));
                    self.killed = true;
                    self.tree.kill();
                    self.end_by = None;
                }
            }
        };

        // What it started ends with it.
        self.tree.kill();
        self.forget_pause();
        let drain = Instant::now() + self.options.drain_limit;
        while let Ok(Some(message)) = timeout_at(drain, messages.recv()).await {
            self.message(message, &commands, &reports);
        }
        connection.abort();
        drop(reports);
        while let Ok(Some(line)) = timeout_at(drain, lines.recv()).await {
            self.line(line);
        }
        while let Ok(Some(line)) = timeout_at(drain, report_lines.recv()).await {
            self.line(line);
        }
        for line in self.reader.summary() {
            self.line(line);
        }
        // Ended by force: no code. A signal leaves none anyway; Windows gives the process the code that the job was ended
        // with, which would read as a task's error, and with a code 完成后 follows a list that never ended by itself.
        let code = if self.killed { None } else { exited.ok().and_then(|status| status.code()) };
        self.line(how_it_ended(code, self.stopped));
        self.set_phase(Phase::Ended);
        let _ = self.events.send(Event::Ended(Ended { code, stopped: self.stopped }));
    }

    fn phase(&self) -> Phase {
        self.status.borrow().phase
    }

    fn set_phase(&self, phase: Phase) {
        self.status.send_modify(|status| status.phase = phase);
    }

    fn send(&self, event: Event) {
        let _ = self.events.send(event);
    }

    fn line(&self, line: Line) {
        self.send(Event::Line(line));
    }

    fn message(&mut self, message: FromWorker, commands: &Commands, reports: &mpsc::UnboundedSender<Line>) {
        match message {
            FromWorker::Hello { .. } => {
                if self.phase() == Phase::Starting {
                    self.set_phase(Phase::Running);
                }
                // A stop asked for before the worker answered is in the queue already; the worker then starts nothing.
                let _ = commands.send(ToWorker::Go);
            }
            FromWorker::Ready { core, patch, level } => {
                self.line(Line::info(if patch == 0 { format!("MaaCore {core}") } else { format!("MaaCore {core}-patch{patch}") }));
                self.send(Event::Ready { core, patch, level });
            }
            FromWorker::Connected { uuid } => self.send(Event::Connected { uuid }),
            FromWorker::Failed { why } => self.line(Line::error(why)),
            FromWorker::NoConnection => self.send(Event::NoConnection),
            FromWorker::TasksEnded => self.send(Event::TasksEnded),
            FromWorker::Appended { id, task_id } => {
                if let Some(task) = self.tasks.iter().find(|task| task.id == id) {
                    self.reader.appended(task_id, task);
                }
                self.send(Event::Appended { id, task_id });
            }
            FromWorker::Msg { code, details } => {
                for outcome in self.reader.message(code, &details) {
                    match outcome {
                        Outcome::Line(line) => self.line(line),
                        Outcome::Report(report) => {
                            let reports = reports.clone();
                            tokio::task::spawn_blocking(move || {
                                let _ = reports.send(report.send());
                            });
                        }
                    }
                }
                self.send(Event::Message { code, details });
            }
            FromWorker::Image { png } => {
                if !self.pictures.is_empty() {
                    let _ = self.pictures.remove(0).send(png.and_then(|png| BASE64.decode(png).ok()));
                }
            }
            FromWorker::End { .. } => self.end_by = self.end_by.or(Some(Instant::now() + self.options.stop_limit)),
        }
    }

    fn control(&mut self, control: Control, commands: &Commands) {
        match control {
            Control::Stop => {
                if matches!(self.phase(), Phase::Starting | Phase::Running) {
                    self.stopped = true;
                    let paused = self.status.borrow().paused.is_some();
                    self.line(Line::warn(if paused { "stopping (it was paused)" } else { "stopping" }));
                    let _ = commands.send(ToWorker::Stop);
                    if self.forget_pause() {
                        self.tree.thaw();
                    }
                    self.end_by = Some(Instant::now() + self.options.stop_limit);
                    self.set_phase(Phase::Stopping);
                }
            }
            Control::GoOn => {
                let _ = commands.send(ToWorker::GoOn);
            }
            Control::Finish { hold, after } => {
                if self.phase() == Phase::Running {
                    let _ = commands.send(ToWorker::Finish { hold, after });
                    if self.forget_pause() {
                        self.tree.thaw();
                    }
                }
            }
            Control::Pause(answer) => {
                let _ = answer.send(self.pause());
            }
            Control::Resume(answer) => {
                self.resume(false);
                let _ = answer.send(());
            }
            Control::Screencap(answer) => {
                // A frozen worker cannot answer.
                if self.phase() == Phase::Running && self.status.borrow().paused.is_none() {
                    self.pictures.push(answer);
                    let _ = commands.send(ToWorker::Screencap);
                }
            }
            Control::Click(x, y) => {
                if self.phase() == Phase::Running && self.status.borrow().paused.is_none() {
                    let _ = commands.send(ToWorker::Click { x, y });
                }
            }
        }
    }

    fn pause(&mut self) -> Result<(), &'static str> {
        if self.status.borrow().paused.is_some() {
            return Ok(());
        }
        match self.phase() {
            Phase::Running => {}
            Phase::Starting => return Err("the run has not started yet"),
            Phase::Stopping => return Err("the task is being stopped"),
            Phase::Ended => return Err("no task is running"),
        }
        self.tree.freeze();
        let at = ZonedDateTime::now().saturating_add(jiff::SignedDuration::try_from(self.options.pause_limit).unwrap_or(jiff::SignedDuration::MAX));
        self.line(Line::info(format!("paused; the task continues by itself at {} at the latest", at.strftime("%H:%M:%S"))));
        let pause = Pause { until: Instant::now() + self.options.pause_limit, at };
        self.status.send_modify(|status| status.paused = Some(pause));
        Ok(())
    }

    fn resume(&mut self, by_itself: bool) {
        if !self.forget_pause() {
            return;
        }
        self.tree.thaw();
        self.line(if by_itself { Line::warn(format!("continued by itself: a pause lasts at most {}", limit_text(self.options.pause_limit))) } else { Line::info("continued") });
    }

    /// Whether there was a pause. Wakes nothing.
    fn forget_pause(&self) -> bool {
        self.status.send_if_modified(|status| status.paused.take().is_some())
    }
}

fn limit_text(limit: Duration) -> String {
    if limit.as_secs() >= 60 { format!("{} min", limit.as_secs() / 60) } else { format!("{} s", limit.as_secs_f32()) }
}

fn how_it_ended(code: Option<i32>, stopped: bool) -> Line {
    let text = match code {
        Some(exit::DONE) => return Line::info("the run has ended"),
        Some(exit::TASK_ERROR) => "the run has ended; a task had an error".to_owned(),
        Some(exit::NO_CONNECTION) => "the run has ended: no connection to the device".to_owned(),
        Some(exit::NOT_LOADED) => "the run has ended: MaaCore could not be set up".to_owned(),
        Some(exit::STOPPED) => "the run was stopped".to_owned(),
        Some(code) => format!("the worker ended with code {code}"),
        None => "the worker was ended".to_owned(),
    };
    if stopped { Line::warn(text) } else { Line::error(text) }
}

/// Wait for the worker, then carry messages both ways. Whoever does not know the token is sent away.
async fn connect(listener: TcpListener, token: String, mut outbox: mpsc::UnboundedReceiver<ToWorker>, inbox: mpsc::UnboundedSender<FromWorker>) {
    let (mut lines, mut writer) = loop {
        let Ok((stream, _)) = listener.accept().await else { continue };
        if let Ok(Some(streams)) = timeout(Duration::from_secs(2), greet(stream, &token)).await {
            break streams;
        }
    };
    drop(listener);
    let _ = inbox.send(FromWorker::Hello { token: String::new() });
    let sending = tokio::spawn(async move {
        while let Some(command) = outbox.recv().await {
            let mut line = serde_json::to_vec(&command).expect("a command is always JSON");
            line.push(b'\n');
            if writer.write_all(&line).await.is_err() {
                break;
            }
        }
    });
    while let Ok(Some(line)) = lines.next_line().await {
        if let Ok(message) = serde_json::from_str(&line) {
            let _ = inbox.send(message);
        }
    }
    sending.abort();
}

type Lines = tokio::io::Lines<BufReader<tokio::net::tcp::OwnedReadHalf>>;

async fn greet(stream: TcpStream, token: &str) -> Option<(Lines, OwnedWriteHalf)> {
    stream.set_nodelay(true).ok()?;
    let (reader, writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();
    match serde_json::from_str(&lines.next_line().await.ok()??) {
        Ok(FromWorker::Hello { token: given }) if given == token => Some((lines, writer)),
        _ => None,
    }
}

/// How many lines of one kind a program's output puts into the log.
const SAME_OUTPUT: u32 = 3;

/// Output that repeats itself with other numbers (MuMu's library writes two lines for every touch) is not for the log.
#[derive(Default)]
struct Repeats(HashMap<String, u32>);

impl Repeats {
    /// The line as it goes into the log: itself, once that more of its kind is left out, then nothing.
    fn pass(&mut self, text: String) -> Option<String> {
        let mut kind = String::new();
        for char in text.chars().take(120) {
            match char {
                '0'..='9' if kind.ends_with('#') => {}
                '0'..='9' => kind.push('#'),
                _ => kind.push(char),
            }
        }
        if self.0.len() > 1000 {
            self.0.clear();
        }
        let count = self.0.entry(kind).or_default();
        *count = count.saturating_add(1);
        match *count {
            ..=SAME_OUTPUT => Some(text),
            count if count == SAME_OUTPUT + 1 => Some(format!("more output of this kind is left out: {}", text.chars().take(60).collect::<String>())),
            _ => None,
        }
    }
}

/// A note of MaaCore's inference library (onnxruntime) that tells the user nothing: with a GPU a few small steps of a
/// model stay on the CPU, and it says so in two lines for each of the two models at every start of a run (seen with
/// DirectML on Windows, 2026-12-29). Its other warnings and its errors are not of this kind.
fn idle_note(text: &str) -> bool {
    text.contains("[W:onnxruntime:") && text.contains("VerifyEachNodeIsAssignedToAnEp")
}

/// What the worker or MaaCore prints, a log line each, without the inference library's idle notes.
async fn read_output(stream: impl AsyncRead + Unpin, output: mpsc::UnboundedSender<Line>) {
    let mut reader = BufReader::new(stream);
    let (mut raw, mut repeats) = (Vec::new(), Repeats::default());
    while matches!(reader.read_until(b'\n', &mut raw).await, Ok(1..)) {
        let text = plain(&String::from_utf8_lossy(&raw));
        if !text.is_empty()
            && !idle_note(&text)
            && let Some(text) = repeats.pass(text)
        {
            let _ = output.send(Line::info(text));
        }
        raw.clear();
    }
}

/// Without terminal colours and other control characters.
fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(char) = chars.next() {
        if char == '\u{1b}' {
            if chars.next() == Some('[') {
                let _ = chars.find(|char| ('@'..='~').contains(char));
            }
        } else if !char.is_control() || char == '\t' {
            plain.push(char);
        }
    }
    plain.trim_end().to_owned()
}

fn random_hex() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// A new file only the user may read. (On Windows the folder's own permissions, below the user's profile, do that.)
fn write_private(file: &Path, content: &[u8]) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    io::Write::write_all(&mut options.open(file)?, content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_loses_colours_and_control_characters() {
        assert_eq!(plain("\u{1b}[31mred\u{1b}[0m\tand\u{7} more \r\n"), "red\tand more");
    }

    #[test]
    fn output_that_repeats_itself_is_left_out() {
        let mut repeats = Repeats::default();
        let lines: Vec<String> = (0..500).filter_map(|n| repeats.pass(format!("x: {n}, y: {}, width: 1280", n * 7 + 5))).collect();
        assert_eq!(lines, ["x: 0, y: 5, width: 1280", "x: 1, y: 12, width: 1280", "x: 2, y: 19, width: 1280", "more output of this kind is left out: x: 3, y: 26, width: 1280"]);
        assert_eq!(repeats.pass("something else 4".into()).as_deref(), Some("something else 4"));
    }

    #[test]
    fn the_inference_library_s_idle_notes_are_left_out() {
        // As they came on a PC with DirectML: two lines for each of MaaCore's two models.
        for line in [
            "2026-12-29 13:51:14.3236472 [W:onnxruntime:, session_state.cc:1398 onnxruntime::VerifyEachNodeIsAssignedToAnEp] Some nodes were not assigned to the preferred execution providers which may or may not have an negative impact on performance. e.g. ORT explicitly assigns shape related ops to CPU to improve perf.",
            "2026-12-29 13:51:14.3239646 [W:onnxruntime:, session_state.cc:1400 onnxruntime::VerifyEachNodeIsAssignedToAnEp] Rerunning with verbose output on a non-minimal build will show node assignments.",
        ] {
            assert!(idle_note(line), "{line}");
        }
        // Its errors, its other warnings and everything else stay.
        for line in [
            "2026-12-29 13:51:14.3236472 [E:onnxruntime:, session_state.cc:1398 onnxruntime::VerifyEachNodeIsAssignedToAnEp] failed",
            "2026-12-29 13:51:14.3236472 [W:onnxruntime:, inference_session.cc:2000 onnxruntime::InferenceSession::Initialize] the session falls back to the CPU",
            "VerifyEachNodeIsAssignedToAnEp",
            "Fight Start",
        ] {
            assert!(!idle_note(line), "{line}");
        }
    }

    #[test]
    fn limits_read_as_people_say_them() {
        assert_eq!(limit_text(Duration::from_secs(300)), "5 min");
        assert_eq!(limit_text(Duration::from_millis(500)), "0.5 s");
    }
}
