//! Generate rent receipts (*quittances de loyer*) as PDF files.
//!
//! The crate is split into these layers:
//! - [`settings`] holds the lessor details and file locations,
//! - [`store`] persists settings, tenants and issued receipts in SQLite,
//! - [`money`] represents amounts as exact cents,
//! - [`receipt`] holds the data model and French formatting helpers,
//! - [`issue`] merges settings, a tenant profile and overrides into a receipt,
//! - [`api`] serves the REST API over the same store,
//! - [`render`] turns a [`receipt::Receipt`] into PDF bytes through a
//!   pluggable [`render::Renderer`].
//!
//! The Typst template and its fonts are embedded in the binary, so rendering
//! does not need any external tooling.

#![forbid(unsafe_code)]

pub mod api;
pub mod error;
pub mod issue;
pub mod money;
pub mod receipt;
pub mod render;
pub mod settings;
pub mod store;
