//! This module provides primitives used by the various builder.

use crate::expr::Expr;
use crate::sealed;

/// Marker for a generic parameter storing an optional [`T`]
pub trait BuilderMarker<T = Self>: Send {
    sealed!(trait);

    #[doc(hidden)]
    fn into_opt(self) -> Option<T>;
}

impl<T> BuilderMarker<T> for () {
    sealed!(impl);

    fn into_opt(self) -> Option<T> {
        None
    }
}

impl<'a> BuilderMarker for Expr<'a> {
    sealed!(impl);

    fn into_opt(self) -> Option<Self> {
        Some(self)
    }
}

impl<'a> BuilderMarker for u64 {
    sealed!(impl);

    fn into_opt(self) -> Option<Self> {
        Some(self)
    }
}
