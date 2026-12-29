use crate::aggregation::SelectAggregator;
use crate::builder::BuildSql;
use crate::builder::SqlBuilder;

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

impl BuildSql for SelectExpr {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        match self {
            SelectExpr::Column(d) => {
                if let Some(aggregation) = d.aggregation {
                    builder.push_str(match aggregation {
                        SelectAggregator::Avg => "AVG(",
                        SelectAggregator::Count => "COUNT(",
                        SelectAggregator::Sum => "SUM(",
                        SelectAggregator::Max => "MAX(",
                        SelectAggregator::Min => "MIN(",
                    });
                }

                if let Some(table_name) = &d.table_name {
                    builder.push_fmt(format_args!("\"{table_name}\"."));
                }
                builder.push_fmt(format_args!("\"{}\"", d.column_name));

                if d.aggregation.is_some() {
                    builder.push_str(")");
                }

                if let Some(alias) = &d.select_alias {
                    builder.push_fmt(format_args!(" AS {alias}"));
                }
            }
            SelectExpr::CountAll { select_alias } => {
                builder.push_str("COUNT(*)");
                if let Some(alias) = select_alias {
                    builder.push_fmt(format_args!(" AS {alias}"));
                }
            }
        }
    }
}
