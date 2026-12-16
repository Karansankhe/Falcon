//! OS-independent safety: key parsing, the permission policy, the executor
//! every action goes through, and the audit log.

pub mod audit;
pub mod desktop;
pub mod executor;
pub mod keys;
pub mod policy;

pub use desktop::{Desktop, Observe};
pub use executor::{ExecError, Executor, StopSignal};
pub use policy::{AppRule, Decision, Policy};
