//! `notepad-features` — owned by **Astra 3** (`A3-01` .. `A3-09`).
//! Depends ONLY on `notepad-contracts` (reads documents exclusively via `DocumentSnapshotReader`
//! and produces `EditBatch` / decorations / diagnostics).

pub use notepad_contracts as contracts;
mod localization;
mod search;
pub use localization::CatalogLocalization;
pub use search::FeatureSearchEngine;
mod lines;
mod syntax;
pub use syntax::FeatureSyntaxEngine;
mod proofing;
pub use proofing::WindowsProofing;
mod writing;
pub use writing::{AiProvider, WritingTools};
mod markdown;
pub use markdown::{FeatureMarkdown, MarkdownEdit};
