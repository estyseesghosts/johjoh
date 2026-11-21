//! Streaming downloads with an all-or-nothing install.
//!
//! The bytes go to a sibling temporary file first. Only a download that
//! matches the published size, the expected SHA-256 and the format's magic
//! number replaces the cache entry, so an interrupted or truncated transfer
//! can never leave a corrupt `.3dsx` behind.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{AssetKind, Client, Downloaded, ReleaseError};

const CHUNK: usize = 64 << 10;

impl Client {
    pub(crate) fn download_asset(
        &self,
        asset: &crate::ReleaseAsset,
        expected_sha256: Option<&str>,
        dest: &Path,
        kind: AssetKind,
        origin: &'static str,
        progress: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Downloaded, ReleaseError> {
        let dir = dest
            .parent()
            .ok_or_else(|| ReleaseError::Parse(format!("cache path {}", dest.display())))?;
        fs::create_dir_all(dir)?;

        let (status, headers, mut body) = self.get_follow(&asset.download_url)?;
        if status != 200 {
            return Err(ReleaseError::Http { status, url: asset.download_url.clone() });
        }
        let content_length = headers.get("content-length").and_then(|v| v.parse::<u64>().ok());
        let total = content_length.filter(|n| *n > 0).or(Some(asset.size).filter(|n| *n > 0));

        let mut temp = TempFile::new(dest)?;
        let mut hasher = Sha256::new();
        let mut written = 0u64;
        let mut buf = vec![0u8; CHUNK];
        loop {
            let n = match body.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            };
            hasher.update(&buf[..n]);
            temp.write_all(&buf[..n])?;
            written += n as u64;
            if !progress(written, total) {
                return Err(ReleaseError::Cancelled);
            }
        }
        temp.finish()?;

        // A short or over-long transfer is a failed transfer even when the
        // HTTP client did not report an error.
        if let Some(length) = content_length {
            if written != length {
                return Err(ReleaseError::Incomplete {
                    asset: asset.name.clone(),
                    expected: length,
                    actual: written,
                });
            }
        }
        if asset.size > 0 && written != asset.size {
            return Err(ReleaseError::Incomplete {
                asset: asset.name.clone(),
                expected: asset.size,
                actual: written,
            });
        }

        let sha256 = hex::encode(hasher.finalize());
        if let Some(expected) = expected_sha256 {
            if !sha256.eq_ignore_ascii_case(expected) {
                return Err(ReleaseError::DigestMismatch {
                    asset: asset.name.clone(),
                    expected: expected.to_ascii_lowercase(),
                    actual: sha256,
                    origin,
                });
            }
        }
        if !kind.matches(temp.path())? {
            return Err(kind.error(&asset.name));
        }

        temp.install(dest)?;
        Ok(Downloaded { sha256, size: written })
    }
}

/// A `.part` file that deletes itself unless it is installed.
struct TempFile {
    file: Option<File>,
    path: PathBuf,
}

impl TempFile {
    fn new(dest: &Path) -> Result<TempFile, ReleaseError> {
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "download".into());
        let dir = dest.parent().unwrap_or_else(|| Path::new("."));
        // A unique name lets two concurrent builds download at once without
        // sharing a temporary file.
        let path = dir.join(format!(".{name}.part-{}-{}", std::process::id(), crate::next_counter()));
        let file = File::create(&path)?;
        Ok(TempFile { file: Some(file), path })
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.file.as_mut().expect("temp file is open").write_all(bytes)
    }

    /// Flush and close the handle so the file can be renamed on every
    /// platform.
    fn finish(&mut self) -> std::io::Result<()> {
        if let Some(mut file) = self.file.take() {
            file.flush()?;
        }
        Ok(())
    }

    /// Move the finished file into place. Windows refuses to rename over an
    /// existing file, so the old copy is moved aside first and restored if the
    /// swap fails.
    fn install(mut self, dest: &Path) -> Result<(), ReleaseError> {
        self.finish()?;
        let backup = dest.with_extension(format!("old-{}-{}", std::process::id(), crate::next_counter()));
        let had_old = dest.exists();
        if had_old {
            fs::rename(dest, &backup)?;
        }
        match fs::rename(&self.path, dest) {
            Ok(()) => {
                self.path = PathBuf::new();
                if had_old {
                    let _ = fs::remove_file(&backup);
                }
                Ok(())
            }
            Err(e) => {
                if had_old {
                    let _ = fs::rename(&backup, dest);
                }
                Err(e.into())
            }
        }
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.path.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.path);
        }
    }
}
