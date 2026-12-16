//! The whole loop against a scripted model server and a desktop that cannot
//! focus its window: the model's claim of success must not be accepted.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use falcon_agent::tools::Tools;
use falcon_agent::{Agent, Outcome, Provider};
use falcon_core::audit::Audit;
use falcon_core::{Desktop, Executor, Observe, Policy, StopSignal};
use falcon_protocol::{Action, Element, Rect, WindowInfo, WindowRef};

struct Stuck;

const WINDOW: WindowRef = WindowRef {
    handle: 1,
    pid: 2,
    started: 3,
};

fn info() -> WindowInfo {
    WindowInfo {
        window: WINDOW,
        app: "calc.exe".into(),
        title: "Calculator".into(),
        bounds: Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        },
        minimized: false,
        elevated: false,
    }
}

impl Desktop for Stuck {
    fn window(&mut self, _: WindowRef) -> Option<WindowInfo> {
        Some(info())
    }
    fn window_at(&mut self, _: i32, _: i32) -> Option<WindowRef> {
        None
    }
    fn element_at(&mut self, _: i32, _: i32) -> Option<Element> {
        None
    }
    fn focused_element(&mut self, _: WindowRef) -> Option<Element> {
        None
    }
    fn focus(&mut self, _: WindowRef) -> Result<(), String> {
        Err("no focus".into())
    }
    fn is_foreground(&mut self, _: WindowRef) -> bool {
        false
    }
    fn perform(&mut self, _: &Action, _: &StopSignal) -> Result<(), String> {
        unreachable!("nothing may be sent")
    }
}

impl Observe for Stuck {
    fn windows(&mut self) -> Vec<WindowInfo> {
        vec![info()]
    }
    fn elements(&mut self, _: WindowRef, _: usize) -> Vec<Element> {
        vec![]
    }
    fn screenshot(&mut self, _: Rect) -> Option<Vec<u8>> {
        None
    }
}

/// An OpenAI-style server that answers each request with the next reply.
fn model(replies: &'static [&'static str], seen: Arc<Mutex<Vec<String>>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for (stream, reply) in listener.incoming().zip(replies) {
            let mut stream = stream.unwrap();
            let (mut data, mut buffer) = (Vec::new(), [0; 4096]);
            loop {
                let n = stream.read(&mut buffer).unwrap();
                data.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&data);
                let done = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    head.to_lowercase()
                        .split("content-length: ")
                        .nth(1)
                        .and_then(|v| v.lines().next())
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .is_none_or(|length| body.len() >= length)
                });
                if done || n == 0 {
                    break;
                }
            }
            seen.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&data).into_owned());
            let body = serde_json::json!({"choices":[{"message":{"content": reply}}]}).to_string();
            let length = body.len();
            write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{body}").unwrap();
        }
    });
    url
}

#[test]
fn done_after_a_failed_action_is_not_success() {
    let url = model(
        &[
            r#"{"action":"focus","window":0}"#,
            r#"{"action":"done","summary":"144"}"#,
            r#"{"action":"done","summary":"144"}"#,
        ],
        Arc::default(),
    );
    let provider = Provider::new("ollama:test", &|v| {
        (v == "FALCON_BASE_URL").then(|| url.clone())
    })
    .unwrap();
    let mut policy = Policy {
        control_enabled: true,
        ..Default::default()
    };
    policy.apps.clear();
    let mut executor = Executor::new(Stuck, policy, StopSignal::default(), Audit::default());
    let outcome = Agent {
        executor: &mut executor,
        provider: &provider,
        tools: &mut Tools::default(),
        screenshots: false,
        only_apps: None,
        max_steps: 6,
        steering: None,
        paused: None,
    }
    .run("multiply", &mut |_| true, &mut |_| {});
    assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
}

#[test]
fn what_the_user_says_stays_in_every_later_prompt() {
    const A: &str = r#"{"action":"wait","ms":0}"#;
    const B: &str = r#"{"action":"wait","ms":1}"#;
    let replies: &'static [&'static str] = &[A, B, A, B, A, B, A, B, A, B, A, B, A, B, A, B];
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let url = model(replies, seen.clone());
    let provider = Provider::new("ollama:test", &|v| {
        (v == "FALCON_BASE_URL").then(|| url.clone())
    })
    .unwrap();
    let (sender, messages) = std::sync::mpsc::channel();
    sender.send("use seven instead".to_string()).unwrap();
    let mut executor = Executor::new(
        Stuck,
        Policy::default(),
        StopSignal::default(),
        Audit::default(),
    );
    Agent {
        executor: &mut executor,
        provider: &provider,
        tools: &mut Tools::default(),
        screenshots: false,
        only_apps: None,
        max_steps: replies.len(),
        steering: Some(&messages),
        paused: None,
    }
    .run("multiply", &mut |_| true, &mut |_| {});
    let prompts = seen.lock().unwrap();
    assert_eq!(prompts.len(), replies.len());
    assert!(
        prompts
            .last()
            .unwrap()
            .contains("Later instructions from the user")
    );
    assert!(prompts.last().unwrap().contains("- use seven instead"));
}

#[test]
fn done_right_after_a_new_instruction_is_refused_then_labelled() {
    const DONE: &str = r#"{"action":"done","summary":"12"}"#;
    let url = model(&[DONE, DONE, DONE], Arc::default());
    let provider = Provider::new("ollama:test", &|v| {
        (v == "FALCON_BASE_URL").then(|| url.clone())
    })
    .unwrap();
    let (sender, messages) = std::sync::mpsc::channel();
    sender
        .send("add seven and five instead".to_string())
        .unwrap();
    let mut executor = Executor::new(
        Stuck,
        Policy::default(),
        StopSignal::default(),
        Audit::default(),
    );
    let outcome = Agent {
        executor: &mut executor,
        provider: &provider,
        tools: &mut Tools::default(),
        screenshots: false,
        only_apps: None,
        max_steps: 6,
        steering: Some(&messages),
        paused: None,
    }
    .run("multiply", &mut |_| true, &mut |_| {});
    assert_eq!(
        outcome,
        Outcome::Done("12 (reported without doing any new step)".into())
    );
}
