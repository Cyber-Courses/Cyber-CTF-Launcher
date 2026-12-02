//! The player's account: Cyber Auth sign-in, CyberBackend API calls, and the agent that
//! links this launcher to the website (presence, launch claims, co-location probe).

pub mod agent;
pub mod api;
pub mod api_operation;
pub mod auth;
pub mod colocation;
mod context;

pub(crate) use context::Context;
