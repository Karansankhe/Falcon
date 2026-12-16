use falcon_agent::memory::History;
use falcon_agent::{Step, parse_step};

#[test]
fn replies_are_parsed_and_unknown_actions_refused() {
    assert_eq!(
        parse_step("```json\n{\"action\":\"type\",\"text\":\"a}b\"}\n```"),
        Ok(Step::Type { text: "a}b".into() })
    );
    assert!(parse_step("{\"action\":\"shell\",\"cmd\":\"dir\"}").is_err());
    assert!(parse_step("I will click").is_err());
}

#[test]
fn history_can_be_kept_and_deleted() {
    let folder = std::env::temp_dir().join(format!("falcon-history-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let history = History::new(&folder);
    history.add("one", "done", 30).unwrap();
    history.add("two", "done", 30).unwrap();
    history.delete(0).unwrap();
    assert_eq!(history.list().len(), 1);
    history.add("three", "done", 0).unwrap();
    assert!(history.list().is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}
