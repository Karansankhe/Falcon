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
}
