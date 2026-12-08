//! Discord Rich Presence over Discord's local IPC pipe.
//!
//! Large image: launcher icon. Small image: the player's skin head. Details: the world being played.
//! State: Minecraft version and loader. The world is read from the game log. Without a running game
//! the presence says the player is idle in the launcher.
use crate::{auth, config, nbt};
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
/// How often the presence is sent again, so it comes back after Discord is (re)started.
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
    presence(details, state, &g.player, g.uuid.as_deref(), started)
}

/// Shown while no game is running.
fn idle_activity(account: Option<(&str, &str)>, started: u64) -> Value {
    let (name, uuid) = match account {
        Some((n, u)) => (n, Some(u)),
        None => ("Player", None),
    };
    presence("Idle in launcher".into(), "No game running".into(), name, uuid, started)
}

fn presence(details: String, state: String, player: &str, uuid: Option<&str>, started: u64) -> Value {
    let head = uuid.unwrap_or("MHF_Steve");
    json!({
        "details": text(details),
        "state": text(state),
        "timestamps": { "start": started },
        "assets": {
            "large_image": LARGE_IMAGE,
            "large_text": "EmeraldLauncher",
            "small_image": format!("https://mc-heads.net/avatar/{head}/128.png"),
            "small_text": text(player.to_string()),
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

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

struct Session {
    id: u64,
    game: Game,
    place: Place,
    launched: SystemTime,
    started: u64,
}

/// Running games, oldest first. The newest one is shown.
#[derive(Default)]
struct Board(Vec<Session>);

impl Board {
    fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Start(id, game) => self.0.push(Session { id, game, place: Place::Menu, launched: SystemTime::now() - Duration::from_secs(2), started: now() }),
            Msg::Event(id, e) => {
                if let Some(s) = self.0.iter_mut().find(|s| s.id == id) {
                    s.place = match e {
                        Event::LocalWorld => Place::World(opened_world(&s.game.game_dir, s.launched).unwrap_or_else(|| "Singleplayer".into())),
                        Event::Server => Place::Server,
                        Event::Left => Place::Menu,
                    };
                }
            }
            Msg::End(id) => self.0.retain(|s| s.id != id),
        }
    }

    fn activity(&self, account: Option<(&str, &str)>, launcher_started: u64) -> Value {
        match self.0.last() {
            Some(s) => activity(&s.game, &s.place, s.started),
            None => idle_activity(account, launcher_started),
        }
    }
}

/// Owns the only Discord connection; closing the launcher closes it, which clears the presence.
/// Updates are only sent when the activity changed (Discord is not re-sent the same JSON every tick),
/// and a dead pipe gets one immediate reconnect + retry, like Modrinth's `reconnect_if_fail`.
fn worker(rx: Receiver<Msg>, app_id: String) {
    let launcher_started = now();
    let mut board = Board::default();
    let mut pipe: Option<Pipe> = None;
    let mut shown: Option<Value> = None;
    let mut nonce = 0;
    loop {
        // the account file is only read while idle (a running game carries its own player)
        let account = if board.0.is_empty() { auth::load() } else { None };
        let want = board.activity(account.as_ref().map(|a| (a.name.as_str(), a.uuid.as_str())), launcher_started);
        if pipe.is_none() || shown.as_ref() != Some(&want) {
            for _ in 0..2 {
                if pipe.is_none() {
                    pipe = connect(&app_id);
                    shown = None;
                }
                let Some(p) = pipe.as_mut() else { break };
                nonce += 1;
                if set_activity(p, want.clone(), nonce).is_ok() {
                    shown = Some(want);
                    break;
                }
                pipe = None;
            }
        }
        match rx.recv_timeout(RETRY) {
            Ok(msg) => board.apply(msg),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// The worker's inbox; `None` when no Discord application ID is configured.
fn inbox() -> Option<Sender<Msg>> {
    static INBOX: OnceLock<Option<Sender<Msg>>> = OnceLock::new();
    INBOX
        .get_or_init(|| {
            let app_id = config::discord_app_id();
            (!app_id.is_empty()).then(|| {
                let (tx, rx) = mpsc::channel();
                let _ = std::thread::Builder::new().name("discord-rpc".into()).spawn(move || worker(rx, app_id));
                tx
            })
        })
        .clone()
}

/// Shows the launcher's idle presence; call once at startup.
pub fn init() {
    let _ = inbox();
}

/// Handle used by the log reader threads.
#[derive(Clone)]
pub struct Feed {
    id: u64,
    tx: Option<Sender<Msg>>,
}

impl Feed {
    pub fn line(&self, line: &str) {
        if let (Some(tx), Some(e)) = (&self.tx, parse_line(line)) {
            let _ = tx.send(Msg::Event(self.id, e));
        }
    }
}

/// The presence of one game; dropping it returns to the previous game or to idle.
pub struct Presence(Feed);

impl Presence {
    pub fn start(game: Game) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let tx = inbox();
        if let Some(tx) = &tx {
            let _ = tx.send(Msg::Start(id, game));
        }
        Presence(Feed { id, tx })
    }

    pub fn feed(&self) -> Feed {
        self.0.clone()
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        if let Some(tx) = &self.0.tx {
            let _ = tx.send(Msg::End(self.0.id));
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

    #[test]
    fn idle_and_back() {
        let mut b = Board::default();
        let idle = b.activity(Some(("Alex", "u1")), 1);
        assert_eq!(idle["details"], "Idle in launcher");
        assert_eq!(idle["assets"]["small_image"], "https://mc-heads.net/avatar/u1/128.png");
        assert_eq!(b.activity(None, 1)["assets"]["small_image"], "https://mc-heads.net/avatar/MHF_Steve/128.png");
        b.apply(Msg::Start(1, game()));
        b.apply(Msg::Start(2, Game { version: "1.20.1".into(), ..game() }));
        b.apply(Msg::Event(2, Event::Server));
        assert_eq!(b.activity(None, 1)["details"], "Multiplayer server");
        b.apply(Msg::End(2));
        assert_eq!(b.activity(None, 1)["details"], "In the menu");
        b.apply(Msg::End(1));
        assert_eq!(b.activity(None, 1)["details"], "Idle in launcher");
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
