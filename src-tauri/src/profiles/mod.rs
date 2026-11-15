//! Per-game profiles: the stored document ([`store`]), executable matching
//! ([`matching`]) and the Windows process watcher ([`watcher`]).

pub mod matching;
pub mod store;
pub mod watcher;
