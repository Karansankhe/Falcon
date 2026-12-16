//! The agent engine: any model, one structured action per turn, every action
//! through `falcon_core::Executor`.

mod agent;
pub mod memory;
pub mod provider;
pub mod tools;

pub use agent::{Agent, Event, Outcome, Step, parse_step};
pub use provider::Provider;
