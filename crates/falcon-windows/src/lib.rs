//! The native Windows runtime. Everything here is a plain Win32, WinRT or UI
//! Automation call; decisions about what may happen live in `falcon-core`.
#![cfg(windows)]

mod capture;
pub mod credentials;
mod desktop;
mod input;
mod launch;
mod monitor;
mod uia;
mod windows_list;

pub use capture::{Screenshot, capture_display, capture_region};
pub use desktop::{WindowsDesktop, elements};
pub use monitor::InputMonitor;
pub use windows_list::{displays, list_windows, set_dpi_aware};
