use std::borrow::Cow;
use std::fmt::{Display, Formatter, Write};

use crate::conditional::{BuildCondition, Condition};
use crate::value::Value;
use crate::DBImpl;

/**
Definition of all available Join types
*/
#[derive(Copy, Clone, Debug)]
pub enum JoinType {
    /// Normal join operation.
    ///
    /// Equivalent to INNER JOIN
    Join,
    /// Cartesian product of the tables
    CrossJoin,
    /// Given:
    /// T1 LEFT JOIN T2 ON ..
    ///
    /// First, an inner join is performed.
    /// Then, for each row in T1 that does not satisfy the join condition with any row in T2,
    /// a joined row is added with null values in columns of T2.
    LeftJoin,
    /// Given:
    /// T1 RIGHT JOIN T2 ON ..
    ///
    /// First, an inner join is performed.
    /// Then, for each row in T2 that does not satisfy the join condition with any row in T1,
    /// a joined row is added with null values in columns of T1.
    RightJoin,
    /// Given:
    /// T1 FULL JOIN T2 ON ..
    ///
    /// First, an inner join is performed.
    /// Then, for each row in T2 that does not satisfy the join condition with any row in T1,
    /// a joined row is added with null values in columns of T1.
    /// Also, for each row in T1 that does not satisfy the join condition with any row in T2,
    /// a joined row is added with null values in columns of T2.
    FullJoin,
}

impl Display for JoinType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            JoinType::Join => write!(f, "JOIN"),
            JoinType::CrossJoin => write!(f, "CROSS JOIN"),
            JoinType::LeftJoin => write!(f, "LEFT JOIN"),
            JoinType::RightJoin => write!(f, "RIGHT JOIN"),
            JoinType::FullJoin => write!(f, "FULL JOIN"),
        }
    }
}

/**
Trait representing a join table builder.
 */
pub trait JoinTable<'post_query> {
    /**
    Method to build a join table expression.

    **Parameter**:
    - `s`: Mutable reference to String to write to.
    - `lookup`: List of values for bind parameter.
    */
    fn build(&self, s: &mut String, lookup: &mut Vec<Value<'post_query>>);
}

/**
Data of a JOIN expression.
*/
#[derive(Debug, Clone)]
pub struct JoinTableData<'until_build, 'post_query> {
    /// Type of the join operation
    pub join_type: JoinType,
    /// Name of the join table
    pub table_name: &'until_build str,
    /// Alias for the join table
    pub join_alias: &'until_build str,
    /// Condition to apply the join on
    pub join_condition: Cow<'until_build, Condition<'post_query>>,
}

/**
Representation of the JOIN expression

Should only be constructed via [DBImpl::join_table].
*/
#[derive(Debug, Clone)]
pub enum JoinTableImpl<'until_build, 'post_query> {
    /**
    SQLite representation of a JOIN expression.
     */
    #[cfg(feature = "sqlite")]
    SQLite(JoinTableData<'until_build, 'post_query>),
    /**
    Postgres representation of a JOIN expression.
     */
    #[cfg(feature = "postgres")]
    Postgres(JoinTableData<'until_build, 'post_query>),
}

impl<'until_build, 'post_query> JoinTableImpl<'until_build, 'post_query> {
    /// Accesses the dialect independent data
    fn data(&self) -> &JoinTableData<'until_build, 'post_query> {
        match self {
            #[cfg(feature = "sqlite")]
            JoinTableImpl::SQLite(d) => d,
            #[cfg(feature = "postgres")]
            JoinTableImpl::Postgres(d) => d,
        }
    }
}

/**
Writes the table list and the WHERE clause of an UPDATE or DELETE statement with joins.

The output is `<table list> WHERE <conjunction>`.
The caller writes everything around it, i.e. the keyword introducing the table list
(`DELETE … USING` or `UPDATE … SET … FROM`)
or the wrapping `EXISTS (SELECT 1 FROM …)` for SQLite's DELETE.

The join conditions and the `where_clause` reference the target table by its plain name,
like in [`Select`](crate::select::Select).

Currently, only joins of type [`JoinType::Join`] are supported.
They are rendered in the "comma form":
the tables are listed comma-separated and all join conditions (in join order)
followed by the `where_clause` go into WHERE as one conjunction:
`"<j1>" AS <a1>, "<j2>" AS <a2> WHERE (<jc1> AND <jc2> AND (<where_clause>))`

Bind parameters are pushed onto `lookup` in the order they appear in the text.

**Parameter**:
- `s`: String to write to
- `dialect`: Dialect to build the conditions for
- `joins`: Join tables, must not be empty
- `where_clause`: The statement's condition, if any
- `lookup`: List of values for bind parameter
*/
pub(crate) fn build_joined_tables_and_where<'post_query>(
    s: &mut String,
    dialect: DBImpl,
    joins: &[JoinTableImpl<'_, 'post_query>],
    where_clause: Option<&Condition<'post_query>>,
    lookup: &mut Vec<Value<'post_query>>,
) {
    debug_assert!(!joins.is_empty(), "Joined statement without any joins");

    if let Some(join) = joins
        .iter()
        .map(JoinTableImpl::data)
        .find(|join| !matches!(join.join_type, JoinType::Join))
    {
        unimplemented!(
            "{} in an UPDATE or DELETE statement requires the self-join form which is not implemented yet",
            join.join_type
        );
    }

    for (index, join) in joins.iter().map(JoinTableImpl::data).enumerate() {
        if index > 0 {
            write!(s, ", ").unwrap();
        }
        write!(s, "\"{}\" AS {}", join.table_name, join.join_alias).unwrap();
    }

    write!(s, " WHERE (").unwrap();
    for (index, join) in joins.iter().map(JoinTableImpl::data).enumerate() {
        if index > 0 {
            write!(s, " AND ").unwrap();
        }
        join.join_condition
            .build_to_writer(s, dialect, lookup)
            .unwrap();
    }
    if let Some(where_clause) = where_clause {
        write!(s, " AND (").unwrap();
        where_clause.build_to_writer(s, dialect, lookup).unwrap();
        write!(s, ")").unwrap();
    }
    write!(s, ")").unwrap();
}

impl<'post_query> JoinTable<'post_query> for JoinTableImpl<'_, 'post_query> {
    fn build(&self, s: &mut String, lookup: &mut Vec<Value<'post_query>>) {
        match self {
            #[cfg(feature = "sqlite")]
            JoinTableImpl::SQLite(d) => write!(
                s,
                "{} \"{}\" AS {} ON {}",
                d.join_type,
                d.table_name,
                d.join_alias,
                d.join_condition.build(DBImpl::SQLite, lookup)
            )
            .unwrap(),
            #[cfg(feature = "postgres")]
            JoinTableImpl::Postgres(d) => write!(
                s,
                "{} \"{}\" AS {} ON {}",
                d.join_type,
                d.table_name,
                d.join_alias,
                d.join_condition.build(DBImpl::Postgres, lookup)
            )
            .unwrap(),
        }
    }
}
