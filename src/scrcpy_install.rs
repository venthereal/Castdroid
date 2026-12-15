//! Per-user installer for the official Linux x86_64 scrcpy release.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use async_channel::Sender;
use flate2::read::GzDecoder;
use reqwest::blocking::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tar::{Archive, EntryType};
use zip::ZipArchive;

use crate::backend::{self, BackendEvent, LogLevel};

const RELEASE_API: &str = "https://api.github.com/repos/Genymobile/scrcpy/releases/latest";
const ADB_URL: &str = "https://dl.google.com/android/repository/platform-tools-latest-linux.zip";
const MAX_DOWNLOAD_SIZE: u64 = 100 * 1024 * 1024;
const MAX_UNPACKED_SIZE: u64 = 200 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 500;

struct ReleaseAsset {
    tag: String,
    name: String,
    url: String,
    sha256: String,
    size: u64,
}

struct StagingDirectory(PathBuf);

impl Drop for StagingDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn supports_install() -> bool {
    cfg!(all(target_os = "linux", target_arch = "x86_64"))
}

pub fn program() -> String {
    if let Ok(path) = std::env::var("CASTDROID_SCRCPY_PATH") {
        if !path.trim().is_empty() && Path::new(&path).is_file() {
            return path;
        }
    }
    installed_program()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| "scrcpy".to_owned())
}

/// Resolve scrcpy with the user override taking precedence over the managed
/// release and finally the executable available through PATH.
pub fn program_for(override_path: &str) -> String {
    let path = override_path.trim();
    if !path.is_empty() && Path::new(path).is_file() {
        return path.to_owned();
    }
    program()
}

pub fn start_install(tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let result = install_latest(&tx).map_err(|error| format!("{error:#}"));
        let _ = tx.send_blocking(BackendEvent::ScrcpyInstallComplete(result));
    });
}

pub fn start_uninstall(tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let result = uninstall_managed().map_err(|error| format!("{error:#}"));
        let _ = tx.send_blocking(BackendEvent::ScrcpyUninstallComplete(result));
    });
}

pub fn start_adb_install(tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let result = install_adb(&tx).map_err(|error| format!("{error:#}"));
        let _ = tx.send_blocking(BackendEvent::AdbInstallComplete(result));
    });
}

pub fn start_adb_uninstall(tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let result = uninstall_adb_managed(&tx).map_err(|error| format!("{error:#}"));
        let _ = tx.send_blocking(BackendEvent::AdbUninstallComplete(result));
    });
}

fn install_adb(tx: &Sender<BackendEvent>) -> Result<String> {
    let root = install_root()?.parent().unwrap().join("adb");
    fs::create_dir_all(&root)?;
    let archive_path = root.join("platform-tools.zip");
    let client = Client::builder()
        .user_agent("Castdroid")
        .timeout(Duration::from_secs(600))
        .build()?;
    let mut response = client.get(ADB_URL).send()?.error_for_status()?;
    let total = response.content_length().unwrap_or(1);
    let mut output = File::create(&archive_path)?;
    let mut downloaded = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = response.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
        downloaded += read as u64;
        let _ = tx.send_blocking(BackendEvent::ToolProgress {
            tool: "adb".to_owned(),
            fraction: (downloaded as f64 / total as f64).min(1.0),
        });
    }
    output.sync_all()?;
    let extracted = root.join("platform-tools");
    if extracted.exists() {
        fs::remove_dir_all(&extracted)?;
    }
    fs::create_dir_all(&extracted)?;
    let file = File::open(&archive_path)?;
    let mut archive = ZipArchive::new(file).context("invalid Android Platform-Tools ZIP")?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let Some(name) = entry.enclosed_name().map(PathBuf::from) else {
            bail!("unsafe ADB archive path");
        };
        let target = extracted.join(name.strip_prefix("platform-tools").unwrap_or(&name));
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = File::create(&target)?;
        std::io::copy(&mut entry, &mut output)?;
    }
    let adb = extracted.join("adb");
    if !adb.is_file() {
        bail!("downloaded Platform-Tools does not contain adb");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&adb, fs::Permissions::from_mode(0o755))?;
    }
    fs::write(root.join("current"), adb.to_string_lossy().as_bytes())?;
    Ok(adb.to_string_lossy().into_owned())
}

fn uninstall_adb_managed(tx: &Sender<BackendEvent>) -> Result<()> {
    let adb = adb_program().unwrap_or_else(|| "adb".to_owned());
    let _ = std::process::Command::new(&adb).arg("kill-server").status();
    let root = install_root()?.parent().unwrap().join("adb");
    if root.exists() {
        fs::remove_dir_all(&root)
            .with_context(|| format!("could not remove {}", root.display()))?;
    }
    backend::send_log(
        tx,
        LogLevel::Success,
        "[adb] managed Platform-Tools uninstalled",
    );
    Ok(())
}

pub fn adb_program() -> Option<String> {
    let root = install_root().ok()?.parent()?.join("adb/current");
    let path = fs::read_to_string(root).ok()?;
    Path::new(path.trim())
        .is_file()
        .then(|| path.trim().to_owned())
}

fn uninstall_managed() -> Result<()> {
    let root = install_root()?;
    if root.exists() {
        fs::remove_dir_all(&root)
            .with_context(|| format!("could not remove {}", root.display()))?;
    }
    Ok(())
}

fn install_latest(tx: &Sender<BackendEvent>) -> Result<String> {
    if !supports_install() {
        bail!("automatic installation is supported on Linux x86_64 only");
    }

    let client = Client::builder()
        .user_agent("Castdroid")
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let target = attempt.url();
            let trusted_host = target.host_str().is_some_and(|host| {
                matches!(
                    host,
                    "github.com"
                        | "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                )
            });
            let stays_https = target.scheme() == "https"
                && attempt
                    .previous()
                    .iter()
                    .all(|previous| previous.scheme() == "https");
            if trusted_host && stays_https {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .context("could not initialize the HTTPS client")?;

    backend::send_log(
        tx,
        LogLevel::Info,
        "[scrcpy] checking the latest official Genymobile release",
    );
    let release: Value = client
        .get(RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .context("could not reach the official GitHub release API")?
        .error_for_status()
        .context("the official GitHub release API returned an error")?
        .json()
        .context("could not read the official GitHub release metadata")?;
    let asset = parse_release_asset(&release)?;

    let root = install_root()?;
    let versions_dir = root.join("versions");
    fs::create_dir_all(&versions_dir)
        .with_context(|| format!("could not create {}", versions_dir.display()))?;
    let nonce = unique_suffix();
    let staging_path = root.join(format!(".staging-{nonce}"));
    fs::create_dir(&staging_path)
        .with_context(|| format!("could not create {}", staging_path.display()))?;
    let staging = StagingDirectory(staging_path);

    let archive_path = staging.0.join("scrcpy.tar.gz");
    backend::send_log(
        tx,
        LogLevel::Info,
        format!(
            "[scrcpy] downloading {} ({:.1} MB)",
            asset.name,
            asset.size as f64 / (1024.0 * 1024.0)
        ),
    );
    download_and_verify(&client, &asset, &archive_path, tx)?;

    let extracted = staging.0.join("package");
    fs::create_dir(&extracted).context("could not create the extraction directory")?;
    backend::send_log(
        tx,
        LogLevel::Info,
        "[scrcpy] SHA-256 verified; safely extracting the release",
    );
    extract_archive(&archive_path, &extracted)?;
    let executable = find_scrcpy_bundle(&extracted)?
        .ok_or_else(|| anyhow!("the verified archive does not contain a scrcpy bundle"))?;
    let executable_relative = executable
        .strip_prefix(&extracted)
        .context("scrcpy executable is outside the extraction directory")?;

    let folder_name = format!("{}-{nonce}", asset.tag);
    let version_dir = versions_dir.join(&folder_name);
    fs::rename(&extracted, &version_dir)
        .with_context(|| format!("could not install release into {}", version_dir.display()))?;

    let manifest_tmp = root.join(format!(".current-{nonce}"));
    let manifest_path = root.join("current");
    let manifest_result = (|| -> Result<()> {
        let mut manifest = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&manifest_tmp)
            .context("could not create the active-version marker")?;
        writeln!(manifest, "{}", asset.tag)?;
        writeln!(manifest, "{folder_name}")?;
        writeln!(manifest, "{}", executable_relative.display())?;
        manifest
            .sync_all()
            .context("could not flush the active-version marker")?;
        fs::rename(&manifest_tmp, &manifest_path)
            .context("could not activate the installed scrcpy release")?;
        Ok(())
    })();
    if let Err(error) = manifest_result {
        let _ = fs::remove_file(&manifest_tmp);
        let _ = fs::remove_dir_all(&version_dir);
        return Err(error);
    }

    backend::send_log(
        tx,
        LogLevel::Success,
        format!("[scrcpy] {} installed under {}", asset.tag, root.display()),
    );
    Ok(asset.tag)
}

fn parse_release_asset(release: &Value) -> Result<ReleaseAsset> {
    if release["draft"].as_bool() != Some(false) || release["prerelease"].as_bool() != Some(false) {
        bail!("GitHub did not return a stable scrcpy release");
    }
    let tag = release["tag_name"]
        .as_str()
        .ok_or_else(|| anyhow!("release metadata has no tag name"))?;
    if !valid_release_tag(tag) {
        bail!("release metadata contains an invalid tag name");
    }
    let name = format!("scrcpy-linux-x86_64-{tag}.tar.gz");
    let assets = release["assets"]
        .as_array()
        .ok_or_else(|| anyhow!("release metadata has no asset list"))?;
    let asset = assets
        .iter()
        .find(|asset| asset["name"].as_str() == Some(&name))
        .ok_or_else(|| anyhow!("the official release has no {name} asset"))?;

    let url = asset["browser_download_url"]
        .as_str()
        .ok_or_else(|| anyhow!("release asset has no download URL"))?;
    validate_download_url(url, tag, &name)?;

    let digest = asset["digest"]
        .as_str()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| anyhow!("release metadata has no valid SHA-256 digest"))?;
    let size = asset["size"]
        .as_u64()
        .filter(|size| *size > 0 && *size <= MAX_DOWNLOAD_SIZE)
        .ok_or_else(|| anyhow!("release asset size is missing or exceeds the 100 MB limit"))?;

    Ok(ReleaseAsset {
        tag: tag.to_owned(),
        name,
        url: url.to_owned(),
        sha256: digest.to_ascii_lowercase(),
        size,
    })
}

fn valid_release_tag(tag: &str) -> bool {
    let Some(version) = tag.strip_prefix('v') else {
        return false;
    };
    !version.is_empty()
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn validate_download_url(url: &str, tag: &str, asset_name: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(url).context("release asset URL is invalid")?;
    let expected_path = format!("/Genymobile/scrcpy/releases/download/{tag}/{asset_name}");
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("github.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.path() != expected_path
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        bail!("release asset URL is not the expected official GitHub URL");
    }
    Ok(())
}

fn download_and_verify(
    client: &Client,
    asset: &ReleaseAsset,
    destination: &Path,
    tx: &Sender<BackendEvent>,
) -> Result<()> {
    let mut response = client
        .get(&asset.url)
        .send()
        .context("could not download the scrcpy release asset")?
        .error_for_status()
        .context("the scrcpy release download returned an error")?;
    if response
        .content_length()
        .is_some_and(|length| length != asset.size)
    {
        bail!("download size does not match the official release metadata");
    }

    let mut output = File::create(destination).context("could not create the download file")?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = response
            .read(&mut buffer)
            .context("the scrcpy release download was interrupted")?;
        if read == 0 {
            break;
        }
        downloaded = downloaded
            .checked_add(read as u64)
            .ok_or_else(|| anyhow!("download size overflow"))?;
        if downloaded > asset.size || downloaded > MAX_DOWNLOAD_SIZE {
            bail!("download exceeded the official release size");
        }
        let _ = tx.send_blocking(BackendEvent::ToolProgress {
            tool: "scrcpy".to_owned(),
            fraction: downloaded as f64 / asset.size as f64,
        });
        hasher.update(&buffer[..read]);
        output
            .write_all(&buffer[..read])
            .context("could not write the downloaded release")?;
    }
    output
        .sync_all()
        .context("could not flush the release download")?;
    if downloaded != asset.size {
        bail!("download size does not match the official release metadata");
    }

    let actual_digest = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if actual_digest != asset.sha256 {
        bail!("SHA-256 verification failed; the release was not installed");
    }
    Ok(())
}

fn extract_archive(archive_path: &Path, destination: &Path) -> Result<()> {
    let input = File::open(archive_path).context("could not open the verified archive")?;
    let mut archive = Archive::new(GzDecoder::new(input));
    let entries = archive
        .entries()
        .context("the verified archive is not a valid tarball")?;
    let mut entry_count = 0;
    let mut unpacked_size = 0_u64;

    for entry in entries {
        entry_count += 1;
        if entry_count > MAX_ARCHIVE_ENTRIES {
            bail!("release archive contains too many entries");
        }
        let mut entry = entry.context("could not read a release archive entry")?;
        let path = entry
            .path()
            .context("release archive contains an invalid path")?
            .into_owned();
        validate_archive_path(&path)?;

        let entry_type = entry.header().entry_type();
        if entry_type == EntryType::Directory {
            fs::create_dir_all(destination.join(path))
                .context("could not create a release directory")?;
            continue;
        }
        if !entry_type.is_file() {
            bail!("release archive contains an unsupported link or special file");
        }

        let size = entry
            .header()
            .size()
            .context("release archive entry has an invalid size")?;
        unpacked_size = unpacked_size
            .checked_add(size)
            .ok_or_else(|| anyhow!("release archive size overflow"))?;
        if unpacked_size > MAX_UNPACKED_SIZE {
            bail!("release archive exceeds the 200 MB extraction limit");
        }

        let output_path = destination.join(path);
        let parent = output_path
            .parent()
            .ok_or_else(|| anyhow!("release archive contains an invalid path"))?;
        fs::create_dir_all(parent).context("could not create a release directory")?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output_path)
            .with_context(|| format!("could not create {}", output_path.display()))?;
        let copied = std::io::copy(&mut entry, &mut output)
            .with_context(|| format!("could not extract {}", output_path.display()))?;
        if copied != size {
            bail!("release archive entry size did not match its header");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = entry.header().mode().unwrap_or(0o644) & 0o777;
            output
                .set_permissions(fs::Permissions::from_mode(mode))
                .with_context(|| {
                    format!("could not set permissions on {}", output_path.display())
                })?;
        }
    }
    Ok(())
}

fn validate_archive_path(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || path.components().any(|component| {
            matches!(
                component,
                Component::CurDir
                    | Component::ParentDir
                    | Component::RootDir
                    | Component::Prefix(_)
            )
        })
    {
        bail!("release archive contains an unsafe path");
    }
    Ok(())
}

fn find_scrcpy_bundle(root: &Path) -> Result<Option<PathBuf>> {
    fn find(directory: &Path, depth: usize) -> Result<Option<PathBuf>> {
        if depth > 8 {
            return Ok(None);
        }
        for entry in fs::read_dir(directory)
            .with_context(|| format!("could not inspect {}", directory.display()))?
        {
            let entry = entry.context("could not read the extracted release")?;
            let file_type = entry
                .file_type()
                .context("could not inspect an extracted release entry")?;
            if file_type.is_dir() {
                if let Some(bundle) = find(&entry.path(), depth + 1)? {
                    return Ok(Some(bundle));
                }
                continue;
            }
            if !file_type.is_file() || entry.file_name() != "scrcpy" {
                continue;
            }
            let directory = entry.path();
            let Some(parent) = directory.parent() else {
                continue;
            };
            let server = parent.join("scrcpy-server");
            let adb = parent.join("adb");
            if server.is_file() && is_executable(&directory)? && is_executable(&adb)? {
                return Ok(Some(directory));
            }
        }
        Ok(None)
    }

    find(root, 0)
}

fn is_executable(path: &Path) -> Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let metadata =
        fs::metadata(path).with_context(|| format!("could not inspect {}", path.display()))?;
    Ok(metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn installed_program() -> Option<PathBuf> {
    let root = install_root().ok()?;
    let marker = fs::read_to_string(root.join("current")).ok()?;
    let mut lines = marker.lines();
    let tag = lines.next()?;
    let folder = lines.next()?;
    let relative = PathBuf::from(lines.next()?);
    if !valid_release_tag(tag)
        || !folder.starts_with(&format!("{tag}-"))
        || !is_single_path_component(folder)
        || validate_archive_path(&relative).is_err()
    {
        return None;
    }

    let version_dir = root.join("versions").join(folder);
    let program = version_dir.join(relative);
    let canonical_version_dir = version_dir.canonicalize().ok()?;
    let canonical_program = program.canonicalize().ok()?;
    if !canonical_program.starts_with(canonical_version_dir)
        || !is_executable(&canonical_program).ok()?
    {
        return None;
    }
    Some(canonical_program)
}

fn is_single_path_component(value: &str) -> bool {
    let mut components = Path::new(value).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn install_root() -> Result<PathBuf> {
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        let data_home = PathBuf::from(data_home);
        if data_home.is_absolute() {
            return Ok(data_home.join("castdroid").join("scrcpy"));
        }
    }
    let home = std::env::var_os("HOME").ok_or_else(|| anyhow!("HOME is not set"))?;
    Ok(PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("castdroid")
        .join("scrcpy"))
}

fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}-{nanos}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release_with_asset(name: &str, url: &str, digest: &str) -> Value {
        json!({
            "tag_name": "v5.1",
            "draft": false,
            "prerelease": false,
            "assets": [{
                "name": name,
                "browser_download_url": url,
                "digest": digest,
                "size": 18_210_935
            }]
        })
    }

    #[test]
    fn accepts_latest_official_linux_x86_64_asset() {
        let release = release_with_asset(
            "scrcpy-linux-x86_64-v5.1.tar.gz",
            "https://github.com/Genymobile/scrcpy/releases/download/v5.1/scrcpy-linux-x86_64-v5.1.tar.gz",
            "sha256:2baf9aa7ce484f23fea9acde48dc9d339a271c04ba36df301a6741ffa96e769e",
        );

        let asset = parse_release_asset(&release).unwrap();
        assert_eq!(asset.tag, "v5.1");
        assert_eq!(asset.size, 18_210_935);
    }

    #[test]
    fn rejects_untrusted_release_urls_and_digests() {
        let mut release = release_with_asset(
            "scrcpy-linux-x86_64-v5.1.tar.gz",
            "https://example.com/scrcpy-linux-x86_64-v5.1.tar.gz",
            "sha256:2baf9aa7ce484f23fea9acde48dc9d339a271c04ba36df301a6741ffa96e769e",
        );
        assert!(parse_release_asset(&release).is_err());

        release["assets"][0]["browser_download_url"] = json!(
            "https://github.com/Genymobile/scrcpy/releases/download/v5.1/scrcpy-linux-x86_64-v5.1.tar.gz"
        );
        release["assets"][0]["digest"] = json!("sha1:bad");
        assert!(parse_release_asset(&release).is_err());
    }

    #[test]
    fn rejects_unsafe_release_tags_and_archive_paths() {
        assert!(valid_release_tag("v5.1"));
        assert!(!valid_release_tag("../v5.1"));
        assert!(!valid_release_tag("v5..1"));
        assert!(validate_archive_path(Path::new("scrcpy-linux-x86_64/scrcpy")).is_ok());
        assert!(validate_archive_path(Path::new("../scrcpy")).is_err());
        assert!(validate_archive_path(Path::new("/tmp/scrcpy")).is_err());
    }
}
