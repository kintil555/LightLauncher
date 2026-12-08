use crate::auth;
use crate::loader;
use crate::mojang::{self, Downloads, VersionEntry};
use crate::runtime;
use crate::store;
use crate::notify::Notify;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub type Logs = Arc<Mutex<HashMap<String, LogBuf>>>;

/// Log lines of one instance. `dropped` counts lines trimmed from the front, so the UI can ask only for
/// lines it has not seen (`since`) instead of copying the whole buffer on every progress event.
#[derive(Default)]
pub struct LogBuf {
    pub dropped: usize,
    pub lines: Vec<String>,
}

impl LogBuf {
    /// Lines from absolute index `since` on, and the absolute index of the first one returned.
    pub fn since(&self, since: usize) -> (usize, Vec<String>) {
        let total = self.dropped + self.lines.len();
        if since < self.dropped || since > total {
            return (self.dropped, self.lines.clone());
        }
        (since, self.lines[since - self.dropped..].to_vec())
    }
}

/// Longest single log line kept; a game printing without newlines must not grow memory forever.
const MAX_LINE: usize = 16 * 1024;

/// Max log lines kept per instance (the game can print forever; the oldest lines are dropped).
const MAX_LOG_LINES: usize = 4000;

/// Appends a log line, keeping memory bounded.
pub fn push_log(logs: &Logs, id: &str, msg: String) {
    let mut g = logs.lock().unwrap();
    let b = g.entry(id.to_string()).or_default();
    b.lines.push(msg);
    if b.lines.len() > MAX_LOG_LINES + 500 {
        let n = b.lines.len() - MAX_LOG_LINES;
        b.lines.drain(..n);
        b.dropped += n;
    }
}
/// instance id -> child (None while still preparing files)
pub type Running = Arc<Mutex<HashMap<String, Option<Arc<Mutex<Child>>>>>>;

const OFFLINE_UUID: &str = "00000000-0000-0000-0000-000000000000";
const PLAYER: &str = "Player";
const OFFLINE: (&str, &str, &str, &str) = (PLAYER, OFFLINE_UUID, "0", "legacy");

fn os_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn arch() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86"
    }
}

fn rules_ok(rules: &Value) -> bool {
    let Some(arr) = rules.as_array() else { return true };
    let mut allowed = false;
    for r in arr {
        let mut m = true;
        if let Some(os) = r.get("os") {
            if let Some(n) = os["name"].as_str() {
                if n != os_name() {
                    m = false;
                }
            }
            if let Some(a) = os["arch"].as_str() {
                if a != arch() {
                    m = false;
                }
            }
        }
        if r.get("features").is_some() {
            m = false;
        }
        if m {
            allowed = r["action"].as_str() == Some("allow");
        }
    }
    allowed
}

pub fn fetch(url: &str, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        return Ok(());
    }
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let resp = ureq::get(url).call().map_err(|e| e.to_string())?;
    let tmp = PathBuf::from(format!("{}.part", dest.display()));
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp.into_reader(), &mut f).map_err(|e| e.to_string())?;
    drop(f);
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

pub fn par_fetch(jobs: Vec<(String, PathBuf)>, threads: usize, dls: &Downloads, id: u64, ctx: &Notify) -> Result<(), String> {
    mojang::update(dls, id, |d| d.total = jobs.len() as u64);
    let queue = Arc::new(Mutex::new(jobs));
    let done = Arc::new(AtomicU64::new(0));
    let err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let handles: Vec<_> = (0..threads)
        .map(|_| {
            let (queue, done, err, dls, ctx) = (queue.clone(), done.clone(), err.clone(), dls.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                if err.lock().unwrap().is_some() {
                    break;
                }
                let job = queue.lock().unwrap().pop();
                let Some((url, dest)) = job else { break };
                let mut r = fetch(&url, &dest);
                if r.is_err() {
                    r = fetch(&url, &dest);
                }
                match r {
                    Ok(()) => {
                        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                        if n % 8 == 0 || n == 1 {
                            mojang::update(&dls, id, |d| d.done = n);
                            ctx.request_repaint();
                        }
                    }
                    Err(e) => *err.lock().unwrap() = Some(format!("{url}: {e}")),
                }
            })
        })
        .collect();
    for h in handles {
        let _ = h.join();
    }
    let total = done.load(Ordering::Relaxed);
    mojang::update(dls, id, |d| d.done = total);
    let e = err.lock().unwrap().take();
    match e {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn extract_natives(jar: &Path, out: &Path) -> Result<(), String> {
    let f = std::fs::File::open(jar).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let name = e.name().to_string();
        if e.is_dir() || name.starts_with("META-INF") {
            continue;
        }
        let Some(file_name) = Path::new(&name).file_name() else { continue };
        let mut o = std::fs::File::create(out.join(file_name)).map_err(|e| e.to_string())?;
        std::io::copy(&mut e, &mut o).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn subst(s: &str, map: &HashMap<&str, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in map {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

fn collect_args(v: &Value, key: &str, map: &HashMap<&str, String>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(arr) = v["arguments"][key].as_array() {
        for a in arr {
            match a {
                Value::String(s) => out.push(subst(s, map)),
                Value::Object(_) => {
                    if rules_ok(&a["rules"]) {
                        match &a["value"] {
                            Value::String(s) => out.push(subst(s, map)),
                            Value::Array(l) => {
                                for s in l.iter().filter_map(|s| s.as_str()) {
                                    out.push(subst(s, map));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Stops the game and everything it started. With a wrapper (`gamemoderun`, `prime-run`, ...) the child is
/// the wrapper, and killing only it left Java running in the background, holding its RAM.
pub fn stop(running: &Running, id: &str) {
    let child = running.lock().unwrap().get(id).cloned().flatten();
    let Some(child) = child else { return };
    let mut c = child.lock().unwrap();
    if matches!(c.try_wait(), Ok(Some(_))) {
        return;
    }
    let pid = c.id().to_string();
    #[cfg(windows)]
    let tree = {
        use std::os::windows::process::CommandExt;
        Command::new("taskkill").args(["/T", "/F", "/PID", &pid]).creation_flags(0x0800_0000).stdout(Stdio::null()).stderr(Stdio::null()).status()
    };
    // the game runs in its own process group (see `run`), so the group id is its pid
    #[cfg(not(windows))]
    let tree = Command::new("kill").args(["-KILL", "--", &format!("-{pid}")]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if !tree.map(|s| s.success()).unwrap_or(false) {
        let _ = c.kill();
    }
}

/// Physical memory in MB (0 when unknown).
pub fn total_ram_mb() -> u64 {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:"))?.split_whitespace().nth(1)?.parse::<u64>().ok())
            .map_or(0, |kb| kb / 1024)
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("sysctl").args(["-n", "hw.memsize"]).output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok()).map_or(0, |b| b / 1024 / 1024)
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        struct MemoryStatusEx {
            length: u32,
            memory_load: u32,
            total_phys: u64,
            avail_phys: u64,
            total_page_file: u64,
            avail_page_file: u64,
            total_virtual: u64,
            avail_virtual: u64,
            avail_extended_virtual: u64,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
        }
        let mut m = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, memory_load: 0, total_phys: 0, avail_phys: 0, total_page_file: 0, avail_page_file: 0, total_virtual: 0, avail_virtual: 0, avail_extended_virtual: 0 };
        // SAFETY: `m` is a correctly sized MEMORYSTATUSEX with `dwLength` set, as the API requires.
        if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { m.total_phys / 1024 / 1024 } else { 0 }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        0
    }
}

/// Heap size actually given to Java: never more than physical RAM minus 2 GB for the OS (min 512 MB), so a
/// too-high setting (e.g. copied from another PC) cannot push the whole machine into swap.
fn safe_heap(want: u32) -> u32 {
    let total = total_ram_mb();
    if total == 0 {
        return want;
    }
    want.min(total.saturating_sub(2048).max(512) as u32)
}

pub fn launch(inst: store::Instance, entry: VersionEntry, dls: Downloads, ctx: Notify, logs: Logs, running: Running) {
    running.lock().unwrap().insert(inst.id.clone(), None);
    ctx.request_repaint();
    std::thread::spawn(move || {
        let log = {
            let (logs, id, ctx) = (logs.clone(), inst.id.clone(), ctx.clone());
            move |m: String| {
                push_log(&logs, &id, m);
                ctx.request_repaint();
            }
        };
        if let Err(e) = run(&inst, &entry, &dls, &ctx, &log, &running) {
            log(format!("ERROR: {e}"));
            running.lock().unwrap().remove(&inst.id);
            ctx.request_repaint();
        }
    });
}

/// Everything the game needs on disk, ready to build the command line from.
struct Prepared {
    v: Value,
    java: String,
    cp: Vec<PathBuf>,
    version_name: String,
    game_dir: PathBuf,
    assets_root: PathBuf,
    ai_id: String,
    natives_dir: PathBuf,
    libs_dir: PathBuf,
}

/// Installs an instance the way the Modrinth App does on creation: Java runtime, loader, libraries, client jar
/// and assets, so the first Play starts right away. The instance is marked busy (not running) meanwhile.
pub fn install(inst: store::Instance, entry: VersionEntry, dls: Downloads, ctx: Notify, logs: Logs, running: Running) {
    running.lock().unwrap().insert(inst.id.clone(), None);
    ctx.request_repaint();
    std::thread::spawn(move || {
        let log = |m: String| {
            push_log(&logs, &inst.id, m);
            ctx.request_repaint();
        };
        match prepare(&inst, &entry, &dls, &ctx, &log) {
            Ok(_) => log(format!("Minecraft {} is installed and ready to play", entry.id)),
            Err(e) => log(format!("ERROR: {e}")),
        }
        running.lock().unwrap().remove(&inst.id);
        ctx.request_repaint();
    });
}

fn prepare(inst: &store::Instance, entry: &VersionEntry, dls: &Downloads, ctx: &Notify, log: &dyn Fn(String)) -> Result<Prepared, String> {
    let root = store::root();
    let vdir = store::versions_dir().join(&entry.id);
    let vjson_path = vdir.join(format!("{}.json", entry.id));
    std::fs::create_dir_all(&vdir).map_err(|e| e.to_string())?;
    if !vjson_path.exists() {
        fetch(&entry.url, &vjson_path)?;
    }
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&vjson_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let major = v["javaVersion"]["majorVersion"].as_u64().unwrap_or(8) as u32;
    let mut java = runtime::ensure(&inst.java, major, dls, ctx, log)?;
    let mut v = v;
    let mut version_name = entry.id.clone();
    if inst.loader != "vanilla" {
        let id = loader::ensure(&inst.loader, entry, &inst.loader_version, &java, dls, ctx, log)?;
        let path = store::versions_dir().join(&id).join(format!("{id}.json"));
        let child: Value = serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        v = loader::merge(&v, &child);
        version_name = id;
    }
    if let Some(j) = v["javaVersion"]["majorVersion"].as_u64() {
        log(format!("This version needs Java {j}+"));
        if j as u32 > major {
            java = runtime::ensure(&inst.java, j as u32, dls, ctx, log)?;
        }
    }

    // ---- libraries + client jar ----
    let libs_dir = root.join("libraries");
    let mut jobs: Vec<(String, PathBuf)> = Vec::new();
    let mut cp: Vec<PathBuf> = Vec::new();
    let mut native_jars: Vec<PathBuf> = Vec::new();
    for lib in v["libraries"].as_array().ok_or("no libraries")? {
        if !rules_ok(&lib["rules"]) {
            continue;
        }
        if let Some((path, url)) = loader::artifact(lib) {
            let dest = libs_dir.join(path);
            if !url.is_empty() {
                jobs.push((url, dest.clone()));
            } else if !dest.exists() {
                return Err(format!("missing installer library {}; reinstall the loader", dest.display()));
            }
            if !cp.contains(&dest) {
                cp.push(dest);
            }
        }
        if let Some(cls) = lib["natives"][os_name()].as_str() {
            let cls = cls.replace("${arch}", "64");
            let n = &lib["downloads"]["classifiers"][cls.as_str()];
            if let (Some(path), Some(url)) = (n["path"].as_str(), n["url"].as_str()) {
                let dest = libs_dir.join(path);
                jobs.push((url.to_string(), dest.clone()));
                native_jars.push(dest);
            }
        }
    }
    let client = &v["downloads"]["client"];
    let jar = store::jar_path(&entry.id);
    jobs.push((client["url"].as_str().ok_or("no client jar")?.to_string(), jar.clone()));
    let id = mojang::begin(dls, format!("Libraries {}", entry.id), true);
    let r = par_fetch(jobs, 8, dls, id, ctx);
    mojang::finish(dls, id, r.clone());
    r?;
    let natives_dir = vdir.join("natives");
    for nj in &native_jars {
        extract_natives(nj, &natives_dir)?;
    }
    std::fs::create_dir_all(&natives_dir).map_err(|e| e.to_string())?;
    // Loader profiles expect the client jar to be named after the profile (Forge's ignoreList).
    if version_name != entry.id {
        let copy = store::jar_path(&version_name);
        if !copy.exists() {
            std::fs::copy(&jar, &copy).map_err(|e| e.to_string())?;
        }
        cp.push(copy);
    } else {
        cp.push(jar);
    }

    // ---- assets ----
    let assets_root = root.join("assets");
    let ai = &v["assetIndex"];
    let ai_id = ai["id"].as_str().ok_or("no assetIndex")?.to_string();
    let idx_path = assets_root.join("indexes").join(format!("{ai_id}.json"));
    fetch(ai["url"].as_str().ok_or("no assetIndex url")?, &idx_path)?;
    let idx: Value = serde_json::from_str(&std::fs::read_to_string(&idx_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let objects = idx["objects"].as_object().ok_or("bad asset index")?;
    let mut ajobs = Vec::new();
    for (_, o) in objects {
        if let Some(h) = o["hash"].as_str() {
            let p = &h[..2];
            ajobs.push((
                format!("https://resources.download.minecraft.net/{p}/{h}"),
                assets_root.join("objects").join(p).join(h),
            ));
        }
    }
    let aid = mojang::begin(dls, format!("Assets {ai_id}"), true);
    let r = par_fetch(ajobs, 16, dls, aid, ctx);
    mojang::finish(dls, aid, r.clone());
    r?;

    let game_dir = store::instance_dir(&inst.id);
    std::fs::create_dir_all(&game_dir).map_err(|e| e.to_string())?;
    let virtual_assets = idx["virtual"].as_bool().unwrap_or(false);
    let to_resources = idx["map_to_resources"].as_bool().unwrap_or(false);
    if virtual_assets || to_resources {
        for (name, o) in objects {
            let Some(h) = o["hash"].as_str() else { continue };
            let src = assets_root.join("objects").join(&h[..2]).join(h);
            for (flag, base) in [(virtual_assets, assets_root.join("virtual").join("legacy")), (to_resources, game_dir.join("resources"))] {
                if !flag {
                    continue;
                }
                let dst = base.join(name);
                if !dst.exists() {
                    if let Some(p) = dst.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    let _ = std::fs::copy(&src, &dst);
                }
            }
        }
    }

    Ok(Prepared { v, java, cp, version_name, game_dir, assets_root, ai_id, natives_dir, libs_dir })
}

fn run(
    inst: &store::Instance,
    entry: &VersionEntry,
    dls: &Downloads,
    ctx: &Notify,
    log: &(impl Fn(String) + Clone + Send + 'static),
    running: &Running,
) -> Result<(), String> {
    let Prepared { v, java, cp, version_name, game_dir, assets_root, ai_id, natives_dir, libs_dir } = prepare(inst, entry, dls, ctx, log)?;
    // ---- arguments ----
    let sep = if cfg!(windows) { ";" } else { ":" };
    let classpath = cp.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(sep);
    let (pname, puuid, ptoken, ptype): (String, String, String, String) = match auth::ensure_fresh(&store::client_id()) {
        Ok(Some(a)) => {
            log(format!("Playing as {}", a.name));
            (a.name, a.uuid, a.mc_token, "msa".into())
        }
        Ok(None) => (OFFLINE.0.into(), OFFLINE.1.into(), OFFLINE.2.into(), OFFLINE.3.into()),
        Err(e) => {
            log(format!("Microsoft session problem ({e}); launching offline"));
            (OFFLINE.0.into(), OFFLINE.1.into(), OFFLINE.2.into(), OFFLINE.3.into())
        }
    };
    let rpc_player = pname.clone();
    let rpc_uuid = (ptype == "msa").then(|| puuid.clone());
    let mut map: HashMap<&str, String> = HashMap::new();
    map.insert("auth_player_name", pname);
    map.insert("version_name", version_name);
    map.insert("game_directory", game_dir.display().to_string());
    map.insert("assets_root", assets_root.display().to_string());
    map.insert("assets_index_name", ai_id.clone());
    map.insert("auth_uuid", puuid);
    map.insert("auth_access_token", ptoken);
    map.insert("clientid", "".into());
    map.insert("auth_xuid", "".into());
    map.insert("user_type", ptype);
    map.insert("version_type", v["type"].as_str().unwrap_or("release").into());
    map.insert("natives_directory", natives_dir.display().to_string());
    map.insert("launcher_name", "EmeraldLauncher".into());
    map.insert("launcher_version", "0.2".into());
    map.insert("classpath", classpath);
    map.insert("classpath_separator", sep.into());
    map.insert("library_directory", libs_dir.display().to_string());
    map.insert("user_properties", "{}".into());
    map.insert("game_assets", assets_root.join("virtual").join("legacy").display().to_string());

    let heap = safe_heap(inst.max_ram);
    if heap < inst.max_ram {
        log(format!("Memory limit lowered from {} MB to {heap} MB: this PC has {} MB of RAM", inst.max_ram, total_ram_mb()));
    }
    let mut args: Vec<String> = vec![format!("-Xmx{heap}M")];
    if v["arguments"].is_object() {
        args.extend(collect_args(&v, "jvm", &map));
        args.push(v["mainClass"].as_str().ok_or("no mainClass")?.to_string());
        args.extend(collect_args(&v, "game", &map));
    } else {
        args.push(format!("-Djava.library.path={}", natives_dir.display()));
        args.push("-cp".into());
        args.push(map["classpath"].clone());
        args.push(v["mainClass"].as_str().ok_or("no mainClass")?.to_string());
        let old = v["minecraftArguments"].as_str().ok_or("no arguments")?;
        args.extend(old.split_whitespace().map(|s| subst(s, &map)));
    }

    let o = &inst.extra;
    // Extra JVM arguments go right after -Xmx.
    args.splice(1..1, o.java_args.split_whitespace().map(String::from));
    if o.fullscreen {
        args.push("--fullscreen".into());
    } else if o.width > 0 && o.height > 0 {
        args.extend(["--width".to_string(), o.width.to_string(), "--height".to_string(), o.height.to_string()]);
    }

    run_hook("pre-launch", &o.pre_launch, inst, &game_dir, log)?;
    log(format!("Launching with {java}"));
    let wrapper: Vec<String> = o.wrapper.split_whitespace().map(String::from).collect();
    let mut cmd = match wrapper.split_first() {
        Some((w, rest)) => {
            let mut c = Command::new(w);
            c.args(rest).arg(&java);
            c
        }
        None => Command::new(&java),
    };
    for line in o.env_vars.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            if !k.is_empty() {
                cmd.env(k, v.trim());
            }
        }
    }
    cmd.args(&args).current_dir(&game_dir).stdout(Stdio::piped()).stderr(Stdio::piped());
    // own process group, so Stop can kill the wrapper and Java together
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("cannot start '{java}': {e}"))?;
    let out = child.stdout.take();
    let errp = child.stderr.take();
    let child = Arc::new(Mutex::new(child));
    running.lock().unwrap().insert(inst.id.clone(), Some(child.clone()));
    ctx.request_repaint();
    // back to the idle presence when the game exits
    let presence = crate::discord::Presence::start(crate::discord::Game {
        game_dir: game_dir.clone(),
        version: inst.version.clone(),
        loader: inst.loader.clone(),
        loader_version: inst.loader_version.clone(),
        player: rpc_player,
        uuid: rpc_uuid,
    });
    fn pump(r: Option<impl Read + Send + 'static>, log: impl Fn(String) + Send + 'static, feed: crate::discord::Feed) {
        if let Some(r) = r {
            std::thread::spawn(move || {
                use std::io::BufRead;
                // `take` bounds one line: an endless line without '\n' is cut into MAX_LINE pieces
                let mut r = BufReader::new(r);
                let mut line = Vec::new();
                loop {
                    line.clear();
                    match (&mut r).take(MAX_LINE as u64).read_until(b'\n', &mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let text = String::from_utf8_lossy(&line).trim_end().to_string();
                    feed.line(&text);
                    log(text);
                }
            });
        }
    }
    pump(out, log.clone(), presence.feed());
    pump(errp, log.clone(), presence.feed());
    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let st = child.lock().unwrap().try_wait();
        match st {
            Ok(Some(s)) => {
                log(format!("Game exited: {s}"));
                break;
            }
            Ok(None) => {}
            Err(e) => {
                log(format!("wait error: {e}"));
                break;
            }
        }
    }
    drop(presence);
    running.lock().unwrap().remove(&inst.id);
    ctx.request_repaint();
    if let Err(e) = run_hook("post-exit", &o.post_exit, inst, &game_dir, log) {
        log(e);
    }
    Ok(())
}

/// Runs a user-defined shell command in the game folder. `INST_ID`, `INST_NAME`, `INST_DIR` and
/// `INST_MC_VER` are set for it. An empty command does nothing.
fn run_hook(label: &str, line: &str, inst: &store::Instance, dir: &Path, log: &impl Fn(String)) -> Result<(), String> {
    if line.trim().is_empty() {
        return Ok(());
    }
    log(format!("Running {label} hook: {line}"));
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("cmd");
        c.args(["/C", line]);
        c
    };
    #[cfg(not(windows))]
    let mut c = {
        let mut c = Command::new("sh");
        c.args(["-c", line]);
        c
    };
    c.current_dir(dir).env("INST_ID", &inst.id).env("INST_NAME", &inst.name).env("INST_DIR", dir).env("INST_MC_VER", &inst.version);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let st = c.status().map_err(|e| format!("{label} hook failed to start: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("{label} hook exited with {st}"))
    }
}
