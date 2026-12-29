//! Small local trace for intermittent hotkey and window activation failures.
//! Never include screen contents, window titles, clipboard data or settings.
use std::io::Write;

pub fn event(message: std::fmt::Arguments<'_>) {
    log::info!("{message}");
    let Some(dir) = dirs::data_local_dir().map(|p| p.join("skrino")) else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("capture.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() >= 128 * 1024) {
        let _ = std::fs::rename(&path, dir.join("capture.old.log"));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let line = format!(
            "{} [{}] {message}\n",
            chrono::Local::now().format("%F %T%.3f"),
            std::process::id()
        );
        let _ = file.write_all(line.as_bytes());
    }
}
