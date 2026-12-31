//! Keep the downloaded EXE / app / distro install as a permanent entry point.
//! A signed build becomes current only after its own Tauri setup has started.
use super::RELEASES;
use reqwest::blocking::Client;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};
use tauri::AppHandle;

const KEY: &str = include_str!("../../../packaging/alpha-public.hex");
const MAX_METADATA: u64 = 2048;
const MAX_BYTES: u64 = 256 * 1024 * 1024;
const INVALID: &str = "업데이트 서명 또는 배포 정보가 올바르지 않습니다.";
const DAMAGED: &str = "업데이트 파일을 검증할 수 없습니다.";
const STORAGE: &str = "업데이트를 저장하지 못했습니다.";
const OFFLINE: &str = "업데이트 서버에 연결하지 못했습니다.";
const SKIP: &str = "이번 업데이트를 건너뛰었습니다.";
const INTERRUPTED: &str = "이전 업데이트를 실행할 수 없습니다. 릴리스에서 직접 설치하세요.";
const ELEVATED: &str = "관리자 권한으로 실행 중입니다. 완전 종료 후 일반 권한으로 열어 주세요.";
type Result<T> = std::result::Result<T, &'static str>;

#[cfg(target_os = "windows")]
const ASSET: &str = "Acrux-Alpha.exe";
#[cfg(target_os = "linux")]
const ASSET: &str = "Acrux-linux-x86_64.tar.gz";
#[cfg(target_os = "macos")]
const ASSET: &str = "Acrux-macos-universal.zip";
#[cfg(target_os = "windows")]
const EXECUTABLE: &str = "Acrux-Alpha.exe";
#[cfg(target_os = "linux")]
const EXECUTABLE: &str = "acrux";
#[cfg(target_os = "macos")]
const EXECUTABLE: &str = "Acrux.app/Contents/MacOS/acrux";

#[derive(Clone, Copy, Serialize)]
struct Progress {
    phase: &'static str,
    run: u64,
    percent: u64,
}
static PROGRESS: Mutex<Progress> = Mutex::new(Progress {
    phase: "checking",
    run: 0,
    percent: 0,
});
// The OS closes the handle when the old process exits, after Tauri has released
// the single-instance mutex/socket on the main thread.
static HANDOFF: OnceLock<File> = OnceLock::new();

fn progress() -> std::sync::MutexGuard<'static, Progress> {
    PROGRESS.lock().unwrap_or_else(|p| p.into_inner())
}

fn advance(phase: &'static str, run: u64, percent: u64) -> Result<()> {
    let mut p = progress();
    if matches!(p.phase, "ready" | "starting") {
        return Err(SKIP);
    }
    *p = Progress {
        phase,
        run,
        percent,
    };
    Ok(())
}

pub(crate) fn status(app: &AppHandle, skip: bool) -> serde_json::Value {
    if skip {
        resume(app, Some(SKIP));
    }
    serde_json::json!(*progress())
}

struct Installed {
    run: u64,
    commit: &'static str,
    root: PathBuf,
}

fn elevated() -> bool {
    #[cfg(unix)]
    unsafe {
        libc::geteuid() == 0 || libc::geteuid() != libc::getuid()
    }
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0
    }
}

pub(super) fn enabled(issue: Option<&str>) -> bool {
    issue != Some(INTERRUPTED) && Installed::current().is_some()
}

impl Installed {
    fn current() -> Option<Self> {
        // Local builds, other repositories and Android never install desktop releases.
        if cfg!(debug_assertions)
            || option_env!("GITHUB_REPOSITORY") != Some("XxErone2xX/Acrux-app")
            || option_env!("GITHUB_REF") != Some("refs/heads/dev")
            || !cfg!(any(target_arch = "x86_64", target_os = "macos"))
        {
            return None;
        }
        // Never launch a user-writable cached binary from an elevated process.
        if elevated() {
            return None;
        }
        Some(Self {
            run: option_env!("GITHUB_RUN_NUMBER")?.parse().ok()?,
            commit: option_env!("GITHUB_SHA")?,
            root: dirs::data_local_dir()?
                .join("com.acrux.next/alpha-updates")
                .join(std::env::consts::OS),
        })
    }

    fn directory(&self) -> PathBuf {
        self.root.join(format!("{}-{}", self.run, self.commit))
    }

    fn managed(&self) -> bool {
        let Ok(path) = std::env::current_exe().and_then(fs::canonicalize) else {
            return false;
        };
        self.directory()
            .join(EXECUTABLE)
            .canonicalize()
            .is_ok_and(|exe| exe == path)
    }

    fn newer(&self, release: &Release) -> bool {
        release.run > self.run && release.commit != self.commit
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    format: String,
    run: u64,
    commit: String,
    asset: String,
    size: u64,
    sha256: String,
    executable: String,
}

fn hex<const N: usize>(bytes: &[u8]) -> Result<[u8; N]> {
    if bytes.len() != N * 2 || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return Err(INVALID);
    }
    let mut output = [0; N];
    for (out, pair) in output.iter_mut().zip(bytes.chunks_exact(2)) {
        *out = u8::from_str_radix(std::str::from_utf8(pair).map_err(|_| INVALID)?, 16)
            .map_err(|_| INVALID)?;
    }
    Ok(output)
}

fn metadata(source: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    source
        .take(MAX_METADATA + 1)
        .read_to_end(&mut data)
        .map_err(|_| INVALID)?;
    if data.len() as u64 > MAX_METADATA {
        return Err(INVALID);
    }
    Ok(data)
}

impl Release {
    fn verify(bytes: &[u8]) -> Result<Self> {
        Self::signed(bytes, &hex::<32>(KEY.trim().as_bytes())?)
    }

    fn signed(bytes: &[u8], key: &[u8]) -> Result<Self> {
        let (json, sig) = std::str::from_utf8(bytes)
            .map_err(|_| INVALID)?
            .strip_suffix('\n')
            .and_then(|v| v.split_once('\n'))
            .ok_or(INVALID)?;
        UnparsedPublicKey::new(&ED25519, key)
            .verify(json.as_bytes(), &hex::<64>(sig.as_bytes())?)
            .map_err(|_| INVALID)?;
        let data: Self = serde_json::from_str(json).map_err(|_| INVALID)?;
        if data.format != "acrux-alpha-v1"
            || data.asset != ASSET
            || data.run == 0
            || !(1..=MAX_BYTES).contains(&data.size)
        {
            return Err(INVALID);
        }
        hex::<20>(data.commit.as_bytes())?;
        hex::<32>(data.sha256.as_bytes())?;
        hex::<32>(data.executable.as_bytes())?;
        Ok(data)
    }

    fn read(path: &Path) -> Result<Self> {
        Self::verify(&metadata(File::open(path).map_err(|_| STORAGE)?)?)
    }

    fn directory(&self, root: &Path) -> PathBuf {
        root.join(format!("{}-{}", self.run, self.commit))
    }

    fn url(&self) -> String {
        let tag = if cfg!(target_os = "windows") {
            "alpha".to_owned()
        } else {
            format!("alpha-{}", self.commit)
        };
        format!("{RELEASES}/download/{tag}/{ASSET}")
    }

    fn executable(&self, dir: &Path) -> Result<PathBuf> {
        let exe = dir.join(EXECUTABLE);
        let info = exe.symlink_metadata().map_err(|_| DAMAGED)?;
        if !info.is_file() || !(1..=MAX_BYTES).contains(&info.len()) {
            return Err(DAMAGED);
        }
        let mut hash = Sha256::new();
        std::io::copy(
            &mut File::open(&exe).map_err(|_| DAMAGED)?.take(MAX_BYTES + 1),
            &mut hash,
        )
        .map_err(|_| DAMAGED)?;
        if format!("{:x}", hash.finalize()) != self.executable {
            return Err(DAMAGED);
        }
        #[cfg(target_os = "macos")]
        if !Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "--deep"])
            .arg(dir.join("Acrux.app"))
            .status()
            .is_ok_and(|s| s.success())
        {
            return Err(DAMAGED);
        }
        Ok(exe)
    }

    fn download(
        &self,
        mut source: impl Read,
        mut dest: impl Write,
        mut report: impl FnMut(u64) -> Result<()>,
    ) -> Result<()> {
        let mut hash = Sha256::new();
        let mut written = 0;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let n = source.read(&mut buffer).map_err(|_| OFFLINE)?;
            if n == 0 {
                break;
            }
            written += n as u64;
            if written > self.size {
                return Err(DAMAGED);
            }
            hash.update(&buffer[..n]);
            dest.write_all(&buffer[..n]).map_err(|_| STORAGE)?;
            report(written * 100 / self.size)?;
        }
        if written != self.size || format!("{:x}", hash.finalize()) != self.sha256 {
            return Err(DAMAGED);
        }
        Ok(())
    }
}

// Verify the installed copy on every launch, even when offline. The original
// shortcut and package-managed files remain usable if the cache disappears.
pub(crate) fn forward() -> bool {
    let Some(local) = Installed::current() else {
        return false;
    };
    if local.managed() {
        // The parent takes this lock before spawning the new process.
        if let Ok(gate) = File::open(local.directory().join("handoff")) {
            let start = Instant::now();
            while gate.try_lock().is_err() && start.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
    let Ok(release) = Release::read(&local.root.join("current.update")) else {
        return false;
    };
    if !local.newer(&release) {
        return false;
    }
    let Ok(exe) = release.executable(&release.directory(&local.root)) else {
        return false;
    };
    if std::env::current_exe().and_then(fs::canonicalize).ok() == exe.canonicalize().ok() {
        return false;
    }
    Command::new(exe)
        .arg(crate::background::Command::current().switch())
        .spawn()
        .is_ok()
}

fn unpack(dir: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    fs::rename(dir.join("download"), dir.join(EXECUTABLE)).map_err(|_| STORAGE)?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let output = File::create_new(dir.join(EXECUTABLE)).map_err(|_| STORAGE)?;
        if !Command::new("/usr/bin/tar")
            .args(["-xOzf"])
            .arg(dir.join("download"))
            .arg("Acrux/acrux")
            .env_remove("TAR_OPTIONS")
            .env("PATH", "/usr/bin:/bin")
            .stdout(output)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Err(DAMAGED);
        }
        fs::set_permissions(dir.join(EXECUTABLE), fs::Permissions::from_mode(0o700))
            .map_err(|_| STORAGE)?;
    }
    #[cfg(target_os = "macos")]
    if !Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(dir.join("download"))
        .arg(dir)
        .status()
        .is_ok_and(|s| s.success())
    {
        return Err(DAMAGED);
    }
    #[cfg(unix)]
    fs::remove_file(dir.join("download")).map_err(|_| STORAGE)?;
    Ok(())
}

// Commit the receipt only from the newly opened app. A failed launch must
// never make the previous entry point repeatedly launch a broken build.
fn activate(local: &Installed) -> Result<bool> {
    if !local.managed() {
        return Ok(false);
    }
    let dir = local.directory();
    let gate = dir.join("handoff");
    if !gate.exists() {
        return Ok(false);
    }
    let bytes = metadata(File::open(dir.join("release.update")).map_err(|_| STORAGE)?)?;
    let release = Release::verify(&bytes)?;
    if release.run != local.run || release.commit != local.commit {
        return Err(INVALID);
    }
    release.executable(&dir)?;
    let current = local.root.join("current.update");
    let previous = Release::read(&current).ok();
    if previous.as_ref().is_some_and(|r| r.run > local.run) {
        return Err(INVALID);
    }
    let mut next = tempfile::NamedTempFile::new_in(&local.root).map_err(|_| STORAGE)?;
    next.write_all(&bytes)
        .and_then(|_| next.as_file().sync_all())
        .map_err(|_| STORAGE)?;
    next.persist(current).map_err(|_| STORAGE)?;
    let _ = fs::remove_file(gate);
    if let Some(last) = previous {
        // Keep the last working build too. Only retire signed, known directories.
        for entry in fs::read_dir(&local.root).into_iter().flatten().flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let path = entry.path();
            if let Ok(old) = Release::read(&path.join("release.update")) {
                if old.run < last.run && old.directory(&local.root) == path {
                    let _ = fs::remove_dir_all(path);
                }
            }
        }
    }
    Ok(true)
}

// An interruption after the atomic rename can leave a complete new build
// without a current receipt. Only retry the exact signed release, and only
// once if a previous child was started but never reached setup.
fn retry_handoff(dest: &Path, update: &Release, signed: &[u8]) -> Result<File> {
    let manifest = dest.join("release.update");
    if !dest.symlink_metadata().is_ok_and(|m| m.is_dir())
        || !manifest.symlink_metadata().is_ok_and(|m| m.is_file())
        || metadata(File::open(manifest).map_err(|_| INTERRUPTED)?)? != signed
    {
        return Err(INTERRUPTED);
    }
    update.executable(dest).map_err(|_| INTERRUPTED)?;
    advance("opening", update.run, 100)?;
    let gate = dest.join("handoff");
    if gate
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == 0)
    {
        let file = File::open(&gate).map_err(|_| INTERRUPTED)?;
        file.try_lock().map_err(|_| INTERRUPTED)?;
        File::create_new(dest.join("retry")).map_err(|_| INTERRUPTED)?;
        Ok(file)
    } else {
        new_handoff(dest)
    }
}

fn new_handoff(dest: &Path) -> Result<File> {
    let file = File::create_new(dest.join("handoff")).map_err(|_| STORAGE)?;
    file.try_lock().map_err(|_| STORAGE)?;
    Ok(file)
}

fn manifest(client: &Client) -> Result<Vec<u8>> {
    let response = client
        .get(format!("{RELEASES}/download/alpha/{ASSET}.update"))
        .header("Cache-Control", "no-cache")
        .timeout(Duration::from_secs(5))
        .send()
        .map_err(|_| OFFLINE)?;
    if !response.status().is_success() {
        return Err(OFFLINE);
    }
    metadata(response)
}

fn check(app: &AppHandle, local: &Installed) -> Result<bool> {
    if activate(local)? {
        crate::runtime().push_log(format!("Alpha #{} 업데이트 완료", local.run));
        return Ok(false);
    }
    let client = super::release_client().map_err(|_| OFFLINE)?;
    let bytes = match manifest(&client) {
        Err(OFFLINE) => {
            thread::sleep(Duration::from_millis(400));
            advance("checking", 0, 0)?;
            manifest(&client)?
        }
        result => result?,
    };
    let update = Release::verify(&bytes)?;
    if !local.newer(&update) {
        return Ok(false);
    }
    let dest = update.directory(&local.root);
    if let Ok(last) = Release::read(&local.root.join("current.update")) {
        if last.run > update.run {
            return Err(INVALID);
        }
    }
    let gate = if dest.exists() {
        advance("verifying", update.run, 100)?;
        retry_handoff(&dest, &update, &bytes)?
    } else {
        stage_update(&client, local, &update, &bytes, &dest)?
    };
    let mut next = Command::new(dest.join(EXECUTABLE));
    if crate::background::resident() {
        next.arg(crate::background::Command::Background.switch());
    }
    next.spawn().map_err(|_| "새 버전을 실행하지 못했습니다.")?;
    let _ = HANDOFF.set(gate);
    app.exit(0);
    Ok(true)
}

fn stage_update(
    client: &Client,
    local: &Installed,
    update: &Release,
    bytes: &[u8],
    dest: &Path,
) -> Result<File> {
    advance("downloading", update.run, 0)?;
    fs::create_dir_all(&local.root).map_err(|_| STORAGE)?;
    let stage = tempfile::tempdir_in(&local.root).map_err(|_| STORAGE)?;
    let dir = stage.path();
    let source = client
        .get(update.url())
        .header("Cache-Control", "no-cache")
        .timeout(Duration::from_secs(120))
        .send()
        .map_err(|_| OFFLINE)?;
    if !source.status().is_success() {
        return Err(OFFLINE);
    }
    if source
        .content_length()
        .is_some_and(|len| len != update.size)
    {
        return Err(DAMAGED);
    }
    let mut file = File::create_new(dir.join("download")).map_err(|_| STORAGE)?;
    update.download(source, &mut file, |n| advance("downloading", update.run, n))?;
    file.sync_all().map_err(|_| STORAGE)?;
    drop(file);
    advance("verifying", update.run, 100)?;
    unpack(dir)?;
    update.executable(dir)?;
    fs::write(dir.join("release.update"), bytes).map_err(|_| STORAGE)?;
    // Only the startup worker can reach this point. After Skip, no later
    // download result may trigger a restart while the macro is running.
    advance("opening", update.run, 100)?;
    fs::rename(dir, dest).map_err(|_| STORAGE)?;
    new_handoff(dest)
}

fn resume(app: &AppHandle, issue: Option<&'static str>) {
    {
        let mut state = progress();
        if matches!(state.phase, "ready" | "starting")
            || (issue == Some(SKIP) && state.phase == "opening")
        {
            return;
        }
        state.phase = "starting";
    }
    crate::biome::watch_desktop();
    if let Err(error) = crate::desktop::start() {
        crate::runtime().push_log(format!("게임 연결을 시작하지 못했습니다. {error}"));
    }
    crate::desktop_ui::watch_disconnect();
    crate::discord::start();
    super::watch(app.clone(), issue);
    progress().phase = "ready";
}

pub(crate) fn start(app: AppHandle) {
    let Some(local) = Installed::current() else {
        resume(&app, elevated().then_some(ELEVATED));
        return;
    };
    let handle = app.clone();
    if thread::Builder::new()
        .name("acrux-startup-update".into())
        .spawn(move || {
            let issue = match check(&handle, &local) {
                Ok(true) => return,
                Err(error) if error != SKIP => {
                    crate::runtime().push_log(format!("현재 버전으로 시작합니다. {error}"));
                    Some(error)
                }
                _ => None,
            };
            resume(&handle, issue);
        })
        .is_err()
    {
        resume(&app, Some("업데이트 확인을 시작하지 못했습니다."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::{json, Value};
    use std::fmt::Write as _;

    const OLD: &str = "0123456789abcdef0123456789abcdef01234567";
    const NEW: &str = "fedcba9876543210fedcba9876543210fedcba98";
    const PAYLOAD: &[u8] = b"test payload";

    fn fields() -> Value {
        let digest = format!("{:x}", Sha256::digest(PAYLOAD));
        json!({"format":"acrux-alpha-v1","asset":ASSET,"run":104,"commit":NEW,
               "size":PAYLOAD.len(),"sha256":digest,"executable":digest})
    }

    fn sign(value: Value) -> (Vec<u8>, Vec<u8>) {
        let rng = ring::rand::SystemRandom::new();
        let key =
            Ed25519KeyPair::from_pkcs8(Ed25519KeyPair::generate_pkcs8(&rng).unwrap().as_ref())
                .unwrap();
        let mut data = value.to_string();
        let sig = key.sign(data.as_bytes());
        data.push('\n');
        for byte in sig.as_ref() {
            write!(data, "{byte:02x}").unwrap();
        }
        data.push('\n');
        (data.into_bytes(), key.public_key().as_ref().to_owned())
    }

    fn release() -> Release {
        let (bytes, key) = sign(fields());
        Release::signed(&bytes, &key).unwrap()
    }

    #[test]
    fn signature_binds_the_platform_and_metadata() {
        let (mut bytes, key) = sign(fields());
        assert!(Release::signed(&bytes, &key).is_ok());
        assert!(Release::verify(&bytes).is_err()); // A different signing key cannot authorize updates.
        let at = bytes.windows(3).position(|s| s == b"104").unwrap();
        bytes[at + 2] = b'9';
        assert!(Release::signed(&bytes, &key).is_err());
        assert!(Release::signed(b"unsigned", &key).is_err());
        assert!(metadata(&vec![b'a'; MAX_METADATA as usize + 1][..]).is_err());
        for (name, bad) in [
            ("asset", json!("other.zip")),
            ("commit", json!("../escape")),
            ("size", json!(MAX_BYTES + 1)),
            ("format", json!("stable")),
            ("run", json!(0)),
            ("executable", json!("short")),
        ] {
            let mut value = fields();
            value[name] = bad;
            let (bytes, key) = sign(value);
            assert!(Release::signed(&bytes, &key).is_err());
        }
    }

    #[test]
    fn workflow_signatures_are_readable_by_the_app() {
        let js = r#"
          const {generateKeyPairSync} = require('node:crypto');
          const {manifest} = require('../packaging/sign-alpha.cjs');
          const {privateKey, publicKey} = generateKeyPairSync('ed25519');
          const payload = Buffer.from('test payload');
          process.stdout.write(Buffer.from(publicKey.export({format:'jwk'}).x,'base64url'));
          process.stdout.write(manifest(privateKey,104,'a'.repeat(40),process.argv[1],payload,payload));
        "#;
        let command = Command::new("node")
            .args(["-e", js, ASSET])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(
            command.status.success(),
            "{}",
            String::from_utf8_lossy(&command.stderr)
        );
        let (key, bytes) = command.stdout.split_at(32);
        let release = Release::signed(bytes, key).unwrap();
        assert_eq!(release.run, 104);
        release
            .download(PAYLOAD, std::io::sink(), |_| Ok(()))
            .unwrap();
    }

    #[test]
    fn no_downgrade_reinstall_or_external_url() {
        let current = Installed {
            run: 103,
            commit: OLD,
            root: "app".into(),
        };
        let mut next = release();
        assert!(current.newer(&next));
        assert!(next
            .url()
            .starts_with(&format!("{RELEASES}/download/alpha")));
        assert!(next.url().ends_with(ASSET));
        next.run = 103;
        assert!(!current.newer(&next));
        next.run = 101;
        assert!(!current.newer(&next));
        next.run = 105;
        next.commit = OLD.into();
        assert!(!current.newer(&next));
    }

    #[test]
    fn corrupt_short_oversize_and_skipped_downloads_do_not_install() {
        let update = release();
        let mut data = vec![];
        update
            .download(PAYLOAD, &mut data, |n| {
                assert_eq!(n, 100);
                Ok(())
            })
            .unwrap();
        assert_eq!(data, PAYLOAD);
        for input in [b"test payloae".as_slice(), b"test", b"test payload plus"] {
            assert!(update.download(input, std::io::sink(), |_| Ok(())).is_err());
        }
        assert_eq!(
            update.download(PAYLOAD, std::io::sink(), |_| Err(SKIP)),
            Err(SKIP)
        );
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn interrupted_handoff_rechecks_both_files_and_allows_only_one_retry() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (signed, key) = sign(fields());
        let update = Release::signed(&signed, &key).unwrap();
        let exe = dir.join(EXECUTABLE);
        let manifest = dir.join("release.update");
        fs::write(&exe, PAYLOAD).unwrap();
        fs::write(&manifest, b"wrong release").unwrap();
        assert_eq!(
            retry_handoff(dir, &update, &signed).unwrap_err(),
            INTERRUPTED
        );
        fs::write(&manifest, &signed).unwrap();
        fs::write(&exe, b"changed").unwrap();
        assert_eq!(
            retry_handoff(dir, &update, &signed).unwrap_err(),
            INTERRUPTED
        );
        assert!(!dir.join("handoff").exists());
        fs::write(&exe, PAYLOAD).unwrap();
        let first = retry_handoff(dir, &update, &signed).unwrap();
        assert!(dir.join("handoff").exists());
        assert!(retry_handoff(dir, &update, &signed).is_err());
        assert!(!dir.join("retry").exists());
        drop(first);
        drop(retry_handoff(dir, &update, &signed).unwrap());
        assert_eq!(
            retry_handoff(dir, &update, &signed).unwrap_err(),
            INTERRUPTED
        );
        assert!(!enabled(Some(INTERRUPTED)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn interrupted_handoff_does_not_follow_a_redirected_release_directory() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (signed, key) = sign(fields());
        let update = Release::signed(&signed, &key).unwrap();
        fs::write(dir.join(EXECUTABLE), PAYLOAD).unwrap();
        fs::write(dir.join("release.update"), &signed).unwrap();
        let link = dir.join("link");
        std::os::unix::fs::symlink(dir, &link).unwrap();
        assert_eq!(
            retry_handoff(&link, &update, &signed).unwrap_err(),
            INTERRUPTED
        );
        assert!(!dir.join("handoff").exists());
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn only_the_verified_executable_is_reused_offline() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        #[cfg(target_os = "linux")]
        {
            fs::create_dir(dir.join("Acrux")).unwrap();
            fs::write(dir.join("Acrux/acrux"), PAYLOAD).unwrap();
            assert!(Command::new("/usr/bin/tar")
                .args(["-czf", "download", "Acrux"])
                .current_dir(dir)
                .status()
                .unwrap()
                .success());
        }
        #[cfg(target_os = "windows")]
        fs::write(dir.join("download"), PAYLOAD).unwrap();
        unpack(dir).unwrap();
        let update = release();
        let exe = update.executable(dir).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), PAYLOAD);
        fs::write(&exe, b"changed").unwrap();
        assert!(update.executable(dir).is_err());
    }
}
