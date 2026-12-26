//! The protocol catalog: its record types, the loader with the build layer, and validation.
//!
//! The TOML files under `catalog/` are the single source of truth for the protocol (R-PROTO-4).
//! [`load()`] reads the base layer and the layer of one client build, [`validate()`] reports what is
//! wrong or still open in the result.

pub mod diff;
#[path = "gen/mod.rs"]
pub mod generate;
pub mod ident;
mod kind;
mod layer;
pub mod legacy;
pub mod load;
pub mod matrix;
pub mod model;
pub mod refusal;
pub mod schema;
pub mod validate;

pub use load::{LoadError, load};
pub use model::Catalog;
pub use validate::{Severity, ValidationError, validate};
