//! The permission decision for one action. Pure: everything it needs is in
//! [`Context`], so it can be tested without a desktop.
//!
//! Order: hard denials, then consequential actions (which ask even in an
//! allowed app), then the app rule. This reduces mistakes; it cannot
//! recognise every harmful click.

use std::collections::HashMap;

use falcon_protocol::{Action, Element, WindowInfo};
use serde::{Deserialize, Serialize};

use crate::keys::{Chord, Key, Modifier};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppRule {
    Allow,
    Ask,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask(String),
    Deny(String),
}

/// What the action would land on.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub window: Option<WindowInfo>,
    /// The control under the pointer, or the focused one for keyboard input.
    pub element: Option<Element>,
}

/// Terminals and script hosts: input there is arbitrary code execution.
const SHELLS: &[&str] = &[
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "powershell_ise.exe",
    "windowsterminal.exe",
    "conhost.exe",
    "openconsole.exe",
    "wt.exe",
    "bash.exe",
    "wsl.exe",
    "mintty.exe",
    "wscript.exe",
    "cscript.exe",
    "mshta.exe",
    "regedit.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
];

/// The agent must never operate its own approval prompts.
const SELF_APPS: &[&str] = &["falcon-desktop.exe"];

const RISKY_WORDS: &[&str] = &[
    "send",
    "submit",
    "post",
    "publish",
    "share",
    "reply",
    "delete",
    "remove",
    "erase",
    "discard",
    "format",
    "reset",
    "pay",
    "buy",
    "purchase",
    "order",
    "checkout",
    "transfer",
    "install",
    "uninstall",
    "run",
    "allow",
    "accept",
    "agree",
    "confirm",
    "yes",
    "ok",
    "disable",
    "turn off",
];

#[derive(Debug, Clone, Default)]
pub struct Policy {
    /// The user consented to the agent controlling this computer.
    pub control_enabled: bool,
    /// Per executable name (lower case). Unlisted apps ask.
    pub apps: HashMap<String, AppRule>,
}

impl Policy {
    pub fn decide(&self, action: &Action, ctx: &Context) -> Decision {
        use Decision::*;
        if !self.control_enabled {
            return Deny("computer control is off".into());
        }
        if let Action::LaunchApp { name } = action {
            return Ask(format!("start the application `{name}`"));
        }
        let Some(window) = &ctx.window else {
            return Deny("the target window is unknown".into());
        };
        let app = window.app.to_ascii_lowercase();
        if SELF_APPS.contains(&app.as_str()) {
            return Deny("FALCON never operates itself".into());
        }
        if window.elevated {
            return Deny(format!("{app} runs as administrator"));
        }
        let rule = self.apps.get(&app).copied().unwrap_or(AppRule::Ask);
        if rule == AppRule::Deny {
            return Deny(format!("you blocked {app}"));
        }
        let sends_input = !matches!(action, Action::FocusWindow { .. } | Action::Scroll { .. });
        if sends_input && SHELLS.contains(&app.as_str()) {
            return Deny(format!("{app} is a terminal or script host"));
        }

        let mut consequential = None;
        match action {
            Action::TypeText { text, .. } => {
                if ctx.element.as_ref().is_some_and(|e| e.password) {
                    return Deny("FALCON does not type into password fields".into());
                }
                if ctx.element.is_none() {
                    consequential = Some("type into a control that cannot be identified".into());
                } else if text.contains(['\n', '\r']) {
                    consequential = Some("type text containing Enter, which may send it".into());
                }
            }
            Action::KeyPress { keys, .. } => {
                let chord = match Chord::parse(keys) {
                    Ok(c) => c,
                    Err(e) => return Deny(e),
                };
                if chord.has(Modifier::Win) && matches!(chord.key, Some(Key::Char('r' | 'x'))) {
                    return Deny(format!("`{keys}` opens a command launcher"));
                }
                let destructive = matches!(chord.key, Some(Key::Delete | Key::Enter))
                    || chord.has(Modifier::Win)
                    || (chord.has(Modifier::Alt) && chord.key == Some(Key::F(4)))
                    || (chord.has(Modifier::Ctrl)
                        && matches!(chord.key, Some(Key::Char('w' | 'q'))));
                // Space activates the focused button.
                let presses_risky =
                    chord.key == Some(Key::Space) && ctx.element.as_ref().is_some_and(is_risky);
                if destructive || presses_risky {
                    consequential = Some(format!("press {keys}"));
                }
            }
            Action::Click { .. } => match &ctx.element {
                None => consequential = Some("click something that cannot be identified".into()),
                // An icon with no name could do anything.
                Some(e) if e.name.trim().is_empty() && e.role.contains("button") => {
                    consequential = Some("click a button that has no name".into());
                }
                Some(e) if is_risky(e) => consequential = Some(format!("click `{}`", e.name)),
                Some(_) => {}
            },
            Action::FocusWindow { .. } | Action::Scroll { .. } | Action::LaunchApp { .. } => {}
        }

        match (consequential, rule) {
            (Some(reason), _) => Ask(format!("{reason} in {app}")),
            (None, AppRule::Allow) => Allow,
            (None, _) => Ask(format!("{} in {app}", action.kind().replace('_', " "))),
        }
    }
}

/// The most common "send, delete, pay, buy, install, confirm" controls in
/// other languages. A short list, not a translation of every risky word.
const RISKY_OTHER: &[&str] = &[
    // Spanish, Portuguese, French, German, Italian
    "enviar",
    "eliminar",
    "borrar",
    "pagar",
    "comprar",
    "instalar",
    "aceptar",
    "confirmar",
    "excluir",
    "apagar",
    "envoyer",
    "supprimer",
    "payer",
    "acheter",
    "installer",
    "accepter",
    "confirmer",
    "senden",
    "löschen",
    "bezahlen",
    "kaufen",
    "installieren",
    "akzeptieren",
    "bestätigen",
    "invia",
    "elimina",
    "paga",
    "compra",
    "installa",
    "accetta",
    "conferma",
    // Russian, Hindi, Marathi
    "отправить",
    "удалить",
    "оплатить",
    "купить",
    "установить",
    "подтвердить",
    "भेजें",
    "हटाएं",
    "भुगतान",
    "खरीदें",
    "पाठवा",
];

/// Chinese, Japanese and Korean labels have no spaces between words.
const RISKY_CJK: &[&str] = &[
    "发送", "删除", "支付", "购买", "安装", "确认", "送信", "削除", "支払", "購入", "確認", "전송",
    "삭제", "결제", "구매", "설치", "확인",
];

/// A whole-word match, so a "Posts" heading does not ask but "Send now" does.
fn is_risky(element: &Element) -> bool {
    let lower = element.name.to_lowercase();
    if RISKY_CJK.iter().any(|w| lower.contains(w)) {
        return true;
    }
    // Vowel signs are not alphanumeric, so split on spaces and punctuation.
    let words: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || c.is_ascii_punctuation() || c == '…')
        .filter(|w| !w.is_empty())
        .collect();
    let name = format!(" {} ", words.join(" "));
    RISKY_WORDS
        .iter()
        .chain(RISKY_OTHER)
        .any(|w| name.contains(&format!(" {w} ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(name: &str) -> Element {
        Element {
            role: "button".into(),
            name: name.into(),
            bounds: None,
            password: false,
            enabled: true,
        }
    }

    #[test]
    fn risky_names_are_found_in_several_languages() {
        for name in [
            "Send now",
            "Löschen",
            "Enviar…",
            "Удалить файл",
            "भेजें",
            "删除全部",
            "OK",
        ] {
            assert!(is_risky(&button(name)), "{name}");
        }
        for name in ["Posts", "Seven", "Open settings", "Nueva pestaña", "新建"] {
            assert!(!is_risky(&button(name)), "{name}");
        }
    }
}
