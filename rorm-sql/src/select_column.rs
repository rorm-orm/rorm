use std::fmt::Write;

use crate::aggregation::SelectAggregator;

/**
Trait representing a column builder.
*/
pub trait SelectColumn {
    /**
    Build the column selector in the provided String.
    */
    fn build(&self, s: &mut String);
}

/**
Representation of a select identifier.

This is due to the presence of join expressions and some reserved keywords in postgres.
 */
#[derive(Debug, Clone, Copy)]
pub struct SelectColumnData<'until_build> {
    /// Optional name of the table
    pub table_name: Option<&'until_build str>,
    /// Name of the column
    pub column_name: &'until_build str,
    /// Optional alias to set for the column
    pub select_alias: Option<&'until_build str>,
    /// Optional aggregation function
    pub aggregation: Option<SelectAggregator>,
}

/**
Representation of a single expression to select.
 */
#[derive(Debug, Clone, Copy)]
pub enum SelectExpr<'until_build> {
    /// A column, optionally wrapped in an aggregation function
    Column(SelectColumnData<'until_build>),
    /// `COUNT(*)` i.e. the number of rows
    CountAll {
        /// Optional alias to set for the expression
        select_alias: Option<&'until_build str>,
    },
}

impl<'until_build> From<SelectColumnData<'until_build>> for SelectExpr<'until_build> {
    fn from(data: SelectColumnData<'until_build>) -> Self {
        Self::Column(data)
    }
}

/**
Representation of the column selector and implementation of the [SelectColumn] trait.

Should only be constructed via [DBImpl::select_column](crate::DBImpl::select_column)
or [DBImpl::select_expr](crate::DBImpl::select_expr).
 */
#[derive(Clone, Debug)]
pub enum SelectColumnImpl<'until_build> {
    /// SQLite representation of a column selector expression.
    #[cfg(feature = "sqlite")]
    SQLite(SelectExpr<'until_build>),
    /// Postgres representation of a column selector expression.
    #[cfg(feature = "postgres")]
    Postgres(SelectExpr<'until_build>),
}

impl SelectColumn for SelectColumnImpl<'_> {
    fn build(&self, s: &mut String) {
        match self {
            #[cfg(feature = "sqlite")]
            SelectColumnImpl::SQLite(SelectExpr::Column(d)) => {
                if let Some(aggregation) = d.aggregation {
                    match aggregation {
                        SelectAggregator::Avg => write!(s, "AVG("),
                        SelectAggregator::Count => write!(s, "COUNT("),
                        SelectAggregator::Sum => write!(s, "SUM("),
                        SelectAggregator::Max => write!(s, "MAX("),
                        SelectAggregator::Min => write!(s, "MIN("),
                    }
                    .unwrap();
                }

                if let Some(table_name) = d.table_name {
                    write!(s, "\"{table_name}\".").unwrap();
                }

                write!(s, "\"{}\"", d.column_name).unwrap();

                if d.aggregation.is_some() {
                    write!(s, ")").unwrap();
                }

                if let Some(alias) = d.select_alias {
                    write!(s, " AS {alias}").unwrap();
                }
            }
            #[cfg(feature = "sqlite")]
            SelectColumnImpl::SQLite(SelectExpr::CountAll { select_alias }) => {
                write!(s, "COUNT(*)").unwrap();

                if let Some(alias) = select_alias {
                    write!(s, " AS {alias}").unwrap();
                }
            }
            #[cfg(feature = "postgres")]
            SelectColumnImpl::Postgres(SelectExpr::Column(d)) => {
                if let Some(aggregation) = d.aggregation {
                    match aggregation {
                        SelectAggregator::Avg => write!(s, "AVG("),
                        SelectAggregator::Count => write!(s, "COUNT("),
                        SelectAggregator::Sum => write!(s, "SUM("),
                        SelectAggregator::Max => write!(s, "MAX("),
                        SelectAggregator::Min => write!(s, "MIN("),
                    }
                    .unwrap();
                }
                if let Some(table_name) = d.table_name {
                    write!(s, "\"{table_name}\".").unwrap();
                }

                write!(s, "\"{}\"", d.column_name).unwrap();

                if d.aggregation.is_some() {
                    write!(s, ")").unwrap();
                }

                if let Some(alias) = d.select_alias {
                    write!(s, " AS {alias}").unwrap();
                }
            }
            #[cfg(feature = "postgres")]
            SelectColumnImpl::Postgres(SelectExpr::CountAll { select_alias }) => {
                write!(s, "COUNT(*)").unwrap();

                if let Some(alias) = select_alias {
                    write!(s, " AS {alias}").unwrap();
                }
            }
        }
    }
}
