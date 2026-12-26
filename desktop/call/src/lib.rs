//! Masaüstü arama motoru (ADR-027). Pencereden bağımsızdır; kararlar `mimir_crypto::call` içindedir.

pub mod desk;
pub mod engine;
pub mod fanout;
pub mod frame;
pub mod hub;
mod link;
pub mod local;
pub mod media;
mod route;
pub mod server;

pub use desk::Desk;
pub use engine::{Engine, LinkReport, SELF};
pub use hub::{Hub, Kind};
