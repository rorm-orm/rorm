//! This module holds the CRUD interface.
//!
//! rorm's crud is entirely based on the builder pattern.
//! This means for every crud query ([INSERT](insert), [SELECT](query), [UPDATE](update), [DELETE](delete)) there exists a builder struct
//! whose methods allow you to set the various parameters.
//!
//! To begin a builder use their associated functions [`insert`], [`query`], [`update`] and [`delete`].
pub mod builder;
pub mod decoder;
pub mod delete;
pub mod insert;
pub mod query;
pub mod selector;
pub mod update;

use rorm_db::database::JoinTable;
use rorm_db::database::Joins;

use crate::internal::field::SingleColumnField;
use crate::model::Model;

/// Bundles the tables joined by a [`delete`]'s or [`update`]'s condition with `M`'s primary key
///
/// Returns `None` if there are no tables to join.
fn condition_joins<'a, M: Model>(tables: &'a [JoinTable<'a, 'a>]) -> Option<Joins<'a>> {
    (!tables.is_empty()).then(|| Joins {
        primary_key: M::Primary::EFFECTIVE_NAME.as_str(),
        tables,
    })
}
