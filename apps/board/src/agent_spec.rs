//! An agent spec as the settings dialog shows it: the facts a user wants before a run starts,
//! read from the spec file. Values of `env` are never shown, because a spec may hold a literal
//! secret there. A placeholder such as `${NVIDIA_API_KEY}` is safe and is shown as it is.

use std::path::Path;

use serde_json::Value;

/// One step that prepares the sandbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub name: String,
    pub run: String,
    pub folder: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpecView {
    pub title: String,
    pub name: String,
    pub description: String,
    /// Label and value, in the order the dialog shows them.
    pub facts: Vec<(String, String)>,
    /// The `env` names, each with a placeholder or "set".
    pub env: Vec<(String, String)>,
    pub steps: Vec<Step>,
    /// Why the spec cannot be shown, if it cannot.
    pub problem: Option<String>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// `${NAME}` is a placeholder. Anything else may be a secret.
fn env_display(value: &Value) -> String {
    match value.as_str() {
        Some(text) if text.starts_with("${") && text.ends_with('}') => text.to_owned(),
        _ => "set in the spec".to_owned(),
    }
}

impl SpecView {
    /// Reads and parses the spec file.
    pub fn read(path: &Path) -> SpecView {
        match std::fs::read_to_string(path) {
            Ok(json) => SpecView::from_json(&json),
            Err(error) => SpecView::failed(format!("Cannot read {}: {error}", path.display())),
        }
    }

    fn failed(problem: String) -> SpecView {
        SpecView {
            problem: Some(problem),
            ..SpecView::default()
        }
    }

    pub fn from_json(json: &str) -> SpecView {
        let value: Value = match serde_json::from_str(json) {
            Ok(value) => value,
            Err(error) => return SpecView::failed(format!("The spec is not valid JSON: {error}")),
        };
        let name = text(&value, "name").unwrap_or_default();
        let mut facts = Vec::new();
        for (label, key) in [
            ("Harness", "harness"),
            ("Provider", "provider"),
            ("Model", "model"),
        ] {
            if let Some(found) = text(&value, key) {
                facts.push((label.to_owned(), found));
            }
        }
        let packages: Vec<&str> = value
            .get("packages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !packages.is_empty() {
            facts.push(("Packages".to_owned(), packages.join(", ")));
        }
        for (label, key) in [("CPU", "cpu"), ("Memory", "memory")] {
            if let Some(found) = value.get("resources").and_then(|r| text(r, key)) {
                facts.push((label.to_owned(), found));
            }
        }
        let env = value
            .get("env")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(key, value)| (key.clone(), env_display(value)))
            .collect();
        let steps = value
            .get("setup")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|step| Step {
                name: text(step, "name").unwrap_or_default(),
                run: text(step, "run").unwrap_or_default(),
                folder: text(step, "cwd"),
            })
            .collect();
        SpecView {
            title: text(&value, "title").unwrap_or_else(|| name.clone()),
            description: text(&value, "description").unwrap_or_default(),
            name,
            facts,
            env,
            steps,
            problem: None,
        }
    }
}

/// Whether `text` can be saved as a spec: a JSON object with a name. alineod checks the rest
/// when a run starts, with the full schema, and says what is wrong.
pub fn check_json(text: &str) -> Result<(), String> {
    let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if !value.is_object() {
        return Err("A spec is a JSON object: it starts with {.".to_owned());
    }
    match value.get("name").and_then(Value::as_str) {
        Some(name) if !name.trim().is_empty() => Ok(()),
        _ => Err("The spec needs a \"name\" with text in it.".to_owned()),
    }
}

/// Writes `text` over the spec at `path`. The old file stays beside it as `<name>.json.bak`.
/// The new file is written whole and then renamed, so a crash cannot leave half a spec.
pub fn save(path: &Path, text: &str) -> Result<(), String> {
    check_json(text)?;
    let fail = |error: std::io::Error| format!("Cannot save {}: {error}", path.display());
    if path.exists() {
        std::fs::copy(path, path.with_extension("json.bak")).map_err(fail)?;
    }
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text).map_err(fail)?;
    if let Ok(old) = std::fs::metadata(path) {
        std::fs::set_permissions(&temporary, old.permissions()).map_err(fail)?;
    }
    std::fs::rename(&temporary, path).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = r#"{
        "name": "starter-bugfix-agent",
        "title": "Starter Bugfix Agent",
        "description": "Fixes a bug.",
        "harness": "pi",
        "provider": "nvidia",
        "model": "nvidia/nemotron",
        "packages": ["git", "node"],
        "env": {"NVIDIA_API_KEY": "${NVIDIA_API_KEY}", "TOKEN": "ghp_literal"},
        "resources": {"cpu": "1000m", "memory": "2Gi"},
        "setup": [
            {"name": "Clone", "run": "git clone x", "cwd": "/workspace"},
            {"run": "npm ci"}
        ]
    }"#;

    #[test]
    fn it_reads_the_facts_in_a_fixed_order() {
        let view = SpecView::from_json(SPEC);
        assert_eq!(view.title, "Starter Bugfix Agent");
        assert_eq!(view.description, "Fixes a bug.");
        let labels: Vec<&str> = view.facts.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(
            labels,
            ["Harness", "Provider", "Model", "Packages", "CPU", "Memory"]
        );
        assert_eq!(view.facts[3].1, "git, node");
        assert_eq!(view.steps.len(), 2);
        assert_eq!(view.steps[0].folder.as_deref(), Some("/workspace"));
        assert_eq!(view.steps[1].name, "");
    }

    #[test]
    fn it_never_shows_a_literal_env_value() {
        let view = SpecView::from_json(SPEC);
        assert_eq!(
            view.env,
            [
                ("NVIDIA_API_KEY".to_owned(), "${NVIDIA_API_KEY}".to_owned()),
                ("TOKEN".to_owned(), "set in the spec".to_owned()),
            ]
        );
        assert!(!format!("{view:?}").contains("ghp_literal"));
    }

    #[test]
    fn a_spec_with_little_in_it_still_shows() {
        let view = SpecView::from_json(r#"{"name":"tiny"}"#);
        assert_eq!(view.title, "tiny");
        assert!(view.facts.is_empty() && view.steps.is_empty() && view.problem.is_none());
    }

    #[test]
    fn a_broken_or_missing_file_gives_a_problem_and_no_panic() {
        assert!(SpecView::from_json("{nope").problem.is_some());
        let missing = SpecView::read(Path::new("/no/such/spec.json"));
        assert!(missing.problem.is_some_and(|p| p.contains("Cannot read")));
    }
    #[test]
    fn check_json_wants_an_object_with_a_name() {
        assert!(check_json(r#"{"name":"a"}"#).is_ok());
        assert!(check_json("[1]").is_err());
        assert!(check_json(r#"{"harness":"pi"}"#).is_err());
        assert!(check_json(r#"{"name":"  "}"#).is_err());
        let error = check_json("{\n  \"name\": }").expect_err("syntax");
        assert!(error.contains("line 2"), "{error}");
    }

    #[test]
    fn save_keeps_the_old_file_as_a_backup_and_the_permissions() {
        let dir = std::env::temp_dir().join(format!("falcon-board-spec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("a.json");
        std::fs::write(&path, r#"{"name":"old"}"#).expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).expect("mode");
        }
        save(&path, r#"{"name":"new"}"#).expect("save");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            r#"{"name":"new"}"#
        );
        let backup = std::fs::read_to_string(dir.join("a.json.bak")).expect("backup");
        assert_eq!(backup, r#"{"name":"old"}"#);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
            assert_eq!(mode & 0o777, 0o640);
        }
    }

    #[test]
    fn save_refuses_a_spec_that_does_not_pass_the_check_and_leaves_the_file() {
        let dir =
            std::env::temp_dir().join(format!("falcon-board-spec-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("b.json");
        std::fs::write(&path, r#"{"name":"keep"}"#).expect("write");
        assert!(save(&path, "{oops").is_err());
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            r#"{"name":"keep"}"#
        );
        assert!(!dir.join("b.json.bak").exists());
    }
}
