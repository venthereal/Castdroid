use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub fn unique_recording_path(directory: &Path) -> Result<PathBuf> {
    fs::create_dir_all(directory).with_context(|| {
        format!(
            "could not create recording directory {}",
            directory.display()
        )
    })?;
    let mut random = File::open("/dev/urandom").context("could not access system random source")?;

    loop {
        let mut bytes = [0; 16];
        random
            .read_exact(&mut bytes)
            .context("could not read random recording name")?;
        let suffix: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = directory.join(format!("castdroid-{suffix}.mp4"));
        if !path.exists() {
            return Ok(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_distinct_mp4_paths_in_the_requested_directory() {
        let directory =
            std::env::temp_dir().join(format!("castdroid-recording-test-{}", std::process::id()));
        let first = unique_recording_path(&directory).expect("first recording path");
        let second = unique_recording_path(&directory).expect("second recording path");

        assert_eq!(first.parent(), Some(directory.as_path()));
        assert_ne!(first, second);
        assert!(first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("castdroid-"));
        assert_eq!(first.extension().and_then(|ext| ext.to_str()), Some("mp4"));

        let _ = fs::remove_dir_all(directory);
    }
}
