//! The only path from a requested action to the desktop.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use falcon_protocol::{Action, Element};

use crate::audit::{Audit, Entry};
use crate::desktop::Desktop;
use crate::policy::{Context, Decision, Policy};

/// Shared between the executor, the input hooks and the UI. Once set it stays
/// set until the user resets it.
#[derive(Debug, Clone, Default)]
pub struct StopSignal(Arc<AtomicBool>);

impl StopSignal {
    pub fn stop(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn reset(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecError {
    Stopped,
    Denied(String),
    Rejected,
    /// The screen is no longer what was approved.
    Changed(String),
    Failed(String),
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExecError::Stopped => write!(f, "stopped by the user"),
            ExecError::Denied(r) => write!(f, "denied: {r}"),
            ExecError::Rejected => write!(f, "rejected by the user"),
            ExecError::Changed(r) => write!(f, "screen changed: {r}"),
            ExecError::Failed(r) => write!(f, "failed: {r}"),
        }
    }
}

impl std::error::Error for ExecError {}

pub struct Executor<D: Desktop> {
    pub desktop: D,
    pub policy: Policy,
    pub stop: StopSignal,
    pub audit: Audit,
}

impl<D: Desktop> Executor<D> {
    pub fn new(desktop: D, policy: Policy, stop: StopSignal, audit: Audit) -> Self {
        Executor {
            desktop,
            policy,
            stop,
            audit,
        }
    }

    /// Check, ask if needed, then act. `approve` receives a plain sentence.
    pub fn execute(
        &mut self,
        action: &Action,
        approve: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), ExecError> {
        let app = action
            .window()
            .and_then(|w| self.desktop.window(w))
            .map(|w| w.app)
            .unwrap_or_default();
        let result = self.run(action, approve);
        let outcome = match &result {
            Ok(()) => "done".to_string(),
            Err(e) => e.to_string(),
        };
        // A broken log must not hide what happened to the action.
        if let Err(e) = self.audit.record(Entry::new(action, &app, outcome)) {
            eprintln!("audit log: {e}");
        }
        result
    }

    fn run(
        &mut self,
        action: &Action,
        approve: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), ExecError> {
        self.check_stop()?;
        let before = self.context(action)?;
        match self.policy.decide(action, &before) {
            Decision::Deny(reason) => return Err(ExecError::Denied(reason)),
            Decision::Ask(reason) => {
                if !approve(&reason) {
                    return Err(ExecError::Rejected);
                }
            }
            Decision::Allow => {}
        }
        self.check_stop()?;

        // The approval prompt took focus and time passed, so look again.
        if let Some(window) = action.window() {
            self.desktop.focus(window).map_err(ExecError::Failed)?;
        }
        let after = self.context(action)?;
        if let Decision::Deny(reason) = self.policy.decide(action, &after) {
            return Err(ExecError::Denied(reason));
        }
        // Focusing can legitimately move keyboard focus, but a click must
        // land on the very control the decision was made about.
        if matches!(action, Action::Click { .. })
            && identity(&before.element) != identity(&after.element)
        {
            return Err(ExecError::Changed(
                "a different control is at that point".into(),
            ));
        }
        if let Some(window) = action.window() {
            if !self.desktop.is_foreground(window) {
                return Err(ExecError::Changed(
                    "the target window is not in front".into(),
                ));
            }
            if let Action::Click { x, y, .. } | Action::Scroll { x, y, .. } = action
                && self.desktop.window_at(*x, *y) != Some(window)
            {
                return Err(ExecError::Changed(
                    "that point is outside the target window".into(),
                ));
            }
        }
        self.check_stop()?;
        if matches!(action, Action::FocusWindow { .. }) {
            return Ok(());
        }
        self.desktop.perform(action, &self.stop).map_err(|e| {
            if self.stop.is_stopped() {
                ExecError::Stopped
            } else {
                ExecError::Failed(e)
            }
        })
    }

    fn check_stop(&self) -> Result<(), ExecError> {
        if self.stop.is_stopped() {
            Err(ExecError::Stopped)
        } else {
            Ok(())
        }
    }

    fn context(&mut self, action: &Action) -> Result<Context, ExecError> {
        let Some(target) = action.window() else {
            return Ok(Context::default());
        };
        let window = self
            .desktop
            .window(target)
            .ok_or_else(|| ExecError::Changed("the target window is gone".into()))?;
        let element = match action {
            Action::Click { x, y, .. } => self.desktop.element_at(*x, *y),
            Action::TypeText { .. } | Action::KeyPress { .. } => {
                self.desktop.focused_element(target)
            }
            _ => None,
        };
        Ok(Context {
            window: Some(window),
            element,
        })
    }
}

fn identity(element: &Option<Element>) -> Option<(&str, &str)> {
    element.as_ref().map(|e| (e.role.as_str(), e.name.as_str()))
}
