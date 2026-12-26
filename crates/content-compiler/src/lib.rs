//! Native content compiler: the plain-text corpus to the Cast Iron content library.

mod access;
pub mod attached;
pub mod backlinks;
pub mod book_slots;
pub mod corpus_build;
pub mod corpus_coverage;
mod creature_rows;
mod family_rows;
mod favored_options;
pub mod feat_rows;
mod forms;
pub mod gzip;
mod habitats;
mod hazard_rows;
pub mod legacy_sections;
pub mod lists;
pub mod pipeline;
mod price_rows;
mod race_facts;
mod rule_lists;
use cast_iron_corpus::printed_rows;
pub mod publish;
pub mod published;
pub mod reachability;
pub mod relations;
mod stat_terms;
pub mod text;
