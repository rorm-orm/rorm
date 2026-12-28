//! Flat generic-less representation of a condition tree
//!
//! This representation is used inside the [`QueryContext`]
//! to store a generic [`Condition`](crate::conditions::Condition) using a concrete type
//! before handing it over to `rorm-sql`.
//!
//! There has to be a representation in between because `rorm-sql` doesn't take ownership
//! and the `Condition` [`Column`](crate::conditions::Column) requires generating join aliases (owned strings)
//! after the use constructed his condition tree.

use crate::conditions::collections::CollectionOperator;
use crate::conditions::BinaryOperator;
use crate::conditions::TernaryOperator;
use crate::conditions::UnaryOperator;
use crate::fields::utils::column_name::ColumnName;
use crate::internal::relation_path::PathId;

#[derive(Copy, Clone, Debug)]
#[allow(unused)]
pub(crate) enum FlatCondition {
    StartCollection(CollectionOperator),
    EndCollection,
    UnaryCondition(UnaryOperator),
    BinaryCondition(BinaryOperator),
    TernaryCondition(TernaryOperator),
    Value(usize),
    Column(PathId, &'static ColumnName),
}
