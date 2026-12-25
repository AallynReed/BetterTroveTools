//! Better Trove Tools capture service. It records every packet of Trove's own
//! connections as sent and received, holds them for 48 hours and uploads them.
//! Reading them is the server's job.

pub mod packet;
pub mod spool;
pub mod upload;
#[cfg(windows)]
pub mod win;

pub const VERSION: &str = env!("BTT_VERSION");
