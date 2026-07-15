//! LumenShell — Light through the geometry.
//!
//! An AI-human shell built to interconnect systems: structured data, living
//! awareness, memory, recipes, and governed access to desktop/network/host.

pub mod act;
pub mod adaptive;
pub mod agents;
pub mod api_cmd;
pub mod commands;
pub mod conductor;
pub mod config;
pub mod constitution;
pub mod context;
pub mod cortex_mem;
pub mod daily;
pub mod error;
pub mod forge_bridge;
pub mod forge_cmd;
pub mod forge_native;
pub mod flow;
pub mod forge_stream;
pub mod governance;
pub mod install;
pub mod jobs;
pub mod keystore;
pub mod learning;
pub mod living;
pub mod loops;
pub mod memory;
pub mod mind;
pub mod mind_anim;
pub mod nexus;
pub mod nl;
pub mod parse_input;
pub mod perci_bridge;
pub mod permissions;
pub mod pipeline;
pub mod plugins;
pub mod power;
pub mod procedural;
pub mod prompt;
pub mod protocol;
pub mod providers;
pub mod quest;
pub mod recipe;
pub mod repl;
pub mod resolve;
pub mod rna;
pub mod runtime_caps;
pub mod selfmod;
pub mod serve;
pub mod shell;
pub mod snapshot;
pub mod syscmd;
pub mod theme;
pub mod tty;
pub mod util;
pub mod value;
pub mod watcher;

pub use error::{LumenError, LumenResult};
pub use shell::ShellSession;
