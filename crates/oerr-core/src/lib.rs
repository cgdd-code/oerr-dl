//! oerr-core: Domainmodell und reine Logik (Episoden-Parser, Dateinamen, Filter) ohne IO.

pub mod availability;
pub mod dedupe;
pub mod episode;
pub mod filename;
pub mod filter;
pub mod model;
pub mod sort;
pub mod youth;

pub use model::*;
