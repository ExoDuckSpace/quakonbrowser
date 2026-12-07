//! Finding, downloading and installing a newer Quakon release.
//!
//! The release list comes from the public GitHub API. Nothing here touches
//! `Shared`: the network calls are plain functions so they can run on a
//! background thread and be tested without a browser.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The repository releases are published to.
pub const REPO: &str = "ExoDuckSpace/quakonbrowser";

/// The releases API endpoint for [`REPO`].
fn api_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases")
}

/// Sent as `User-Agent`; the GitHub API rejects requests without one.
const USER_AGENT: &str = concat!("Quakon/", env!("CARGO_PKG_VERSION"));

/// How long a check result is reused before the settings page asks again.
const CHECK_TTL_SECS: u64 = 600;

/// Refuse to write anything larger than this, whatever the API claims.
const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

/// The running version, from `Cargo.toml`.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

// ---------------------------------------------------------------------------
// The API's shape
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Release {
    #[serde(default)]
    pub tag_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Asset {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub browser_download_url: String,
    /// `sha256:<hex>`, when GitHub reports one.
    #[serde(default)]
    pub digest: Option<String>,
}

impl Release {
    /// The version without its leading `v`, for display.
    pub fn version(&self) -> &str {
        self.tag_name.trim_start_matches(['v', 'V'])
    }

    /// The name to show: the release title if it has one.
    pub fn title(&self) -> &str {
        if self.name.trim().is_empty() {
            &self.tag_name
        } else {
            &self.name
        }
    }
}

impl Asset {
    /// Is this a bare executable Quakon can install over itself?
    pub fn is_executable(&self) -> bool {
        let lower = self.name.to_ascii_lowercase();
        !(lower.ends_with(".zip")
            || lower.ends_with(".tar.gz")
            || lower.ends_with(".tgz")
            || lower.ends_with(".tar")
            || lower.ends_with(".dmg")
            || lower.ends_with(".deb")
            || lower.ends_with(".rpm"))
    }

    /// Short label for the package kind.
    pub fn kind(&self) -> &'static str {
        if self.is_executable() {
            "executable"
        } else {
            "archive"
        }
    }
}

// ---------------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------------

/// Parse `v1.2.3`, `1.2`, `0.9.1-beta` and friends into numbers.
///
/// Anything unparsable yields `None`, which callers treat as "not newer".
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;

    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// Is `candidate` a later version than `current`?
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(new), Some(old)) => new > old,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Talking to GitHub
// ---------------------------------------------------------------------------

fn agent() -> ureq::Agent {
    // ureq's default provider is Rustls, which is compiled out here in favour
    // of the platform's own TLS stack; the setting is never inferred.
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .user_agent(USER_AGENT)
        .tls_config(tls)
        .build();
    config.into()
}

/// Turn a transport failure into something a person can act on.
fn describe(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(403) | ureq::Error::StatusCode(429) => {
            "GitHub is rate-limiting update checks. Try again later.".to_string()
        }
        ureq::Error::StatusCode(code) => format!("GitHub answered with HTTP {code}."),
        ureq::Error::Timeout(_) => "The connection to GitHub timed out.".to_string(),
        other => format!("Could not reach GitHub: {other}"),
    }
}

/// Fetch the release list and pick the newest published one.
///
/// Pre-releases are included: Quakon's own releases are flagged as
/// pre-releases, and `/releases/latest` would hide them.
pub fn fetch_latest() -> Result<Release, String> {
    let mut response = agent()
        .get(&api_url())
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(describe)?;

    let text = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Could not read GitHub's answer: {e}"))?;

    let releases: Vec<Release> = serde_json::from_str(&text)
        .map_err(|e| format!("GitHub sent something unexpected: {e}"))?;

    newest(&releases).ok_or_else(|| "This repository has no published releases yet.".to_string())
}

/// The first non-draft release. The API lists newest first.
pub fn newest(releases: &[Release]) -> Option<Release> {
    releases
        .iter()
        .find(|release| !release.draft && !release.tag_name.trim().is_empty())
        .cloned()
}

/// The asset name that fits the machine we are running on.
pub fn platform_asset_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "quakon-Windows.exe"
    }
    #[cfg(target_os = "macos")]
    {
        "quakon-macOS"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "quakon-Linux"
    }
}

/// Which asset a radio group should preselect: the platform's own package if
/// the release ships one, otherwise the first asset.
pub fn default_asset(release: &Release) -> Option<&Asset> {
    let wanted = platform_asset_name();
    release
        .assets
        .iter()
        .find(|asset| asset.name.eq_ignore_ascii_case(wanted))
        .or_else(|| release.assets.first())
}

/// The release asset named `name`, if it has a download URL.
pub fn asset_named<'a>(release: &'a Release, name: &str) -> Option<&'a Asset> {
    release
        .assets
        .iter()
        .find(|asset| asset.name == name && !asset.browser_download_url.is_empty())
}

// ---------------------------------------------------------------------------
// Downloading
// ---------------------------------------------------------------------------

/// Strip anything that could climb out of the target directory.
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').to_string();
    if cleaned.is_empty() {
        "quakon-update".to_string()
    } else {
        cleaned
    }
}

/// The running executable, with symlinks resolved.
pub fn exe_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .map(|path| path.canonicalize().unwrap_or(path))
}

/// Can we create files in `dir`? Probed rather than inferred from permissions,
/// which lie on some systems.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(".quakon-write-test");
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("quakon")
        .join("updates")
}

/// Where a download should be written.
///
/// Next to the executable when that directory is writable, so installing is a
/// rename; otherwise in the data directory, where it can only be downloaded.
pub fn staging_path(asset: &Asset) -> PathBuf {
    let name = format!("{}.new", safe_file_name(&asset.name));
    if let Some(dir) = exe_path().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        if writable(&dir) {
            return dir.join(name);
        }
    }
    data_dir().join(name)
}

/// Is `staged` in the executable's own directory, and so replaceable in place?
pub fn is_installable(staged: &Path) -> bool {
    match (exe_path(), staged.parent()) {
        (Some(exe), Some(dir)) => exe.parent() == Some(dir),
        _ => false,
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Download `asset` to `target`, calling `progress` with the running byte count.
///
/// The bytes are written to a `.part` file first and only renamed into place
/// once complete and, when GitHub published a digest, verified.
pub fn download(
    asset: &Asset,
    target: &Path,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    if asset.browser_download_url.is_empty() {
        return Err("That package has no download link.".to_string());
    }
    if asset.size > MAX_DOWNLOAD_BYTES {
        return Err(format!(
            "That package is {} — too large to download.",
            crate::storage::format_bytes(asset.size)
        ));
    }

    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    }

    let mut response = agent()
        .get(&asset.browser_download_url)
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(describe)?;

    let partial = target.with_extension("part");
    let mut file = std::fs::File::create(&partial)
        .map_err(|e| format!("Could not write {}: {e}", partial.display()))?;

    let mut reader = response.body_mut().as_reader();
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;

    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|e| format!("The download broke off: {e}"))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > MAX_DOWNLOAD_BYTES {
            drop(file);
            let _ = std::fs::remove_file(&partial);
            return Err("The download was larger than expected; stopped.".to_string());
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|e| format!("Could not write the download: {e}"))?;
        progress(total);
    }

    file.sync_all()
        .map_err(|e| format!("Could not finish writing the download: {e}"))?;
    drop(file);

    if let Some(digest) = asset.digest.as_deref() {
        if let Some(expected) = digest.strip_prefix("sha256:") {
            let actual = hex(&hasher.finalize());
            if !actual.eq_ignore_ascii_case(expected.trim()) {
                let _ = std::fs::remove_file(&partial);
                return Err("The download did not match its checksum; discarded.".to_string());
            }
        }
    }

    std::fs::rename(&partial, target)
        .map_err(|e| format!("Could not finish the download: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Installing
// ---------------------------------------------------------------------------

/// Replace the running executable with `staged`.
///
/// The old binary is moved to `<name>.old` first. That rename is legal even
/// while the program runs on every platform Quakon supports; the leftover is
/// removed by [`cleanup_old_binary`] on the next start.
pub fn install(staged: &Path) -> Result<PathBuf, String> {
    let exe = exe_path().ok_or_else(|| "Could not locate the running executable.".to_string())?;

    if !is_installable(staged) {
        return Err(format!(
            "The download sits in {}; move it over {} yourself to finish.",
            staged.display(),
            exe.display()
        ));
    }
    if !staged.is_file() {
        return Err("The downloaded file is gone; download it again.".to_string());
    }

    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "quakon".to_string());
    let backup = exe.with_file_name(format!("{name}.old"));
    let _ = std::fs::remove_file(&backup);

    std::fs::rename(&exe, &backup)
        .map_err(|e| format!("Could not move the current Quakon aside: {e}"))?;

    if let Err(error) = std::fs::rename(staged, &exe) {
        // Put the old binary back so the next start still works.
        let _ = std::fs::rename(&backup, &exe);
        return Err(format!("Could not put the new Quakon in place: {error}"));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755));
    }

    Ok(exe)
}

/// Remove the `.old` binary a previous update left behind.
///
/// Best effort: on Windows the file is still locked by the running process the
/// first time round, and the next start removes it.
pub fn cleanup_old_binary() {
    let Some(exe) = exe_path() else { return };
    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "quakon".to_string());
    let backup = exe.with_file_name(format!("{name}.old"));
    // A previous update leaves the replaced binary behind on Windows, where a
    // running executable cannot be deleted, only renamed. Clear it once we are
    // running again.
    if backup.is_file() && std::fs::remove_file(&backup).is_ok() {
        log::info!("Removed {}", backup.display());
    }
}

// ---------------------------------------------------------------------------
// Session state
// ---------------------------------------------------------------------------

/// Where an update check stands, as the settings page renders it.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Nothing has been checked this session.
    Idle,
    Checking,
    /// `release` is present when the failure happened with a release already
    /// known, so the page can offer the packages again instead of starting over.
    Failed {
        error: String,
        release: Option<Release>,
    },
    UpToDate(Release),
    Available(Release),
    Downloading {
        release: Release,
        asset: Asset,
        received: u64,
    },
    Downloaded {
        release: Release,
        asset: Asset,
        path: PathBuf,
    },
    InstallFailed {
        release: Release,
        asset: Asset,
        path: PathBuf,
        error: String,
    },
    Installed {
        release: Release,
    },
}

impl Status {
    /// Is a background task running that the page should wait for?
    pub fn is_busy(&self) -> bool {
        matches!(self, Status::Checking | Status::Downloading { .. })
    }

    /// The release the page should offer packages for, if it knows one.
    pub fn release(&self) -> Option<&Release> {
        match self {
            Status::Available(release)
            | Status::UpToDate(release)
            | Status::Downloaded { release, .. }
            | Status::InstallFailed { release, .. }
            | Status::Installed { release } => Some(release),
            Status::Failed {
                release: Some(release),
                ..
            } => Some(release),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub status: Status,
    /// Unix time of the last finished check.
    pub checked_at: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            status: Status::Idle,
            checked_at: 0,
        }
    }
}

impl State {
    /// Should a check run now?
    ///
    /// The settings page reloads itself while a check or download is in
    /// flight, and each reload lands here, so an in-flight task must not be
    /// restarted — it would never get to finish. "Check again" (`force`)
    /// deliberately starts over.
    pub fn needs_check(&self, force: bool) -> bool {
        if force {
            return true;
        }
        if self.status.is_busy() {
            return false;
        }
        match self.status {
            Status::Idle => true,
            Status::Installed { .. }
            | Status::Downloaded { .. }
            | Status::InstallFailed { .. } => false,
            _ => now().saturating_sub(self.checked_at) > CHECK_TTL_SECS,
        }
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, assets: &[(&str, u64)]) -> Release {
        Release {
            tag_name: tag.to_string(),
            name: format!("Quackon {tag} Beta"),
            html_url: "https://example.test/release".to_string(),
            prerelease: true,
            draft: false,
            published_at: Some("2026-12-05T19:28:16Z".to_string()),
            assets: assets
                .iter()
                .map(|(name, size)| Asset {
                    name: name.to_string(),
                    size: *size,
                    browser_download_url: format!("https://example.test/{name}"),
                    digest: Some("sha256:00".to_string()),
                })
                .collect(),
        }
    }

    #[test]
    fn versions_parse_with_and_without_prefixes() {
        assert_eq!(parse_version("v0.9.1"), Some((0, 9, 1)));
        assert_eq!(parse_version("1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("nonsense"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn newer_versions_are_detected() {
        assert!(is_newer("v0.9.2", "0.9.1"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("v0.9.1", "0.9.1"));
        assert!(!is_newer("v0.9.0", "0.9.1"));
        assert!(!is_newer("garbage", "0.9.1"));
    }

    #[test]
    fn the_newest_published_release_wins() {
        let mut draft = release("v9.9.9", &[]);
        draft.draft = true;
        let list = vec![draft, release("v0.9.2", &[]), release("v0.9.1", &[])];
        assert_eq!(newest(&list).unwrap().tag_name, "v0.9.2");
        assert!(newest(&[]).is_none());
    }

    #[test]
    fn github_json_is_read() {
        let json = r#"[
          {
            "tag_name": "v0.9.0",
            "name": "Quackon v0.9.0 Beta",
            "html_url": "https://github.com/ExoDuckSpace/quakonbrowser/releases/tag/v0.9.0",
            "prerelease": true,
            "draft": false,
            "published_at": "2026-12-05T19:28:16Z",
            "assets": [
              {"name": "quakon-Linux", "size": 1486352,
               "browser_download_url": "https://example.test/quakon-Linux",
               "digest": "sha256:abc"},
              {"name": "quakon-Windows.zip", "size": 737958,
               "browser_download_url": "https://example.test/quakon-Windows.zip"}
            ]
          }
        ]"#;
        let releases: Vec<Release> = serde_json::from_str(json).unwrap();
        let latest = newest(&releases).unwrap();
        assert_eq!(latest.version(), "0.9.0");
        assert_eq!(latest.assets.len(), 2);
        assert!(latest.assets[0].is_executable());
        assert!(!latest.assets[1].is_executable());
        assert_eq!(latest.assets[1].kind(), "archive");
        assert!(latest.assets[1].digest.is_none());
    }

    #[test]
    fn missing_optional_fields_do_not_fail() {
        let json = r#"[{"tag_name":"v1.0.0"}]"#;
        let releases: Vec<Release> = serde_json::from_str(json).unwrap();
        assert_eq!(releases[0].title(), "v1.0.0");
        assert!(releases[0].assets.is_empty());
        assert!(releases[0].published_at.is_none());
    }

    #[test]
    fn the_platform_package_is_preselected() {
        let rel = release(
            "v0.9.2",
            &[("quakon-Windows.zip", 1), (platform_asset_name(), 2)],
        );
        let picked = default_asset(&rel).unwrap();
        assert_eq!(picked.name, platform_asset_name());

        // Without a matching package, the first one is offered.
        let other = release("v0.9.2", &[("quakon-FreeBSD", 3)]);
        assert_eq!(default_asset(&other).unwrap().name, "quakon-FreeBSD");
    }

    #[test]
    fn assets_are_looked_up_by_name() {
        let rel = release("v0.9.2", &[("quakon-Linux", 10), ("quakon-Linux.tar.gz", 20)]);
        assert_eq!(asset_named(&rel, "quakon-Linux").unwrap().size, 10);
        assert!(asset_named(&rel, "quakon-Nope").is_none());
    }

    #[test]
    fn asset_names_cannot_escape_the_directory() {
        assert_eq!(safe_file_name("quakon-Linux"), "quakon-Linux");
        assert_eq!(safe_file_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_file_name("a b/c"), "a_b_c");
        assert_eq!(safe_file_name("..."), "quakon-update");
    }

    #[test]
    fn a_fresh_state_wants_a_check() {
        let mut state = State::default();
        assert!(state.needs_check(false));

        // An in-flight check belongs to a page that is already polling it, so
        // an unforced visit leaves it alone.
        state.status = Status::Checking;
        assert!(!state.needs_check(false));
        assert!(state.needs_check(true), "'Check again' starts over");

        state.status = Status::Failed {
            error: "nope".into(),
            release: None,
        };
        state.checked_at = now();
        assert!(!state.needs_check(false), "the result is reused briefly");
        assert!(state.needs_check(true), "the user may retry");
    }

    #[test]
    fn a_staged_download_is_not_checked_away() {
        let rel = release("v0.9.2", &[("quakon-Linux", 1)]);
        let mut state = State {
            status: Status::Downloaded {
                asset: rel.assets[0].clone(),
                release: rel,
                path: PathBuf::from("/tmp/quakon-Linux.new"),
            },
            checked_at: 0,
        };
        assert!(!state.needs_check(false));

        state.status = Status::Downloading {
            release: release("v0.9.2", &[]),
            asset: release("v0.9.2", &[]).assets.first().cloned().unwrap_or(Asset {
                name: "x".into(),
                size: 0,
                browser_download_url: String::new(),
                digest: None,
            }),
            received: 10,
        };
        assert!(state.status.is_busy());
    }
}
