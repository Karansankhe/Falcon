//! The OS seam. `falcon-windows` implements it; tests use a fake.

use falcon_protocol::{Action, Element, WindowInfo, WindowRef};

use crate::StopSignal;

pub trait Desktop {
    /// Current information for exactly this process instance, or None.
    fn window(&mut self, window: WindowRef) -> Option<WindowInfo>;
    /// The top-level window that a click at this point would reach.
    fn window_at(&mut self, x: i32, y: i32) -> Option<WindowRef>;
    fn element_at(&mut self, x: i32, y: i32) -> Option<Element>;
    fn focused_element(&mut self, window: WindowRef) -> Option<Element>;
    /// Bring the window to the front. Must fail if it did not get there.
    fn focus(&mut self, window: WindowRef) -> Result<(), String>;
    fn is_foreground(&mut self, window: WindowRef) -> bool;
    /// Send the input for an action. Must check `stop` between events and
    /// release anything it holds before returning.
    fn perform(&mut self, action: &Action, stop: &StopSignal) -> Result<(), String>;
}

/// Read-only view of the desktop, used by the agent to decide what to do.
pub trait Observe {
    /// Top-level windows, front to back.
    fn windows(&mut self) -> Vec<WindowInfo>;
    fn elements(&mut self, window: WindowRef, limit: usize) -> Vec<Element>;
    /// A PNG of this screen region, or None if it cannot be captured.
    fn screenshot(&mut self, region: falcon_protocol::Rect) -> Option<Vec<u8>>;
}
