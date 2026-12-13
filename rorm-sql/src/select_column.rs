use std::fmt::Write;

use crate::aggregation::SelectAggregator;
use crate::DBImpl;

/**
Representation of a single expression to select.
 */
#[derive(Debug, Clone)]
pub enum SelectExpr {
    /// A column, optionally wrapped in an aggregation function
    Column(SelectColumn),
    /// `COUNT(*)` i.e. the number of rows
    CountAll {
        /// Optional alias to set for the expression
        select_alias: Option<String>,
    },
}

/**
Representation of a select identifier.

This is due to the presence of join expressions and some reserved keywords in postgres.
 */
#[derive(Debug, Clone)]
pub struct SelectColumn {
    /// Optional name of the table
    pub table_name: Option<String>,
    /// Name of the column
    pub column_name: String,
    /// Optional alias to set for the column
    pub select_alias: Option<String>,
    /// Optional aggregation function
    pub aggregation: Option<SelectAggregator>,
}

impl From<SelectColumn> for SelectExpr {
    fn from(value: SelectColumn) -> Self {
        Self::Column(value)
    }
}

impl SelectExpr {
    pub(crate) fn build(&self, db_impl: DBImpl, s: &mut String) {
        match (db_impl, self) {
            #[cfg(feature = "sqlite")]
            (DBImpl::SQLite, SelectExpr::Column(d)) => {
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

                if let Some(table_name) = &d.table_name {
                    write!(s, "\"{table_name}\".").unwrap();
                }

                write!(s, "\"{}\"", d.column_name).unwrap();

                if d.aggregation.is_some() {
                    write!(s, ")").unwrap();
                }

                if let Some(alias) = &d.select_alias {
                    write!(s, " AS {alias}").unwrap();
                }
            }
            #[cfg(feature = "sqlite")]
            (DBImpl::SQLite, SelectExpr::CountAll { select_alias }) => {
                write!(s, "COUNT(*)").unwrap();

                if let Some(alias) = select_alias {
                    write!(s, " AS {alias}").unwrap();
                }
            }
            #[cfg(feature = "postgres")]
            (DBImpl::Postgres, SelectExpr::Column(d)) => {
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
                if let Some(table_name) = &d.table_name {
                    write!(s, "\"{table_name}\".").unwrap();
                }

                write!(s, "\"{}\"", d.column_name).unwrap();

                if d.aggregation.is_some() {
                    write!(s, ")").unwrap();
                }

                if let Some(alias) = &d.select_alias {
                    write!(s, " AS {alias}").unwrap();
                }
            }
            #[cfg(feature = "postgres")]
            (DBImpl::Postgres, SelectExpr::CountAll { select_alias }) => {
                write!(s, "COUNT(*)").unwrap();

                if let Some(alias) = select_alias {
                    write!(s, " AS {alias}").unwrap();
                }
            }
        }
    }
}
