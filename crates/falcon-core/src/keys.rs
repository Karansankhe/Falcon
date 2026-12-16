//! Parsing of key chords such as `ctrl+shift+s`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Win,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    F(u8),
    Enter,
    Tab,
    Escape,
    Backspace,
    Delete,
    Space,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    pub modifiers: Vec<Modifier>,
    pub key: Option<Key>,
}

impl Chord {
    pub fn has(&self, m: Modifier) -> bool {
        self.modifiers.contains(&m)
    }

    /// Parse a chord. A bare `win` is allowed; other modifiers need a key.
    pub fn parse(text: &str) -> Result<Chord, String> {
        let mut modifiers = Vec::new();
        let mut key = None;
        for part in text.split('+') {
            let part = part.trim().to_ascii_lowercase();
            let modifier = match part.as_str() {
                "ctrl" | "control" => Some(Modifier::Ctrl),
                "alt" => Some(Modifier::Alt),
                "shift" => Some(Modifier::Shift),
                "win" | "windows" => Some(Modifier::Win),
                _ => None,
            };
            if let Some(m) = modifier {
                if !modifiers.contains(&m) {
                    modifiers.push(m);
                }
                continue;
            }
            if key.is_some() {
                return Err(format!("more than one key in `{text}`"));
            }
            key = Some(parse_key(&part).ok_or_else(|| format!("unknown key `{part}`"))?);
        }
        if key.is_none() && modifiers != [Modifier::Win] {
            return Err(format!("`{text}` has no key"));
        }
        Ok(Chord { modifiers, key })
    }
}

fn parse_key(s: &str) -> Option<Key> {
    Some(match s {
        "enter" | "return" => Key::Enter,
        "tab" => Key::Tab,
        "esc" | "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "space" => Key::Space,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        _ => {
            if let Some(n) = s.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                return (1..=12).contains(&n).then_some(Key::F(n));
            }
            let mut chars = s.chars();
            let c = chars.next()?;
            if chars.next().is_some() || !c.is_ascii_graphic() {
                return None;
            }
            Key::Char(c)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chords() {
        let c = Chord::parse("Ctrl+Shift+S").unwrap();
        assert_eq!(c.modifiers, [Modifier::Ctrl, Modifier::Shift]);
        assert_eq!(c.key, Some(Key::Char('s')));
        assert_eq!(Chord::parse("win").unwrap().key, None);
        assert_eq!(Chord::parse("f5").unwrap().key, Some(Key::F(5)));
        for bad in ["", "ctrl", "a+b", "f13", "ctrl+nope"] {
            assert!(Chord::parse(bad).is_err(), "{bad}");
        }
    }
}
