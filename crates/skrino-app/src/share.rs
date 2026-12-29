//! Background upload orchestration. The blocking `skrino_upload::upload` call
//! runs on a worker thread; the result comes back over an mpsc channel that the
//! UI polls each frame. On failure the PNG is auto-saved locally so the shot is
//! never lost.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use skrino_upload::{UploadConfig, UploadError};

/// A screenshot is shared with the retry button. A recording stays on disk.
pub enum Payload {
    Screenshot(Arc<Vec<u8>>),
    Recording(PathBuf),
}

impl Payload {
    fn upload(&self, config: &UploadConfig, filename: &str) -> Result<String, UploadError> {
        match self {
            Self::Screenshot(bytes) => skrino_upload::upload(config, filename, bytes),
            Self::Recording(path) => skrino_upload::upload_file(config, filename, path),
        }
    }

    fn save_fallback(&self, dir: &Path, filename: &str) -> Option<PathBuf> {
        std::fs::create_dir_all(dir).ok()?;
        let path = dir.join(filename);
        match self {
            Self::Screenshot(bytes) => std::fs::write(&path, bytes.as_slice()).ok()?,
            Self::Recording(source) => {
                std::fs::copy(source, &path).ok()?;
            }
        }
        Some(path)
    }
}

pub enum ShareResult {
    /// Uploaded; here is the public URL.
    Success(String),
    /// Upload failed. `saved_to` is the local fallback path if the save worked.
    Failure {
        error: String,
        /// The failure was an authentication error (bad password/key) — the UI
        /// offers an «Открыть настройки» rescue on top of «Повторить».
        auth: bool,
        saved_to: Option<PathBuf>,
    },
}

/// A single in-flight upload. Dropping it detaches the worker (result ignored).
pub struct ShareHandle {
    rx: Receiver<ShareResult>,
    done: bool,
}

impl ShareHandle {
    pub fn spawn(
        config: UploadConfig,
        filename: String,
        payload: Payload,
        fallback_dir: PathBuf,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("skrino-upload".into())
            .spawn(move || {
                let result = match payload.upload(&config, &filename) {
                    Ok(url) => ShareResult::Success(url),
                    Err(e) => {
                        let auth = matches!(e, UploadError::Auth(_));
                        let saved_to = payload.save_fallback(&fallback_dir, &filename);
                        ShareResult::Failure {
                            error: e.to_string(),
                            auth,
                            saved_to,
                        }
                    }
                };
                // Receiver may be gone if the editor closed; ignore send errors.
                let _ = tx.send(result);
            })
            .expect("failed to spawn upload thread");

        Self { rx, done: false }
    }

    /// True while the upload is still running.
    pub fn in_flight(&self) -> bool {
        !self.done
    }

    /// Non-blocking poll. Returns `Some` exactly once, when the worker finishes.
    pub fn poll(&mut self) -> Option<ShareResult> {
        if self.done {
            return None;
        }
        match self.rx.try_recv() {
            Ok(res) => {
                self.done = true;
                Some(res)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.done = true;
                Some(ShareResult::Failure {
                    error: "рабочий поток завершился без ответа".into(),
                    auth: false,
                    saved_to: None,
                })
            }
        }
    }
}
