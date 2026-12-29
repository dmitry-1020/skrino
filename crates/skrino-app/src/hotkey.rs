//! Parse a human hotkey string (e.g. "PrintScreen", "Ctrl+Shift+S") into a
//! `global_hotkey::hotkey::HotKey`, and manage (re)registration.

use global_hotkey::{
    GlobalHotKeyManager,
    hotkey::{Code, HotKey, Modifiers},
};

/// Parse a "+"-separated hotkey string. Modifiers in any order, the last token
/// is the key. Case-insensitive. Returns a human-readable error on failure.
pub fn parse(spec: &str) -> Result<HotKey, String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err("пустая комбинация".into());
    }

    let mut mods = Modifiers::empty();
    let mut key: Option<Code> = None;

    for raw in spec.split('+') {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        let lower = tok.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" | "ctl" => mods |= Modifiers::CONTROL,
            "shift" => mods |= Modifiers::SHIFT,
            "alt" | "option" | "opt" => mods |= Modifiers::ALT,
            "meta" | "super" | "win" | "windows" | "cmd" | "command" => mods |= Modifiers::META,
            _ => {
                if key.is_some() {
                    return Err(format!("несколько основных клавиш в «{spec}»"));
                }
                key = Some(parse_code(&lower).ok_or_else(|| format!("неизвестная клавиша «{tok}»"))?);
            }
        }
    }

    let key = key.ok_or_else(|| "не указана основная клавиша".to_string())?;
    let mods = if mods.is_empty() { None } else { Some(mods) };
    Ok(HotKey::new(mods, key))
}

fn parse_code(lower: &str) -> Option<Code> {
    // Single letter a-z.
    if lower.len() == 1 {
        let c = lower.chars().next().unwrap();
        if c.is_ascii_alphabetic() {
            return Some(match c {
                'a' => Code::KeyA, 'b' => Code::KeyB, 'c' => Code::KeyC, 'd' => Code::KeyD,
                'e' => Code::KeyE, 'f' => Code::KeyF, 'g' => Code::KeyG, 'h' => Code::KeyH,
                'i' => Code::KeyI, 'j' => Code::KeyJ, 'k' => Code::KeyK, 'l' => Code::KeyL,
                'm' => Code::KeyM, 'n' => Code::KeyN, 'o' => Code::KeyO, 'p' => Code::KeyP,
                'q' => Code::KeyQ, 'r' => Code::KeyR, 's' => Code::KeyS, 't' => Code::KeyT,
                'u' => Code::KeyU, 'v' => Code::KeyV, 'w' => Code::KeyW, 'x' => Code::KeyX,
                'y' => Code::KeyY, _ => Code::KeyZ,
            });
        }
        if c.is_ascii_digit() {
            return Some(match c {
                '0' => Code::Digit0, '1' => Code::Digit1, '2' => Code::Digit2, '3' => Code::Digit3,
                '4' => Code::Digit4, '5' => Code::Digit5, '6' => Code::Digit6, '7' => Code::Digit7,
                '8' => Code::Digit8, _ => Code::Digit9,
            });
        }
    }

    // Function keys F1..F12.
    if let Some(n) = lower.strip_prefix('f').and_then(|r| r.parse::<u8>().ok()) {
        return Some(match n {
            1 => Code::F1, 2 => Code::F2, 3 => Code::F3, 4 => Code::F4,
            5 => Code::F5, 6 => Code::F6, 7 => Code::F7, 8 => Code::F8,
            9 => Code::F9, 10 => Code::F10, 11 => Code::F11, 12 => Code::F12,
            _ => return None,
        });
    }

    Some(match lower {
        "printscreen" | "prtsc" | "prtscr" | "prntscrn" | "print" | "snapshot" => Code::PrintScreen,
        "space" | "spacebar" => Code::Space,
        "enter" | "return" => Code::Enter,
        "esc" | "escape" => Code::Escape,
        "tab" => Code::Tab,
        "backspace" => Code::Backspace,
        "delete" | "del" => Code::Delete,
        "insert" | "ins" => Code::Insert,
        "home" => Code::Home,
        "end" => Code::End,
        "pageup" | "pgup" => Code::PageUp,
        "pagedown" | "pgdn" => Code::PageDown,
        "up" | "arrowup" => Code::ArrowUp,
        "down" | "arrowdown" => Code::ArrowDown,
        "left" | "arrowleft" => Code::ArrowLeft,
        "right" | "arrowright" => Code::ArrowRight,
        _ => return None,
    })
}

/// Keep registrations by combination. Swapping two actions must not try to
/// register a key while the other action still owns it.
#[derive(Default)]
pub struct HotkeyRegistration {
    manager: Option<GlobalHotKeyManager>,
    active: [Option<HotKey>; 4],
}

impl HotkeyRegistration {
    pub fn action(&self, id: u32) -> Option<crate::tray::TrayCommand> {
        use crate::tray::TrayCommand::*;
        let i = self
            .active
            .iter()
            .position(|key| key.is_some_and(|k| k.id() == id))?;
        Some([CaptureRegion, CaptureFull, RecordRegion, RecordFull][i])
    }

    /// Return the menu labels and a list of unavailable combinations.
    pub fn apply(&mut self, specs: [&str; 4]) -> ([String; 4], Vec<String>) {
        if self.manager.is_none() {
            self.manager = GlobalHotKeyManager::new()
                .map_err(|e| {
                    log::error!("hotkey manager init failed: {e}");
                })
                .ok();
        }
        let Some(manager) = &self.manager else {
            return (
                specs.map(|s| format!("{s} (недоступно)")),
                vec!["Сбой службы клавиш".into()],
            );
        };
        let old = self.active;
        let (active, labels, failed) = bind(old, specs, |k| {
            manager.register(k).map_err(|e| e.to_string())
        });
        for key in old.into_iter().flatten() {
            if !active.contains(&Some(key))
                && let Err(e) = manager.unregister(key)
            {
                log::warn!("hotkey unregister failed: {e}");
            }
        }
        self.active = active;
        (labels, failed)
    }
}

fn bind(
    old: [Option<HotKey>; 4],
    specs: [&str; 4],
    mut register: impl FnMut(HotKey) -> Result<(), String>,
) -> ([Option<HotKey>; 4], [String; 4], Vec<String>) {
    let mut next = [None; 4];
    let mut failed = Vec::new();
    let mut labels = specs.map(str::to_owned);
    for (i, spec) in specs.into_iter().enumerate() {
        let result = parse(spec).and_then(|mut key| {
            let same = |k: &HotKey| k.key == key.key && k.mods == key.mods;
            if next.iter().flatten().any(same) {
                return Err("комбинация повторяется".into());
            }
            if let Some(existing) = old.iter().flatten().find(|k| same(k)) {
                return Ok(*existing);
            }
            // RegisterHotKey accepts application ids up to 0xBFFF. The
            // library's default id shifts modifiers into the high word.
            #[cfg(windows)]
            {
                key.id = (1..=8)
                    .find(|id| !old.iter().chain(&next).flatten().any(|k| k.id() == *id))
                    .expect("at most four old and three new registrations");
            }
            register(key)?;
            Ok(key)
        });
        match result {
            Ok(key) => next[i] = Some(key),
            Err(e) => {
                log::warn!("cannot register {spec}: {e}");
                failed.push(spec.to_owned());
                labels[i] = format!("{spec} (недоступно)");
            }
        }
    }
    // Preserve a working shortcut on conflict unless it moved to another action.
    for i in 0..4 {
        if next[i].is_none()
            && let Some(key) = old[i]
            && !next.contains(&Some(key))
        {
            next[i] = Some(key);
            let label = key.to_string().replace("Digit", "").replace("Key", "");
            labels[i] = format!("{label} (временно)");
        }
    }
    (next, labels, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_printscreen() {
        let hk = parse("PrintScreen").unwrap();
        assert_eq!(hk, HotKey::new(None, Code::PrintScreen));
    }

    #[test]
    fn parses_ctrl_shift_s_any_case() {
        let hk = parse("ctrl+SHIFT+s").unwrap();
        assert_eq!(
            hk,
            HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyS)
        );
    }

    #[test]
    fn parses_function_key() {
        assert_eq!(parse("F12").unwrap(), HotKey::new(None, Code::F12));
        assert_eq!(parse("f1").unwrap(), HotKey::new(None, Code::F1));
    }

    #[test]
    fn parses_ctrl_shift_digit() {
        // The new default hotkeys use digit keys.
        let mods = Modifiers::CONTROL | Modifiers::SHIFT;
        assert_eq!(
            parse("Ctrl+Shift+3").unwrap(),
            HotKey::new(Some(mods), Code::Digit3)
        );
        assert_eq!(
            parse("ctrl+shift+4").unwrap(),
            HotKey::new(Some(mods), Code::Digit4)
        );
    }

    #[test]
    fn parses_all_digits() {
        let expected = [
            ("0", Code::Digit0),
            ("1", Code::Digit1),
            ("2", Code::Digit2),
            ("3", Code::Digit3),
            ("4", Code::Digit4),
            ("5", Code::Digit5),
            ("6", Code::Digit6),
            ("7", Code::Digit7),
            ("8", Code::Digit8),
            ("9", Code::Digit9),
        ];
        for (s, code) in expected {
            assert_eq!(parse(s).unwrap(), HotKey::new(None, code), "digit {s}");
        }
    }

    #[test]
    fn parses_sample_letters() {
        assert_eq!(parse("a").unwrap(), HotKey::new(None, Code::KeyA));
        assert_eq!(parse("Z").unwrap(), HotKey::new(None, Code::KeyZ));
        assert_eq!(
            parse("Alt+q").unwrap(),
            HotKey::new(Some(Modifiers::ALT), Code::KeyQ)
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("").is_err());
        assert!(parse("Ctrl+").is_err());
        assert!(parse("Nope").is_err());
        assert!(parse("Ctrl+A+B").is_err());
    }

    const DEFAULTS: [&str; 4] = [
        "Ctrl+Shift+3",
        "Ctrl+Shift+4",
        "Ctrl+Shift+5",
        "Ctrl+Shift+6",
    ];

    #[test]
    fn swapping_actions_keeps_all_registrations() {
        let (old, _, _) = bind([None; 4], DEFAULTS, |_| Ok(()));
        let mut specs = DEFAULTS;
        specs.swap(0, 1);
        let (new, _, errors) = bind(old, specs, |_| panic!("already registered"));
        assert!(errors.is_empty());
        assert_eq!(new, [old[1], old[0], old[2], old[3]]);
        #[cfg(windows)]
        for key in new.into_iter().flatten() {
            assert!(key.id() <= 0xBFFF);
        }
    }

    #[test]
    fn conflict_keeps_old_binding_until_retry() {
        let (old, _, _) = bind([None; 4], DEFAULTS, |_| Ok(()));
        let mut specs = DEFAULTS;
        specs[0] = "Alt+S";
        let (active, labels, failed) = bind(old, specs, |_| Err("busy".into()));
        assert_eq!(active, old);
        assert!(labels[0].contains("временно"));
        assert_eq!(
            parse(labels[0].split_whitespace().next().unwrap()).unwrap(),
            parse(DEFAULTS[0]).unwrap()
        );
        assert_eq!(failed, ["Alt+S"]);
        let (new, _, errors) = bind(active, specs, |_| Ok(()));
        assert!(errors.is_empty());
        assert_ne!(new[0], old[0]);
        assert_eq!(&new[1..], &old[1..]);
    }

    #[test]
    fn failed_key_cannot_steal_another_actions_binding() {
        let (old, _, _) = bind([None; 4], DEFAULTS, |_| Ok(()));
        let specs = ["Alt+S", DEFAULTS[0], DEFAULTS[2], DEFAULTS[3]];
        let (new, _, _) = bind(old, specs, |_| Err("busy".into()));
        assert_eq!(new[0], None);
        assert_eq!(new[1], old[0]);
    }
}
