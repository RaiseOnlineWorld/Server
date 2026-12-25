//! The skill matrix (user decision K224; Phase 4 Task 38a): one row per skill of `content.magic`, with
//! who has it, what the server does with it, how far that is, and what its description says.
//!
//! - [`source`] reads the names, the texts and the users of the skills from the imported content;
//! - `ro_game::audit` says what the engine does with each skill: nothing here knows an effect;
//! - [`claims`] compares the description with the engine's numbers and parts;
//! - [`settings`] reads the committed files of `data/skill-matrix/`: the zones that are open, the
//!   source and the owner of each kind of effect, and what people verified and played;
//! - [`model`] joins them into rows with a state, [`render`] writes the pages of `docs/protocol/`.
//!
//! The states are those of the protocol matrix, in this order ([`model::State`]): none, stub,
//! implemented, tested, verified. The test `matrix` (heavy category) builds the matrix from the build
//! snapshot and fails while a committed page differs; `RO_SKILL_MATRIX=write` writes the pages instead
//! (`docs/tools/skill-matrix.md`).

pub mod claims;
pub mod model;
pub mod render;
pub mod settings;
pub mod source;

/// Why the matrix could not be built.
#[derive(Debug, thiserror::Error)]
pub enum MatrixError {
    /// The database.
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    /// A committed file of `data/skill-matrix/` or a page.
    #[error("{path}: {message}")]
    File {
        /// The file.
        path: String,
        /// What is wrong.
        message: String,
    },
    /// The test sources.
    #[error(transparent)]
    Evidence(#[from] ro_codegen::matrix::EvidenceError),
    /// The committed files do not fit the skills: every problem, one per line.
    #[error("{}", .0.join("\n"))]
    Problems(Vec<String>),
}
