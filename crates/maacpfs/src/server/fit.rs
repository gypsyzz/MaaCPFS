//! Whether MaaCore can work with the game as it is set (the user's choice, 2026-12-24): the resolution on every connection,
//! by what MaaCore says when it connects, and UI 缩放 of the game's Windows client. A problem is a line in the log and a
//! popup: a window of the app on this computer (`device_warning` in `/api/instances`), a dialog on a page open in a
//! browser (the event `device_warning`). The run is left to go on or to end as MaaCore has it.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{catalog::Catalog, emulator, log::Level, playcover, profile::Profile};

/// How long `/api/instances` carries a warning: the app asks every few seconds.
const SHOWN: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Problem {
    /// UI 缩放 other than 100%: for 90% MaaCore has pictures of the main screen's buttons only (seen on a real PC,
    /// 2026-12-24), for a larger one, should the game offer it, none.
    UiScale,
    /// Not 16:9, or smaller than 1280x720: MaaCore does not connect. Any other size it takes is fine.
    Resolution(String),
}

/// The check of one run.
#[derive(Default)]
pub struct Check {
    problems: Vec<Problem>,
}

/// UI 缩放 in the settings the game's Windows client saves as JSON: `uiScaler`, 0 for 90% and 1 for 100%.
fn ui_scale(settings: &str) -> Option<f64> {
    serde_json::from_str::<Value>(settings.trim_end_matches('\0')).ok()?["uiScaler"].as_f64()
}

/// The size a callback says MaaCore has refused.
fn refused(message: &Value) -> Option<String> {
    let side = |key: &str| message["details"][key].as_i64();
    (message["what"] == "UnsupportedResolution").then(|| Some(format!("{}x{}", side("width")?, side("height")?))).flatten()
}

impl Check {
    /// Once the game's window is there, before MaaCore is started: for the client of every region.
    pub fn client(&mut self, profile: &Profile, config: &Value, window: u64) {
        // Known only for the CN client; another one's window must not be judged by its settings.
        let otherwise = matches!(config["client_type"].as_str().unwrap_or("Official"), "Official" | "Bilibili").then_some(r"Software\Hypergryph\Arknights");
        self.scale(profile, emulator::game_settings(window, otherwise).as_deref().and_then(ui_scale));
    }

    fn scale(&mut self, profile: &Profile, scale: Option<f64>) {
        match scale {
            Some(scale) if (scale - 1.0).abs() > 0.001 => {
                profile.say(Level::Warn, "PC client: the game's UI scale is not 100%, so most tasks will fail; set it in the game under 设置 → 游戏 → UI 缩放");
                self.problems.push(Problem::UiScale);
            }
            Some(_) => {}
            None => profile.say(Level::Warn, "PC client: the game's UI scale could not be read; it has to be 100%, else most tasks will fail (in the game under 设置 → 游戏 → UI 缩放)"),
        }
    }

    /// A callback about the connection. A refused resolution has its line in the log from `lines.rs`, and the worker ends
    /// the run there: no other try changes it.
    pub fn message(&mut self, message: &Value) {
        self.problems.extend(refused(message).map(Problem::Resolution));
    }

    /// The popup, once MaaCore is connected or the run has ended without: everything found, in one.
    pub fn tell(&mut self, profile: &Profile, config: &Value) {
        let problems = std::mem::take(&mut self.problems);
        if problems.is_empty() {
            return;
        }
        let warning = json!({"id": jiff::Timestamp::now().to_string(), "title": both(|lang| words(lang, "fit.title")), "text": both(|lang| text(lang, config, &problems))});
        profile.emit("device_warning", warning.clone());
        *profile.device_warning.lock().expect("device warning lock") = Some((Instant::now(), warning));
    }
}

/// What the last run found a moment ago, for the app; null when nothing.
pub fn current(profile: &Profile) -> Value {
    profile.device_warning.lock().expect("device warning lock").as_ref().filter(|(at, _)| at.elapsed() < SHOWN).map_or(Value::Null, |(_, warning)| warning.clone())
}

fn both(make: impl Fn(&str) -> String) -> Value {
    json!({"zh": make("zh"), "en": make("en")})
}

fn words(lang: &str, key: &str) -> String {
    Catalog::get().text(lang, key).unwrap_or(key).to_owned()
}

fn text(lang: &str, config: &Value, problems: &[Problem]) -> String {
    let place = if config["connection"]["preset"] == "PC" {
        "fit.place.pc"
    } else if playcover::chosen(config) {
        "fit.place.playcover"
    } else {
        "fit.place.device"
    };
    // MAA's manual asks for 1920x1080 with the EN client.
    let best = if config["client_type"] == "YoStarEN" { "fit.best.YoStarEN" } else { "fit.best" };
    let lines = problems.iter().map(|problem| match problem {
        Problem::UiScale => words(lang, "fit.ui_scale"),
        Problem::Resolution(size) => words(lang, "fit.resolution").replace("{size}", size).replace("{place}", &words(lang, place)).replace("{best}", &words(lang, best)),
    });
    lines.collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_game_and_maacore_say() {
        // As the game wrote it on a real PC, with the zero byte at its end.
        let settings = r#"{"seVolume":1.0,"resolutionSetting":{"width":-2,"height":-2,"isFullScreen":1,"isBorderless":1},"uiScaler":1.0,"enableVSync":1,"cursorSize":0.0}"#;
        assert_eq!(ui_scale(&format!("{settings}\0")), Some(1.0));
        assert_eq!(ui_scale(&format!("{}\0", settings.replace("\"uiScaler\":1.0", "\"uiScaler\":0.0"))), Some(0.0));
        assert_eq!((ui_scale("{\"musicOn\":true}"), ui_scale("no JSON"), ui_scale("")), (None, None, None));
        let said = |what: &str, width: i64, height: i64| json!({"uuid": "", "what": what, "why": "", "details": {"width": width, "height": height}});
        let mut check = Check::default();
        for message in [said("ResolutionInfo", 2560, 1440), json!({"what": "Connected"}), json!({"what": "UnsupportedResolution"})] {
            check.message(&message);
        }
        assert!(check.problems.is_empty(), "what MaaCore takes is fine");
        check.message(&said("UnsupportedResolution", 1600, 1000));
        assert_eq!(check.problems, [Problem::Resolution("1600x1000".into())]);
    }

    #[test]
    fn the_popup() {
        let folder = tempfile::tempdir().unwrap();
        let profile = Profile::open("a", folder.path(), Catalog::get(), "http://127.0.0.1:9");
        let mut events = profile.events.subscribe();
        Check::default().tell(&profile, &Value::Null);
        assert_eq!(current(&profile), Value::Null);
        let mut check = Check::default();
        for scale in [Some(1.0), None, Some(0.0)] {
            check.scale(&profile, scale);
        }
        assert_eq!(check.problems, [Problem::UiScale], "one that cannot be read has its line in the log only");
        check.scale(&profile, Some(2.0));
        assert_eq!(check.problems.split_off(1), [Problem::UiScale], "a larger one, should the game offer it, is as wrong");
        check.problems.push(Problem::Resolution("1600x1000".into()));
        check.tell(&profile, &json!({"connection": {"preset": "PC"}, "client_type": "Official"}));
        check.tell(&profile, &Value::Null);
        let warning = current(&profile);
        assert_eq!(std::iter::from_fn(|| events.try_recv().ok()).filter(|event| event.name == "device_warning").count(), 1);
        assert_eq!(warning["text"]["zh"].as_str().unwrap().split("\n\n").count(), 2);
        for (preset, client, zh, en) in [("PC", "Official", "游戏设置", "1280x720 or 1920x1080"), ("PlayCover", "Official", "PlayCover", "PlayCover"), ("ADB", "Official", "模拟器或设备", "1280x720 or 1920x1080"), ("Waydroid", "YoStarEN", "1920x1080", "1920x1080")] {
            let config = json!({"connection": {"preset": preset}, "client_type": client});
            let made = [text("zh", &config, &[Problem::Resolution("1600x1000".into())]), text("en", &config, &[Problem::Resolution("1600x1000".into())])];
            assert!(made[0].contains(zh) && made[1].contains(en) && made.iter().all(|text| text.contains("1600x1000") && !text.contains('{') && !text.contains("fit.")), "{made:?}");
            assert_eq!(made[0].contains("1280x720 或") && made[1].contains("1280x720 or"), client != "YoStarEN", "{made:?}");
        }
    }
}
