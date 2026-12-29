use crate::executor::FetchAll;
use crate::executor::FetchGeneric;
use crate::executor::FetchOne;
use crate::executor::FetchOptional;
use crate::executor::FetchStream;

/// Defines how [`query`](crate::database::query) returns its resulting rows.
///
/// This trait is implemented on the following structs:
///
/// - [`FetchOptional`] retrieves an optional row
/// - [`FetchOne`] retrieves a single row
/// - [`FetchStream`] retrieves many rows in a stream
/// - [`FetchAll`] retrieves many rows in a vector
pub trait QueryType<'exe>: From<FetchGeneric<'exe>> {
    #[doc(hidden)]
    type Limit;

    #[doc(hidden)]
    fn get_limit(input: Self::Limit) -> Option<u64>;
}

impl<'exe> QueryType<'exe> for FetchStream<'exe> {
    type Limit = Option<u64>;

    fn get_limit(limit: Option<u64>) -> Option<u64> {
        limit
    }
}

impl<'exe> QueryType<'exe> for FetchAll<'exe> {
    type Limit = Option<u64>;

    fn get_limit(limit: Option<u64>) -> Option<u64> {
        limit
    }
}

impl<'exe> QueryType<'exe> for FetchOptional<'exe> {
    type Limit = ();

    fn get_limit(_limit: ()) -> Option<u64> {
        Some(1)
    }
}

impl<'exe> QueryType<'exe> for FetchOne<'exe> {
    type Limit = ();

    fn get_limit(_limit: ()) -> Option<u64> {
        Some(1)
    }
}
