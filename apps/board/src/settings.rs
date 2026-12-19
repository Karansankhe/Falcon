//! What the user can change in the board, and the file that keeps it: `board.json` in the
//! alineo config folder (`~/.config/alineo`, or `XDG_CONFIG_HOME`). The token is in that file in
//! plain text, so the file is private to the user (mode 0600 on Unix).

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// Where alineod listens when nothing else says so.
pub const DEFAULT_URL: &str = "http://127.0.0.1:4600";

/// The alineo config folder, if the home folder is known.
pub fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("alineo"))
}

/// Where the board keeps its settings.
pub fn path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("board.json"))
}

/// The settings the user saved. `None` means "not chosen".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub daemon_url: Option<String>,
    pub token: Option<String>,
    /// The name of the agent spec the New-run screen starts with.
    pub default_spec: Option<String>,
    pub minimap: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            daemon_url: None,
            token: None,
            default_spec: None,
            minimap: true,
        }
    }
}

/// `Some(text)` when the text has something other than spaces in it.
fn filled(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

impl Settings {
    /// Reads the file. A missing file gives the defaults. A file that is not valid gives an
    /// error, so the board does not write over it without telling the user.
    pub fn load_from(path: &Path) -> Result<Settings, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Settings::default());
            }
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        };
        let value: Value = serde_json::from_str(&text)
            .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
        let text_of = |key: &str| filled(value.get(key).and_then(Value::as_str));
        Ok(Settings {
            daemon_url: text_of("daemonUrl"),
            token: text_of("token"),
            default_spec: text_of("defaultSpec"),
            minimap: value
                .get("minimap")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        })
    }

    /// Writes the file. It writes a private copy first and then renames it, so a crash cannot
    /// leave half a file.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let mut map = Map::new();
        for (key, value) in [
            ("daemonUrl", &self.daemon_url),
            ("token", &self.token),
            ("defaultSpec", &self.default_spec),
        ] {
            if let Some(value) = value {
                map.insert(key.to_owned(), json!(value));
            }
        }
        map.insert("minimap".to_owned(), json!(self.minimap));
        let text = serde_json::to_string_pretty(&Value::Object(map))
            .map_err(|error| format!("cannot write settings: {error}"))?;
        let fail = |error: std::io::Error| format!("cannot save {}: {error}", path.display());
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(fail)?;
        }
        let temporary = path.with_extension("json.tmp");
        write_private(&temporary, text.as_bytes()).map_err(fail)?;
        std::fs::rename(&temporary, path).map_err(fail)
    }

    /// Reads from the standard place.
    pub fn load() -> Result<Settings, String> {
        match path() {
            Some(path) => Settings::load_from(&path),
            None => Ok(Settings::default()),
        }
    }

    /// Writes to the standard place.
    pub fn save(&self) -> Result<(), String> {
        let path = path().ok_or("cannot save: the home folder is not known")?;
        self.save_to(&path)
    }
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

/// Where a value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The user saved it in the board.
    Saved,
    /// An environment variable gave it.
    Environment,
    Default,
}

/// The address and token the board uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub url: String,
    pub url_source: Source,
    pub token: Option<String>,
    pub token_source: Source,
}

/// What the board connects to: a saved value wins over an environment variable, because the
/// user chose it in the board. The environment wins over the default.
pub fn resolve(saved: &Settings, env_url: Option<String>, env_token: Option<String>) -> Endpoint {
    let (url, url_source) = match (&saved.daemon_url, filled(env_url.as_deref())) {
        (Some(url), _) => (url.clone(), Source::Saved),
        (None, Some(url)) => (url, Source::Environment),
        (None, None) => (DEFAULT_URL.to_owned(), Source::Default),
    };
    let (token, token_source) = match (&saved.token, filled(env_token.as_deref())) {
        (Some(token), _) => (Some(token.clone()), Source::Saved),
        (None, Some(token)) => (Some(token), Source::Environment),
        (None, None) => (None, Source::Default),
    };
    Endpoint {
        url,
        url_source,
        token,
        token_source,
    }
}

/// A web address the board can use, or the reason it cannot.
pub fn check_url(text: &str) -> Result<String, String> {
    let url = text.trim().trim_end_matches('/');
    if url.is_empty() {
        return Err("Enter the address of alineod.".to_owned());
    }
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .ok_or("The address must start with http:// or https://.")?;
    if rest.is_empty() || rest.starts_with('/') || url.contains(char::is_whitespace) {
        return Err("This is not a valid address.".to_owned());
    }
    Ok(url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "falcon-board-settings-{}-{name}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let path = folder("missing").join("board.json");
        assert_eq!(Settings::load_from(&path), Ok(Settings::default()));
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let path = folder("round").join("board.json");
        let settings = Settings {
            daemon_url: Some("http://10.0.0.2:4600".to_owned()),
            token: Some("secret".to_owned()),
            default_spec: Some("lead".to_owned()),
            minimap: false,
        };
        settings.save_to(&path).expect("save");
        assert_eq!(Settings::load_from(&path), Ok(settings));
    }

    #[test]
    fn empty_values_are_not_saved_as_choices() {
        let path = folder("empty").join("board.json");
        std::fs::write(&path, r#"{"daemonUrl":"  ","token":""}"#).expect("write");
        let settings = Settings::load_from(&path).expect("load");
        assert_eq!(settings.daemon_url, None);
        assert_eq!(settings.token, None);
        assert!(settings.minimap);
    }

    #[test]
    fn a_broken_file_is_an_error_and_is_not_overwritten_by_load() {
        let path = folder("broken").join("board.json");
        std::fs::write(&path, "{nope").expect("write");
        let error = Settings::load_from(&path).expect_err("broken");
        assert!(error.contains("not valid JSON"), "{error}");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "{nope");
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let path = folder("mode").join("board.json");
        Settings::default().save_to(&path).expect("save");
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_saved_value_wins_over_the_environment_and_the_environment_over_the_default() {
        let saved = Settings {
            daemon_url: Some("http://saved:1".to_owned()),
            ..Settings::default()
        };
        let endpoint = resolve(
            &saved,
            Some("http://env:2".to_owned()),
            Some("tok".to_owned()),
        );
        assert_eq!(endpoint.url, "http://saved:1");
        assert_eq!(endpoint.url_source, Source::Saved);
        assert_eq!(endpoint.token.as_deref(), Some("tok"));
        assert_eq!(endpoint.token_source, Source::Environment);

        let endpoint = resolve(&Settings::default(), None, Some(String::new()));
        assert_eq!(endpoint.url, DEFAULT_URL);
        assert_eq!(endpoint.url_source, Source::Default);
        assert_eq!(endpoint.token, None);
    }

    #[test]
    fn check_url_accepts_web_addresses_and_says_why_it_refuses_the_rest() {
        assert_eq!(
            check_url(" http://127.0.0.1:4600/ "),
            Ok("http://127.0.0.1:4600".to_owned())
        );
        assert_eq!(
            check_url("https://alineo.example"),
            Ok("https://alineo.example".to_owned())
        );
        assert!(check_url("").is_err());
        assert!(check_url("127.0.0.1:4600").is_err());
        assert!(check_url("http://").is_err());
        assert!(check_url("http://a b").is_err());
    }
}
