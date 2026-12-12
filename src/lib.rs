//! Core of d2assist: reads the Diablo II: Resurrected game tables and saves and
//! turns them into inventory dumps and the game reference.
//!
//! The core works on bytes only (no filesystem access), so it runs both in the
//! CLI and in the browser (WebAssembly).

pub mod casc;
pub mod describe;
pub mod dump;
pub mod files;
pub mod icons;
pub mod names;
pub mod reference;
pub mod saves;
pub mod tables;

pub use files::GameFiles;
