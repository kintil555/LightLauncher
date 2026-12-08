//! Discord Rich Presence over Discord's local IPC pipe.
//!
//! Large image: launcher icon. Small image: the player's skin head. Details: the world being played.
//! State: Minecraft version and loader. The world is read from the game log.
use crate::{config, nbt};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LARGE_IMAGE: &str = "https://raw.githubusercontent.com/kintil555/LightLauncher/main/assets/icon.png";
const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;
/// How often to look for Discord again when it is not running (only while a game is running).
const RETRY: Duration = Duration::from_secs(15);

/// What the player is doing, as far as the log tells.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Menu,
    World(String),
    Server,
}

#[derive(Debug, PartialEq)]
enum Event {
    LocalWorld,
    Server,
    Left,
}

fn parse_line(line: &str) -> Option<Event> {
    // chat is player-controlled text and must not move the presence
    if line.contains("[CHAT]") {
        return None;
    }
    if line.contains("Starting integrated minecraft server") {
        Some(Event::LocalWorld)
    } else if line.contains("]: Connecting to ") {
        Some(Event::Server)
    } else if line.contains("]: Stopping server") || line.contains("Stopping singleplayer server") {
        Some(Event::Left)
    } else {
        None
    }
}

/// The world the game just opened: the one whose `session.lock` was written last, after `since`.
fn opened_world(game_dir: &Path, since: SystemTime) -> Option<String> {
    let folder: PathBuf = std::fs::read_dir(game_dir.join("saves"))
        .ok()?
        .flatten()
        .filter_map(|e| Some((std::fs::metadata(e.path().join("session.lock")).ok()?.modified().ok()?, e.path())))
        .filter(|(t, _)| *t >= since)
        .max_by_key(|(t, _)| *t)?
        .1;
    nbt::world_info(&folder).map(|w| w.name).or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// Fixed facts about one running game.
pub struct Game {
    pub game_dir: PathBuf,
    pub version: String,
    /// "vanilla", "fabric", ...
    pub loader: String,
    pub loader_version: String,
    pub player: String,
    /// UUID of a signed-in account; `None` when playing offline.
    pub uuid: Option<String>,
}

/// Discord requires 2..=128 characters per text field.
fn text(s: String) -> String {
    let mut t: String = s.chars().take(128).collect();
    while t.chars().count() < 2 {
        t.push(' ');
    }
    t
}

fn loader_name(loader: &str) -> &str {
    match loader {
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "" | "vanilla" => "Vanilla",
        other => other,
    }
}

fn activity(g: &Game, place: &Place, started: u64) -> Value {
    let details = match place {
        Place::Menu => "In the menu".to_string(),
        Place::World(name) => format!("World: {name}"),
        // the address is not shown: it may be a private server
        Place::Server => "Multiplayer server".to_string(),
    };
    let mut state = format!("Minecraft {} • {}", g.version, loader_name(&g.loader));
    if loader_name(&g.loader) != "Vanilla" && !g.loader_version.is_empty() {
        state = format!("{state} {}", g.loader_version);
    }
    let head = g.uuid.as_deref().unwrap_or("MHF_Steve");
    json!({
        "details": text(details),
        "state": text(state),
        "timestamps": { "start": started },
        "assets": {
            "large_image": LARGE_IMAGE,
            "large_text": "EmeraldLauncher",
            "small_image": format!("https://mc-heads.net/avatar/{head}/128.png"),
            "small_text": text(g.player.clone()),
        },
    })
}

fn send(s: &mut impl Write, op: u32, body: &[u8]) -> std::io::Result<()> {
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend(op.to_le_bytes());
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body);
    s.write_all(&frame)?;
    s.flush()
}

fn recv(s: &mut impl Read) -> std::io::Result<(u32, Vec<u8>)> {
    let mut head = [0u8; 8];
    s.read_exact(&mut head)?;
    let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if len > 64 * 1024 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; len];
    s.read_exact(&mut body)?;
    Ok((op, body))
}

/// Sends one message and waits for Discord's answer to it.
fn request(s: &mut (impl Read + Write), op: u32, body: &Value) -> std::io::Result<()> {
    send(s, op, body.to_string().as_bytes())?;
    loop {
        match recv(s)? {
            (FRAME, _) => return Ok(()),
            (PING, data) => send(s, PONG, &data)?,
            (CLOSE, _) => return Err(std::io::ErrorKind::ConnectionAborted.into()),
            _ => {}
        }
    }
}

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(not(windows))]
type Pipe = std::os::unix::net::UnixStream;

#[cfg(windows)]
fn open_pipes() -> impl Iterator<Item = Pipe> {
    (0..10).filter_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
}

#[cfg(not(windows))]
fn open_pipes() -> impl Iterator<Item = Pipe> {
    let base = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(std::env::var_os).map(PathBuf::from).unwrap_or_else(|| "/tmp".into());
    // plain, Flatpak and Snap installs
    ["", "app/com.discordapp.Discord", "snap.discord"].into_iter().flat_map(move |sub| {
        let dir = base.join(sub);
        (0..10).filter_map(move |i| {
            let s = Pipe::connect(dir.join(format!("discord-ipc-{i}"))).ok()?;
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            Some(s)
        })
    })
}

fn connect(app_id: &str) -> Option<Pipe> {
    open_pipes().find_map(|mut p| request(&mut p, HANDSHAKE, &json!({ "v": 1, "client_id": app_id })).ok().map(|()| p))
}

fn set_activity(p: &mut Pipe, activity: Value, nonce: u64) -> std::io::Result<()> {
    request(p, FRAME, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity }, "nonce": nonce.to_string() }))
}

enum Msg {
    Start(u64, Game),
    Event(u64, Event),
    End(u64),
}

struct Session {
    key: u64,
    game: Game,
    place: Place,
    launched: SystemTime,
    started: u64,
}

/// One Discord connection shared by every running game (like Modrinth's `DiscordGuard`): games no longer
/// fight over the presence, and the pipe is closed while nothing is running.
struct Link {
    app_id: String,
    pipe: Option<Pipe>,
    nonce: u64,
    /// last activity Discord accepted; identical updates are not resent
    shown: Option<Value>,
}

impl Link {
    fn send(&mut self, activity: Value) -> bool {
        if self.pipe.is_some() && self.shown.as_ref() == Some(&activity) {
            return true;
        }
        // a dead pipe gets one immediate reconnect + retry before waiting for the next RETRY tick
        for _ in 0..2 {
            if self.pipe.is_none() {
                self.pipe = connect(&self.app_id);
                self.shown = None;
            }
            let Some(p) = self.pipe.as_mut() else { return false };
            self.nonce += 1;
            if set_activity(p, activity.clone(), self.nonce).is_ok() {
                self.shown = Some(activity);
                return true;
            }
            self.pipe = None;
        }
        false
    }

    /// Clears the presence and lets go of the pipe (closing it also clears it on Discord's side).
    fn close(&mut self) {
        if let Some(p) = self.pipe.as_mut() {
            self.nonce += 1;
            let _ = set_activity(p, Value::Null, self.nonce);
        }
        self.pipe = None;
        self.shown = None;
    }
}

fn worker(rx: Receiver<Msg>, app_id: String) {
    let mut link = Link { app_id, pipe: None, nonce: 0, shown: None };
    let mut games: Vec<Session> = Vec::new();
    let mut synced = true;
    loop {
        // the newest game owns the presence; older ones take over when it exits
        if !synced {
            synced = match games.last() {
                Some(s) => link.send(activity(&s.game, &s.place, s.started)),
                None => {
                    link.close();
                    true
                }
            };
        }
        let msg = if games.is_empty() {
            // nothing running: block without waking up until a game starts
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(RETRY)
        };
        match msg {
            Ok(Msg::Start(key, game)) => {
                let started = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                games.push(Session { key, game, place: Place::Menu, launched: SystemTime::now() - Duration::from_secs(2), started });
                synced = false;
            }
            Ok(Msg::Event(key, e)) => {
                if let Some(s) = games.iter_mut().find(|s| s.key == key) {
                    let place = match e {
                        Event::LocalWorld => Place::World(opened_world(&s.game.game_dir, s.launched).unwrap_or_else(|| "Singleplayer".into())),
                        Event::Server => Place::Server,
                        Event::Left => Place::Menu,
                    };
                    if place != s.place {
                        s.place = place;
                        synced = false;
                    }
                }
            }
            Ok(Msg::End(key)) => {
                games.retain(|s| s.key != key);
                synced = false;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    link.close();
}

/// The shared worker, started on first use. `None` when no Discord application ID is configured.
fn manager() -> Option<&'static Sender<Msg>> {
    static MGR: OnceLock<Option<Sender<Msg>>> = OnceLock::new();
    MGR.get_or_init(|| {
        let app_id = config::discord_app_id();
        if app_id.is_empty() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("discord-rpc".into()).spawn(move || worker(rx, app_id)).ok()?;
        Some(tx)
    })
    .as_ref()
}

/// Handle used by the log reader threads.
#[derive(Clone)]
pub struct Feed(Option<(u64, &'static Sender<Msg>)>);

impl Feed {
    pub fn line(&self, line: &str) {
        if let (Some((key, tx)), Some(e)) = (&self.0, parse_line(line)) {
            let _ = tx.send(Msg::Event(*key, e));
        }
    }
}

/// The presence of one game; dropping it hands the presence to another running game or clears it.
pub struct Presence(Feed);

impl Presence {
    /// Does nothing when no Discord application ID is configured.
    pub fn start(game: Game) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let Some(tx) = manager() else { return Presence(Feed(None)) };
        let key = NEXT.fetch_add(1, Ordering::Relaxed);
        let _ = tx.send(Msg::Start(key, game));
        Presence(Feed(Some((key, tx))))
    }

    pub fn feed(&self) -> Feed {
        self.0.clone()
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        if let Some((key, tx)) = &(self.0).0 {
            let _ = tx.send(Msg::End(*key));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game { game_dir: PathBuf::new(), version: "1.21.1".into(), loader: "fabric".into(), loader_version: "0.16.9".into(), player: "Steve".into(), uuid: Some("abc".into()) }
    }

    #[test]
    fn log_lines() {
        assert_eq!(parse_line("[12:00:00] [Server thread/INFO]: Starting integrated minecraft server version 1.21.1"), Some(Event::LocalWorld));
        assert_eq!(parse_line("[12:00:00] [Render thread/INFO]: Connecting to mc.example.com, 25565"), Some(Event::Server));
        assert_eq!(parse_line("[12:00:00] [Server thread/INFO]: Stopping server"), Some(Event::Left));
        assert_eq!(parse_line("[Render thread/INFO]: [System] [CHAT] x]: Connecting to y"), None);
        assert_eq!(parse_line("[Render thread/INFO]: Loading"), None);
    }

    #[test]
    fn activity_fields() {
        let a = activity(&game(), &Place::World("My World".into()), 5);
        assert_eq!(a["details"], "World: My World");
        assert_eq!(a["state"], "Minecraft 1.21.1 • Fabric 0.16.9");
        assert_eq!(a["assets"]["large_image"], LARGE_IMAGE);
        assert_eq!(a["assets"]["small_image"], "https://mc-heads.net/avatar/abc/128.png");
        assert_eq!(text("a".into()).len(), 2);
        assert_eq!(text("é".repeat(200)).chars().count(), 128);
    }

    #[test]
    fn newest_session_lock_wins() {
        let dir = std::env::temp_dir().join(format!("ll_rpc_{}", std::process::id()));
        let w = dir.join("saves").join("Home");
        std::fs::create_dir_all(&w).unwrap();
        std::fs::write(w.join("session.lock"), b"x").unwrap();
        let past = SystemTime::now() - Duration::from_secs(60);
        assert_eq!(opened_world(&dir, past).as_deref(), Some("Home"));
        assert_eq!(opened_world(&dir, SystemTime::now() + Duration::from_secs(60)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A fake Discord on the other end: it pings once, then answers.
    #[cfg(unix)]
    #[test]
    fn framing_and_ping() {
        let (mut app, mut discord) = std::os::unix::net::UnixStream::pair().unwrap();
        let server = std::thread::spawn(move || {
            let (op, body) = recv(&mut discord).unwrap();
            send(&mut discord, PING, b"{}").unwrap();
            assert_eq!(recv(&mut discord).unwrap().0, PONG);
            send(&mut discord, FRAME, b"{}").unwrap();
            (op, serde_json::from_slice::<Value>(&body).unwrap())
        });
        request(&mut app, HANDSHAKE, &json!({ "v": 1, "client_id": "1" })).unwrap();
        let (op, body) = server.join().unwrap();
        assert_eq!(op, HANDSHAKE);
        assert_eq!(body["client_id"], "1");
    }
}
