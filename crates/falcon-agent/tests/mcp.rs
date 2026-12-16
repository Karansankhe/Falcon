//! Needs Node on PATH.
use std::time::{Duration, Instant};

use falcon_agent::tools::{ServerConfig, ToolConfig, Tools};
use falcon_core::StopSignal;
use serde_json::json;

#[test]
fn mcp_tools_are_listed_and_ask_before_running() {
    let server = ServerConfig {
        name: "demo".into(),
        command: "node".into(),
        args: vec![concat!(env!("CARGO_MANIFEST_DIR"), "/tests/echo-mcp.mjs").into()],
        allow: vec![],
    };
    let (mut tools, errors) = Tools::start(ToolConfig {
        mcp: vec![server],
        delegate: vec![],
    });
    assert!(errors.is_empty(), "{errors:?}");
    assert!(tools.describe().contains("demo.echo"));

    let args = json!({ "text": "hi" });
    assert!(tools.call("demo.echo", &args, &mut |_| false).is_err());
    assert!(
        tools
            .call("demo.echo", &args, &mut |_| true)
            .unwrap()
            .contains("echo: hi")
    );
    assert!(tools.call("demo.shell", &args, &mut |_| true).is_err());
    assert!(
        tools
            .delegate("x", &mut |_| true, &StopSignal::default())
            .is_err()
    );
}

#[test]
fn stopping_ends_a_delegation_that_is_still_running() {
    let (mut tools, _) = Tools::start(ToolConfig {
        mcp: vec![],
        delegate: ["node", "-e", "setTimeout(() => {}, 60000)"]
            .map(String::from)
            .to_vec(),
    });
    let stop = StopSignal::default();
    let presser = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        presser.stop();
    });
    let started = Instant::now();
    let result = tools.delegate("x", &mut |_| true, &stop);
    assert_eq!(result, Err("stopped".into()));
    assert!(started.elapsed() < Duration::from_secs(10));
}
