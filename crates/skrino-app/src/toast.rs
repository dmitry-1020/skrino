//! Lightweight toast notifications: rounded cards that fade in/out at the
//! bottom-centre of the current window.

use egui::{Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Order, RichText, Stroke, Vec2};

use crate::theme::Palette;

#[derive(Clone)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// What happens when the user clicks a toast button.
pub enum ToastAction {
    None,
    /// Open this URL in the browser.
    OpenUrl(String),
    /// Re-run the last share attempt.
    Retry,
    /// Open the settings window (`--settings`), e.g. to fix bad credentials.
    OpenSettings,
    /// Reveal this file in the system file manager (Explorer /select).
    RevealFile(std::path::PathBuf),
    /// Remember `dir` as the silent-save folder (sets `save_dir` and turns
    /// `ask_where_to_save` off).
    RememberSaveFolder(std::path::PathBuf),
    /// Re-run this one save through the file dialog (already-encoded bytes,
    /// so no re-render is needed).
    ReSaveAs { bytes: Vec<u8>, filename: String },
}

/// A labelled, clickable action rendered inside a toast card.
struct ToastButton {
    label: &'static str,
    action: ToastAction,
}

struct Toast {
    message: String,
    kind: ToastKind,
    created: f64,
    duration: f32,
    buttons: Vec<ToastButton>,
}

#[derive(Default)]
pub struct Toasts {
    items: Vec<Toast>,
}

impl Toasts {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn info(&mut self, msg: impl Into<String>) {
        self.push(msg.into(), ToastKind::Info, 3.0, Vec::new());
    }

    pub fn success(&mut self, msg: impl Into<String>) {
        self.push(msg.into(), ToastKind::Success, 3.0, Vec::new());
    }

    pub fn error(&mut self, msg: impl Into<String>) {
        self.push(msg.into(), ToastKind::Error, 5.0, Vec::new());
    }

    /// A success toast with an «Открыть» button that opens `url`.
    pub fn link(&mut self, msg: impl Into<String>, url: impl Into<String>) {
        self.push(
            msg.into(),
            ToastKind::Success,
            8.0,
            vec![ToastButton {
                label: "Открыть",
                action: ToastAction::OpenUrl(url.into()),
            }],
        );
    }

    /// An error toast with a «Повторить» button that retries the last share.
    pub fn error_retry(&mut self, msg: impl Into<String>) {
        self.push(
            msg.into(),
            ToastKind::Error,
            10.0,
            vec![ToastButton {
                label: "Повторить",
                action: ToastAction::Retry,
            }],
        );
    }

    /// An auth-failure error toast: retry, plus «Открыть настройки» to fix the
    /// broken credentials.
    pub fn error_retry_auth(&mut self, msg: impl Into<String>) {
        self.push(
            msg.into(),
            ToastKind::Error,
            12.0,
            vec![
                ToastButton {
                    label: "Повторить",
                    action: ToastAction::Retry,
                },
                ToastButton {
                    label: "Открыть настройки",
                    action: ToastAction::OpenSettings,
                },
            ],
        );
    }

    /// A success toast with an «Открыть папку» button that reveals `path`.
    pub fn saved(&mut self, msg: impl Into<String>, path: std::path::PathBuf) {
        self.push(
            msg.into(),
            ToastKind::Success,
            8.0,
            vec![ToastButton {
                label: "Открыть папку",
                action: ToastAction::RevealFile(path),
            }],
        );
    }

    /// A silent-save success toast: reveal the folder, or redo just this save
    /// through the dialog.
    pub fn saved_silent(
        &mut self,
        msg: impl Into<String>,
        path: std::path::PathBuf,
        bytes: Vec<u8>,
        filename: String,
    ) {
        self.push(
            msg.into(),
            ToastKind::Success,
            8.0,
            vec![
                ToastButton {
                    label: "Открыть папку",
                    action: ToastAction::RevealFile(path),
                },
                ToastButton {
                    label: "Изменить…",
                    action: ToastAction::ReSaveAs { bytes, filename },
                },
            ],
        );
    }

    /// A dialog-save success toast that offers to remember `dir` for future
    /// silent saves.
    pub fn saved_ask_remember(&mut self, msg: impl Into<String>, dir: std::path::PathBuf) {
        self.push(
            msg.into(),
            ToastKind::Success,
            8.0,
            vec![ToastButton {
                label: "Запомнить папку",
                action: ToastAction::RememberSaveFolder(dir),
            }],
        );
    }

    fn push(
        &mut self,
        message: String,
        kind: ToastKind,
        duration: f32,
        buttons: Vec<ToastButton>,
    ) {
        self.items.push(Toast {
            message,
            kind,
            created: instant_seconds(),
            duration,
            buttons,
        });
        // Keep the stack short.
        while self.items.len() > 4 {
            self.items.remove(0);
        }
    }

    pub fn has_retry(&self) -> bool {
        self.items.iter().any(|t| {
            t.buttons
                .iter()
                .any(|b| matches!(b.action, ToastAction::Retry))
        })
    }

    /// An older retry must never send the new screenshot.
    pub fn clear_retry(&mut self) {
        for toast in &mut self.items {
            toast
                .buttons
                .retain(|b| !matches!(b.action, ToastAction::Retry));
        }
    }

    /// Draw the toasts. Returns an action if the user clicked a toast that has
    /// one. Expired toasts are dropped.
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette) -> ToastAction {
        if self.items.is_empty() {
            return ToastAction::None;
        }

        let now = instant_seconds();
        // Drop fully-expired toasts.
        self.items
            .retain(|t| (now - t.created) as f32 <= t.duration + 0.4);

        if self.items.is_empty() {
            return ToastAction::None;
        }
        // Keep animating while visible.
        ctx.request_repaint_after(std::time::Duration::from_millis(33));

        let mut clicked = None;

        Area::new(Id::new("skrino_toasts"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -28.0))
            .order(Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                for (idx, toast) in self.items.iter().enumerate() {
                    let elapsed = (now - toast.created) as f32;
                    let alpha = fade_alpha(elapsed, toast.duration);
                    let (accent, icon) = match toast.kind {
                        ToastKind::Info => (palette.accent, egui_phosphor::regular::INFO),
                        ToastKind::Success => {
                            (palette.success, egui_phosphor::regular::CHECK_CIRCLE)
                        }
                        ToastKind::Error => {
                            (palette.danger, egui_phosphor::regular::WARNING_CIRCLE)
                        }
                    };
                    let frame = Frame::new()
                        .fill(alpha_col(palette.surface, alpha))
                        .stroke(Stroke::new(1.0, alpha_col(palette.border, alpha)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .outer_margin(egui::Margin::symmetric(0, 4));

                    frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(icon)
                                    .color(alpha_col(accent, alpha))
                                    .font(FontId::proportional(18.0)),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(&toast.message)
                                    .color(alpha_col(palette.text, alpha))
                                    .font(FontId::proportional(14.0)),
                            );
                            // Action buttons: each is an individually clickable label.
                            for (button_idx, button) in toast.buttons.iter().enumerate() {
                                ui.add_space(8.0);
                                let resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(button.label)
                                                .color(alpha_col(accent, alpha))
                                                .font(FontId::proportional(13.0)),
                                        )
                                        .sense(egui::Sense::click()),
                                    );
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    clicked = Some((idx, button_idx));
                                }
                            }
                        });
                    });
                }
            });

        // Move the action out. ReSaveAs may own a multi-megabyte image.
        if let Some((idx, button)) = clicked {
            self.items.remove(idx).buttons.swap_remove(button).action
        } else {
            ToastAction::None
        }
    }
}

/// Fade in over the first 0.15s, hold, fade out over the last 0.4s.
fn fade_alpha(elapsed: f32, duration: f32) -> f32 {
    let fade_in = (elapsed / 0.15).clamp(0.0, 1.0);
    let remaining = duration - elapsed;
    let fade_out = (remaining / 0.4).clamp(0.0, 1.0);
    fade_in.min(fade_out)
}

fn alpha_col(c: Color32, alpha: f32) -> Color32 {
    c.gamma_multiply(alpha.clamp(0.0, 1.0))
}

fn instant_seconds() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    start.elapsed().as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_upload_clears_stale_retry_but_preserves_settings() {
        let mut toasts = Toasts::default();
        toasts.error_retry_auth("invalid credentials");
        assert!(toasts.has_retry());
        toasts.clear_retry();
        assert!(!toasts.has_retry());
        assert!(matches!(
            toasts.items[0].buttons[0].action,
            ToastAction::OpenSettings
        ));
    }
}
