//! rustmark — a Rust port of [site-to-md](https://github.com/dylanfeltus/site-to-md)
//! by Dylan Feltus (Stratus Labs), used under the MIT license.
//!
//! Make any website AI-agent-readable: generates `/llms.txt`, `/llms-ctx.txt`
//! and clean markdown for every page.
pub mod cli;
pub mod crawl;
pub mod diagnostics;
pub mod extract;
pub mod generate;
pub mod glob;
mod index;
pub mod markdown;
pub mod serve;
pub mod types;

pub use crawl::ForeignSitemapError;
pub use diagnostics::{Diagnostic, Diagnostics};
pub use index::agent_ready;
pub use types::{AgentReadyConfig, GenerateResult, PageResult};

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;
