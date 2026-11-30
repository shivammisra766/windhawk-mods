//! System services (owned by the SYSTEM builder). The UI builder only calls this API.
//! Signatures here are the contract (BUILD.md, "Interface"). Bodies may change; signatures change only via the parent.
#![allow(dead_code)]

pub mod apps;
pub mod handoff;
pub mod hook;
pub mod life;
pub mod mirror;
pub mod paths;
pub mod phone;
pub mod pins;
mod util;
