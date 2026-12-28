//! This module provides primitives used by the various builder.

use crate::expr::Expr;
use crate::sealed;

/// Marker for the generic parameter storing an optional [`Condition`]
pub trait ConditionMarker<'a>: Send {
    sealed!(trait);

    /// Calls [`Condition::build`] if `Self: Condition`
    /// or returns `None` if `Self = ()`
    fn into_opt(self) -> Option<Expr<'a>>;
}

impl<'a> ConditionMarker<'a> for () {
    sealed!(impl);

    fn into_opt(self) -> Option<Expr<'a>> {
        None
    }
}

impl<'a> ConditionMarker<'a> for Expr<'a> {
    sealed!(impl);

    fn into_opt(self) -> Option<Expr<'a>> {
        Some(self)
    }
}
