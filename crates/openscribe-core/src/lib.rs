//! OpenScribe's library, independent of any UI: the data model, SQLite storage, step-text
//! generation, SOPs, exports, feedback reports and the capture server the browser extension
//! records into.

pub mod capture;
pub mod describe;
pub mod export;
pub mod feedback;
pub mod model;
pub mod search;
pub mod sop;
pub mod store;
