//! The iOS game on an Apple Silicon Mac under PlayCover, with its MaaTools switched on (SPEC 5.1 `playcover`): opening
//! and closing it, the connection test, and the screenshot panel's picture and touches outside a run. MaaCore speaks to
//! the same MaaTools during a run; the protocol is as in its `PlayToolsController.cpp` (AGPL-3.0, see CREDITS.md):
//! `MAA\0` answered by `OKAY`, then requests of a length in two bytes and a name in four. One connection at a time is
//! made here, never during a run, so MaaCore has the game for itself.

use std::{
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use super::{container::Failure, container::until, log::Level, profile::Profile};

/// How MaaCore takes the picture, by the names of its connection configs: the game's own as BGR, macOS' screen capture
/// (needs the permission), and the old way every MaaTools knows. The first needs no permission and is the default.
pub const SCREENCAPS: &[&str] = &["MacBGR", "MacSCK", "Compatible"];

const ANSWER: Duration = Duration::from_secs(5);
const GAME_START: Duration = Duration::from_secs(90);
/// More than any window of the game has: four bytes for each point of an 8K picture.
const PICTURE_MAX: usize = 7680 * 4320 * 4;

/// The game's identifier for a client type, which PlayCover names its app by.
pub fn bundle(client_type: &str) -> &'static str {
    match client_type {
        "YoStarEN" => "com.YoStarEN.Arknights",
        "YoStarJP" => "com.YoStarJP.Arknights",
        "YoStarKR" => "com.YoStarKR.Arknights",
        "txwy" => "tw.txwy.ios.arknights",
        _ => "com.hypergryph.arknights",
    }
}

/// The game as PlayCover installed it.
pub fn game(home: &Path, client_type: &str) -> PathBuf {
    home.join("Library/Containers/io.playcover.PlayCover/Applications").join(format!("{}.app", bundle(client_type)))
}

pub fn chosen(config: &Value) -> bool {
    config["connection"]["preset"] == "PlayCover"
}

pub fn screencap(config: &Value) -> &'static str {
    let set = config["playcover"]["screencap"].as_str().unwrap_or_default();
    SCREENCAPS.iter().find(|name| **name == set).copied().unwrap_or(SCREENCAPS[0])
}

/// The address in the game's title bar, `localhost:1717`.
pub fn address(config: &Value) -> String {
    config["connection"]["address"].as_str().unwrap_or_default().trim().trim_matches(['[', ']']).to_owned()
}

/// A connection to the game's MaaTools.
pub struct Tools {
    stream: TcpStream,
    pub version: u32,
    pub size: (u16, u16),
}

impl Tools {
    pub async fn open(address: &str) -> Result<Self, String> {
        let Some((host, port)) = address.rsplit_once(':').and_then(|(host, port)| Some((host.to_owned(), port.parse::<u16>().ok()?))) else {
            return Err(format!("{address:?} is not an address such as localhost:1717"));
        };
        within(async move {
            let mut stream = TcpStream::connect((host.as_str(), port)).await?;
            stream.write_all(b"MAA\0").await?;
            let mut answer = [0u8; 4];
            stream.read_exact(&mut answer).await?;
            if &answer != b"OKAY" {
                return Err(std::io::Error::other("what answers there is not MaaTools"));
            }
            stream.write_all(b"\0\x04VERN").await?;
            let version = stream.read_u32().await?;
            stream.write_all(b"\0\x04SIZE").await?;
            let size = (stream.read_u16().await?, stream.read_u16().await?);
            Ok(Self { stream, version, size })
        })
        .await
    }

    /// The picture as PNG.
    pub async fn picture(&mut self) -> Result<Vec<u8>, String> {
        let (width, height) = (usize::from(self.size.0), usize::from(self.size.1));
        let rgba = within(async {
            self.stream.write_all(b"\0\x04SCRN").await?;
            let length = self.stream.read_u32().await? as usize;
            if length == 0 || length > PICTURE_MAX || length != width * height * 4 {
                return Err(std::io::Error::other(format!("a picture of {length} bytes for {width}x{height}")));
            }
            let mut rgba = vec![0u8; length];
            self.stream.read_exact(&mut rgba).await?;
            Ok(rgba)
        })
        .await?;
        tokio::task::spawn_blocking(move || png(&rgba, width, height)).await.map_err(|error| error.to_string())?.map_err(|error| error.to_string())
    }

    async fn touch(&mut self, phase: u8, (x, y): (i64, i64)) -> std::io::Result<()> {
        let point = |value: i64| u16::try_from(value).unwrap_or(0).to_be_bytes();
        let ([x1, x2], [y1, y2]) = (point(x), point(y));
        self.stream.write_all(&[0, 9, b'T', b'U', b'C', b'H', phase, x1, x2, y1, y2]).await
    }

    /// The words of `device::input_words`: a tap, or a swipe from point to point in so many milliseconds. There is no
    /// back key on iOS.
    pub async fn input(&mut self, words: &[String]) -> Result<(), String> {
        let number = |index: usize| words.get(index).and_then(|word| word.parse::<i64>().ok()).unwrap_or(0);
        match words.get(1).map(String::as_str) {
            Some("tap") => within(async {
                self.touch(0, (number(2), number(3))).await?;
                tokio::time::sleep(Duration::from_millis(50)).await;
                self.touch(3, (number(2), number(3))).await
            }),
            Some("swipe") => {
                let (from, to, ms) = ((number(2), number(3)), (number(4), number(5)), number(6).clamp(50, 3000));
                let steps = (ms / 16).max(2);
                return within(async {
                    self.touch(0, from).await?;
                    for step in 1..=steps {
                        tokio::time::sleep(Duration::from_millis(16)).await;
                        self.touch(1, (from.0 + (to.0 - from.0) * step / steps, from.1 + (to.1 - from.1) * step / steps)).await?;
                    }
                    self.touch(3, to).await
                })
                .await;
            }
            _ => return Err("the game under PlayCover has no back key".into()),
        }
        .await
    }

    pub async fn terminate(&mut self) -> Result<(), String> {
        within(async {
            self.stream.write_all(b"\0\x04TERM").await?;
            self.stream.flush().await
        })
        .await
    }
}

async fn within<T>(work: impl Future<Output = std::io::Result<T>>) -> Result<T, String> {
    match tokio::time::timeout(ANSWER, work).await {
        Ok(result) => result.map_err(|error| error.to_string()),
        Err(_) => Err(format!("no answer within {} s", ANSWER.as_secs())),
    }
}

/// RGBA as a PNG without its transparency.
fn png(rgba: &[u8], width: usize, height: usize) -> std::io::Result<Vec<u8>> {
    let mut rows = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut row = vec![0u8; 1 + width * 3];
    for line in rgba.chunks_exact(width * 4) {
        for (to, from) in row[1..].as_chunks_mut::<3>().0.iter_mut().zip(line.as_chunks::<4>().0) {
            to.copy_from_slice(&from[..3]);
        }
        rows.write_all(&row)?;
    }
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        file.extend((data.len() as u32).to_be_bytes());
        let mut sum = flate2::Crc::new();
        sum.update(name);
        sum.update(data);
        file.extend(name);
        file.extend(data);
        file.extend(sum.sum().to_be_bytes());
    };
    let mut header = Vec::with_capacity(13);
    header.extend((width as u32).to_be_bytes());
    header.extend((height as u32).to_be_bytes());
    header.extend([8, 2, 0, 0, 0]); // 8 bits, RGB
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &rows.finish()?);
    chunk(b"IEND", b"");
    Ok(file)
}

/// Before a run: the game answers, or is opened when the run starts it (开始唤醒 with 是否启动客户端; the rule that the
/// game is never started by itself, SPEC 5.3). `restart`: a timer with 强制定时启动 closes it first.
pub async fn prepare(profile: &Profile, config: &Value, starts: bool, restart: bool) -> Result<(), Failure> {
    if !cfg!(target_os = "macos") {
        return Err(Failure::Failed("the game under PlayCover works only on a Mac".into()));
    }
    if screencap(config) == "MacSCK" && !crate::platform::may_record_screen() {
        // Not a refusal: macOS may tell a program of a permission given meanwhile only once it is started again.
        profile.say(Level::Warn, "PlayCover: macOS may not let MaaCPFS record the screen, which 系统屏幕捕捉 needs: allow it in 系统设置, then open MaaCPFS again");
    }
    let address = address(config);
    let mut answer = until(profile, Tools::open(&address)).await?;
    if restart && let Ok(tools) = &mut answer {
        profile.say(Level::Info, "PlayCover: closing the game first");
        let _ = tools.terminate().await;
        until(profile, tokio::time::sleep(Duration::from_secs(3))).await?;
        answer = Err("closed".into());
    }
    let reason = match answer {
        Ok(_) => {
            profile.say(Level::Info, "PlayCover: the game is open");
            return Ok(());
        }
        Err(reason) => reason,
    };
    if !starts {
        return Err(Failure::Failed(format!("the game does not answer at {address} ({reason}), and this run does not start it")));
    }
    let app = game(&PathBuf::from(std::env::var_os("HOME").unwrap_or_default()), config["client_type"].as_str().unwrap_or("Official"));
    if !app.is_dir() {
        return Err(Failure::Failed(format!("PlayCover has no {} installed", bundle(config["client_type"].as_str().unwrap_or("Official")))));
    }
    profile.say(Level::Info, "PlayCover: opening the game");
    let opened = super::device::run(Path::new("/usr/bin/open"), &[&app.to_string_lossy()]).await;
    if !opened.ok {
        return Err(Failure::Failed(format!("cannot open the game: {}", opened.detail())));
    }
    let deadline = Instant::now() + GAME_START;
    loop {
        until(profile, tokio::time::sleep(Duration::from_secs(2))).await?;
        match until(profile, Tools::open(&address)).await? {
            Ok(_) => break,
            Err(reason) if Instant::now() >= deadline => return Err(Failure::Failed(format!("the game does not answer at {address} within {} s ({reason})", GAME_START.as_secs()))),
            Err(_) => {}
        }
    }
    profile.say(Level::Info, "PlayCover: the game is open");
    Ok(())
}

/// The connection test's steps.
pub async fn test(config: &Value) -> Value {
    let mut steps = Vec::new();
    let answer = Tools::open(&address(config)).await;
    let mut ok = answer.is_ok();
    match answer {
        Ok(tools) => {
            steps.push(json!({"name": "maatools", "ok": true, "detail": format!("MaaTools {}, {}x{}", tools.version, tools.size.0, tools.size.1)}));
            if tools.version < 3 && screencap(config) != "Compatible" {
                ok = false;
                steps.push(json!({"name": "maatools_version", "ok": false, "detail": "this way of taking the picture needs a newer PlayCover (MaaTools 3)"}));
            }
        }
        Err(reason) => steps.push(json!({"name": "maatools", "ok": false, "detail": reason})),
    }
    if screencap(config) == "MacSCK" {
        let may = crate::platform::may_record_screen();
        ok &= may;
        steps.push(json!({"name": "screen_recording", "ok": may, "detail": if may { "allowed" } else { "not allowed for MaaCPFS in 系统设置" }}));
    }
    json!({"ok": ok, "steps": steps})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the game's MaaTools: a 4x2 picture; what it is told to touch comes back.
    async fn game_stand_in() -> (String, tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("localhost:{}", listener.local_addr().unwrap().port());
        let (said, heard) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut hello = [0u8; 4];
                stream.read_exact(&mut hello).await.unwrap();
                assert_eq!(&hello, b"MAA\0");
                stream.write_all(b"OKAY").await.unwrap();
                while let Ok(length) = stream.read_u16().await {
                    let mut request = vec![0u8; usize::from(length)];
                    stream.read_exact(&mut request).await.unwrap();
                    match &request[..4] {
                        b"VERN" => stream.write_u32(3).await.unwrap(),
                        b"SIZE" => stream.write_all(&[0, 4, 0, 2]).await.unwrap(),
                        b"SCRN" => {
                            stream.write_u32(32).await.unwrap();
                            stream.write_all(&(0..32).collect::<Vec<u8>>()).await.unwrap();
                        }
                        _ => said.send(request).unwrap(),
                    }
                }
            }
        });
        (address, heard)
    }

    #[tokio::test]
    async fn the_picture_and_the_touches() {
        let (address, mut heard) = game_stand_in().await;
        let mut tools = Tools::open(&address).await.unwrap();
        assert_eq!((tools.version, tools.size), (3, (4, 2)));
        let picture = tools.picture().await.unwrap();
        assert!(picture.starts_with(b"\x89PNG\r\n\x1a\n"));
        // Read back: the size, then each row with its filter byte and without the transparency.
        assert_eq!(picture[16..24], [0, 0, 0, 4, 0, 0, 0, 2]);
        let start = picture.windows(4).position(|name| name == b"IDAT").unwrap() + 4;
        let length = u32::from_be_bytes(picture[start - 8..start - 4].try_into().unwrap()) as usize;
        let mut rows = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&picture[start..start + length]), &mut rows).unwrap();
        assert_eq!(rows, [0, 0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 13, 14, 0, 16, 17, 18, 20, 21, 22, 24, 25, 26, 28, 29, 30]);

        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        tools.input(&words("input tap 300 7")).await.unwrap();
        assert_eq!(heard.recv().await.unwrap(), [b"TUCH".as_slice(), &[0, 1, 44, 0, 7]].concat());
        assert_eq!(heard.recv().await.unwrap(), [b"TUCH".as_slice(), &[3, 1, 44, 0, 7]].concat());
        tools.input(&words("input swipe 0 0 100 50 50")).await.unwrap();
        let mut moves = Vec::new();
        while moves.last().is_none_or(|request: &Vec<u8>| request[4] != 3) {
            moves.push(heard.recv().await.unwrap());
        }
        assert_eq!((moves[0][4..].to_vec(), moves.last().unwrap()[4..].to_vec()), (vec![0, 0, 0, 0, 0], vec![3, 0, 100, 0, 50]));
        assert!(moves.len() > 3 && moves[1..moves.len() - 1].iter().all(|request| request[4] == 1));
        assert!(tools.input(&words("input keyevent 4")).await.is_err(), "no back key");
        tools.terminate().await.unwrap();
        assert_eq!(heard.recv().await.unwrap(), b"TERM");
    }

    #[tokio::test]
    async fn the_connection_test() {
        let (address, _heard) = game_stand_in().await;
        let mut config = json!({"connection": {"preset": "PlayCover", "address": format!("[{address}]")}, "playcover": {"screencap": "MacBGR"}});
        assert_eq!(test(&config).await, json!({"ok": true, "steps": [{"name": "maatools", "ok": true, "detail": "MaaTools 3, 4x2"}]}), "the address as copied from the title bar");
        for wrong in ["", "localhost", "127.0.0.1:1"] {
            config["connection"]["address"] = json!(wrong);
            assert_eq!(test(&config).await["ok"], false, "{wrong}");
        }
        assert_eq!(screencap(&json!({})), "MacBGR");
        assert_eq!(game(Path::new("/Users/me"), "YoStarJP"), Path::new("/Users/me/Library/Containers/io.playcover.PlayCover/Applications/com.YoStarJP.Arknights.app"));
    }
}
