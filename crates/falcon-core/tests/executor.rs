use falcon_core::audit::Audit;
use falcon_core::{AppRule, Desktop, ExecError, Executor, Policy, StopSignal};
use falcon_protocol::{Action, Button, Element, Rect, WindowInfo, WindowRef};

const WINDOW: WindowRef = WindowRef {
    handle: 1,
    pid: 2,
    started: 3,
};
const OTHER: WindowRef = WindowRef {
    handle: 9,
    pid: 9,
    started: 9,
};

struct Fake {
    app: &'static str,
    elevated: bool,
    element: Option<Element>,
    at_point: WindowRef,
    foreground: bool,
    performed: Vec<&'static str>,
}

impl Desktop for Fake {
    fn window(&mut self, window: WindowRef) -> Option<WindowInfo> {
        (window == WINDOW).then(|| WindowInfo {
            window,
            app: self.app.into(),
            title: "t".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            minimized: false,
            elevated: self.elevated,
        })
    }
    fn window_at(&mut self, _: i32, _: i32) -> Option<WindowRef> {
        Some(self.at_point)
    }
    fn element_at(&mut self, _: i32, _: i32) -> Option<Element> {
        self.element.clone()
    }
    fn focused_element(&mut self, _: WindowRef) -> Option<Element> {
        self.element.clone()
    }
    fn focus(&mut self, _: WindowRef) -> Result<(), String> {
        Ok(())
    }
    fn is_foreground(&mut self, _: WindowRef) -> bool {
        self.foreground
    }
    fn perform(&mut self, action: &Action, _: &StopSignal) -> Result<(), String> {
        self.performed.push(action.kind());
        Ok(())
    }
}

fn element(name: &str) -> Element {
    Element {
        role: "button".into(),
        name: name.into(),
        enabled: true,
        ..Default::default()
    }
}

fn executor(rule: AppRule) -> Executor<Fake> {
    let fake = Fake {
        app: "notepad.exe",
        elevated: false,
        element: Some(element("Body")),
        at_point: WINDOW,
        foreground: true,
        performed: vec![],
    };
    let mut policy = Policy {
        control_enabled: true,
        ..Default::default()
    };
    policy.apps.insert("notepad.exe".into(), rule);
    Executor::new(fake, policy, StopSignal::default(), Audit::default())
}

fn click() -> Action {
    Action::Click {
        window: WINDOW,
        x: 5,
        y: 5,
        button: Button::Left,
        count: 1,
    }
}
fn typing(text: &str) -> Action {
    Action::TypeText {
        window: WINDOW,
        text: text.into(),
    }
}
fn press(keys: &str) -> Action {
    Action::KeyPress {
        window: WINDOW,
        keys: keys.into(),
    }
}
/// Runs and reports how many times the user was asked.
fn run(e: &mut Executor<Fake>, a: &Action, answer: bool) -> (Result<(), ExecError>, usize) {
    let mut asked = 0;
    let result = e.execute(a, &mut |_| {
        asked += 1;
        answer
    });
    (result, asked)
}

#[test]
fn allowed_app_acts_without_asking_and_unlisted_app_asks() {
    let mut e = executor(AppRule::Allow);
    assert_eq!(run(&mut e, &click(), false), (Ok(()), 0));
    let mut e = executor(AppRule::Ask);
    assert_eq!(run(&mut e, &click(), false), (Err(ExecError::Rejected), 1));
    assert!(e.desktop.performed.is_empty());
}

#[test]
fn consequential_actions_ask_even_in_an_allowed_app() {
    let mut e = executor(AppRule::Allow);
    for action in [
        press("enter"),
        press("shift+delete"),
        press("alt+f4"),
        typing("hi\n"),
    ] {
        assert_eq!(
            run(&mut e, &action, false),
            (Err(ExecError::Rejected), 1),
            "{action:?}"
        );
    }
    e.desktop.element = Some(element("Send now"));
    assert_eq!(run(&mut e, &click(), false).1, 1);
    e.desktop.element = None;
    assert_eq!(run(&mut e, &click(), false).1, 1);
    assert!(e.desktop.performed.is_empty());
}

#[test]
fn hard_denials_never_ask() {
    let mut e = executor(AppRule::Allow);
    let denied = |e: &mut Executor<Fake>, a: Action| {
        let (result, asked) = run(e, &a, true);
        assert!(
            matches!(result, Err(ExecError::Denied(_))),
            "{a:?}: {result:?}"
        );
        assert_eq!(asked, 0);
    };
    denied(&mut e, press("win+r"));
    e.desktop.element = Some(Element {
        password: true,
        ..element("Password")
    });
    denied(&mut e, typing("secret"));
    e.desktop.element = Some(element("Body"));
    e.desktop.elevated = true;
    denied(&mut e, click());
    e.desktop.elevated = false;
    for app in [
        "powershell.exe",
        "windowsterminal.exe",
        "falcon-desktop.exe",
    ] {
        e.desktop.app = app;
        denied(&mut e, typing("dir"));
    }
    e.desktop.app = "notepad.exe";
    e.policy.control_enabled = false;
    denied(&mut e, click());
    assert!(e.desktop.performed.is_empty());
}

#[test]
fn nothing_is_sent_when_the_screen_changed() {
    let mut e = executor(AppRule::Allow);
    e.desktop.at_point = OTHER;
    assert!(matches!(
        run(&mut e, &click(), true).0,
        Err(ExecError::Changed(_))
    ));
    e.desktop.at_point = WINDOW;
    e.desktop.foreground = false;
    assert!(matches!(
        run(&mut e, &typing("a"), true).0,
        Err(ExecError::Changed(_))
    ));
    let gone = Action::TypeText {
        window: OTHER,
        text: "a".into(),
    };
    assert!(matches!(
        run(&mut e, &gone, true).0,
        Err(ExecError::Changed(_))
    ));
    assert!(e.desktop.performed.is_empty());
}

#[test]
fn stop_during_the_prompt_cancels_the_action() {
    let mut e = executor(AppRule::Ask);
    let stop = e.stop.clone();
    let result = e.execute(&click(), &mut |_| {
        stop.stop();
        true
    });
    assert_eq!(result, Err(ExecError::Stopped));
    assert!(e.desktop.performed.is_empty());
}

#[test]
fn the_audit_log_never_holds_typed_text() {
    let mut e = executor(AppRule::Allow);
    run(&mut e, &typing("hunter2"), true).0.unwrap();
    assert_eq!(e.audit.entries[0].detail, "7 characters");
    assert!(
        !serde_json::to_string(&e.audit.entries)
            .unwrap()
            .contains("hunter2")
    );
}
