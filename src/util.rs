//! Small shared pieces: errors with exit codes, subprocesses, hc, time, atomic JSON, file locks.
use serde_json::Value;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub struct Fail {
    pub code: i32,
    pub msg: String,
}
pub type Res<T> = Result<T, Fail>;

pub fn fail(msg: impl Into<String>) -> Fail {
    Fail { code: 1, msg: msg.into() }
}
#[macro_export]
macro_rules! bail {
    ($($a:tt)*) => { return Err($crate::util::fail(format!($($a)*))) };
}
impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Self {
        fail(e.to_string())
    }
}
impl From<serde_json::Error> for Fail {
    fn from(e: serde_json::Error) -> Self {
        fail(e.to_string())
    }
}

pub struct Out {
    pub code: i32,
    pub out: String,
    pub err: String,
}
impl Out {
    pub fn ok(&self) -> bool {
        self.code == 0
    }
}

/// Run a command and capture its output. Only a failure to start it is an error.
pub fn exec(argv: &[&str], cwd: Option<&Path>, input: Option<&str>) -> Res<Out> {
    let mut c = Command::new(argv[0]);
    c.args(&argv[1..]).stdout(Stdio::piped()).stderr(Stdio::piped());
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    let mut child = c.spawn().map_err(|e| fail(format!("{}: {e}", argv[0])))?;
    if let Some(text) = input {
        let mut stdin = child.stdin.take().unwrap();
        let _ = stdin.write_all(text.as_bytes());
    }
    let o = child.wait_with_output()?;
    Ok(Out {
        code: o.status.code().unwrap_or(1),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    })
}
pub fn run(argv: &[&str]) -> Res<Out> {
    exec(argv, None, None)
}
/// Trimmed stdout, or the command's own error text.
pub fn must(argv: &[&str]) -> Res<String> {
    let o = run(argv)?;
    if !o.ok() {
        let m = if !o.err.trim().is_empty() { o.err.trim() } else { o.out.trim() };
        return Err(fail(if m.is_empty() { format!("{} failed", argv[0]) } else { m.to_string() }));
    }
    Ok(o.out.trim().to_string())
}
/// Run and ignore everything (the shell's `cmd >/dev/null 2>&1 || true`).
pub fn quiet(argv: &[&str]) -> bool {
    run(argv).map(|o| o.ok()).unwrap_or(false)
}
pub fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(|s| s.as_str()).collect()
}

pub fn git(repo: &Path, args: &[&str]) -> Res<String> {
    let dir = repo.to_string_lossy();
    let mut argv = vec!["git", "-C", &dir];
    argv.extend_from_slice(args);
    must(&argv)
}
pub fn git_ok(repo: &Path, args: &[&str]) -> bool {
    let dir = repo.to_string_lossy();
    let mut argv = vec!["git", "-C", &dir];
    argv.extend_from_slice(args);
    quiet(&argv)
}
pub fn branch_exists(repo: &Path, b: &str) -> bool {
    git_ok(repo, &["rev-parse", "-q", "--verify", &format!("refs/heads/{b}")])
}
/// Resolved commit of a ref, or "" when it does not exist.
pub fn commit(repo: &Path, r: &str) -> String {
    if r.is_empty() {
        return String::new();
    }
    git(repo, &["rev-parse", "-q", "--verify", &format!("{r}^{{commit}}")]).unwrap_or_default()
}
pub fn same_commit(repo: &Path, a: &str, b: &str) -> bool {
    let x = commit(repo, a);
    !x.is_empty() && x == commit(repo, b)
}
/// First lines of `git status --porcelain`, or "" for a clean checkout.
pub fn dirty(wt: &Path) -> String {
    let s = git(wt, &["status", "--porcelain"]).unwrap_or_default();
    s.lines().take(5).collect::<Vec<_>>().join("\n")
}

// ---- hc (herdr-core) ----

/// Strict: a failing or malformed answer is an error, never "the terminal is gone".
pub fn hc_json(args: &[&str]) -> Res<Value> {
    let mut argv = vec!["hc"];
    argv.extend_from_slice(args);
    let o = must(&argv)?;
    let v: Value = serde_json::from_str(&o).map_err(|_| fail("hc returned invalid JSON"))?;
    if v.get("error").is_some_and(truthy) {
        return Err(fail("hc rejected the request"));
    }
    Ok(v)
}
/// Lenient: None when the terminal is unknown or hc does not answer.
pub fn hc_get(t: &str) -> Option<Value> {
    let o = run(&["hc", "get", t]).ok()?;
    if !o.ok() {
        return None;
    }
    serde_json::from_str(&o.out).ok()
}
pub fn live(t: &str) -> bool {
    hc_get(t).is_some_and(|v| v["state"] == "live")
}
pub fn status(t: &str) -> String {
    hc_get(t).and_then(|v| v["status"]["state"].as_str().map(String::from)).unwrap_or_else(|| "-".into())
}
pub fn turn(t: &str) -> i64 {
    hc_get(t).and_then(|v| v["turn"].as_i64()).unwrap_or(0)
}
pub fn hc_read(t: &str, lines: usize) -> String {
    run(&["hc", "read", t, "--lines", &lines.to_string()]).map(|o| o.out).unwrap_or_default()
}
pub fn label_of(v: &Value, key: &str) -> String {
    v["labels"][key].as_str().unwrap_or("").to_string()
}

// ---- JSON helpers ----

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}
/// A field as text: strings as they are, numbers printed, anything else "".
pub fn text(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
pub fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

pub fn atomic_write(path: &Path, body: &[u8]) -> Res<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.{}", path.file_name().unwrap().to_string_lossy(), hex(8)));
    let result = (|| -> Res<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(body)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
pub fn atomic_json(path: &Path, value: &Value) -> Res<()> {
    let mut body = serde_json::to_string_pretty(value)?;
    body.push('\n');
    atomic_write(path, body.as_bytes())
}

/// Exclusive advisory lock, released when the returned file is dropped.
pub fn lock(path: &Path) -> Res<File> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    let f = OpenOptions::new().create(true).append(true).open(path)?;
    f.lock()?;
    Ok(f)
}

pub fn hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).expect("/dev/urandom");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn epoch() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
fn civil(secs: u64) -> (i64, u32, u32, u64, u64, u64) {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}
/// UTC timestamp, the same shape the registry has always used.
pub fn now() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (y, m, day, h, mi, s) = civil(d.as_secs());
    format!("{y:04}-{m:02}-{day:02}T{h:02}:{mi:02}:{s:02}.{:06}+00:00", d.subsec_micros())
}
/// Local wall-clock time through `date`, for file names and messages.
pub fn date(format: &str) -> String {
    must(&["date", format]).unwrap_or_else(|_| epoch().to_string())
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}
pub fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}
/// Every wait in the tool goes through here. LEXA_FLOW_TEST_FAST (tests only) turns seconds into
/// milliseconds, so the waiting loops of babysit, watch, wait-review and merge --wait can be tested.
pub fn sleep(secs: u64) {
    let unit = if env("LEXA_FLOW_TEST_FAST").is_some() { 1 } else { 1000 };
    std::thread::sleep(std::time::Duration::from_millis(secs * unit));
}
pub fn p(s: &str) -> &Path {
    Path::new(s)
}
pub fn show(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
