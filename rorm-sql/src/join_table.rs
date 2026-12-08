use std::borrow::Cow;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Write;

use crate::conditional::BuildCondition;
use crate::conditional::Condition;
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
Tables joined to the target table of an UPDATE or DELETE statement
together with the target table's primary key

Set by [`Delete::join_tables`](crate::delete::Delete::join_tables)
and [`Update::join_tables`](crate::update::Update::join_tables).
*/
#[derive(Copy, Clone, Debug)]
pub(crate) struct Joins<'until_build, 'post_query> {
    /// Name of the target table's primary key column, only rendered in the self-join form
    pub(crate) primary_key: &'until_build str,

    /// Tables to join, never empty
    pub(crate) tables: &'until_build [JoinTableImpl<'until_build, 'post_query>],
}

impl<'until_build, 'post_query> Joins<'until_build, 'post_query> {
    /// Bundles `tables` with `primary_key`, unless there are no `tables`
    pub(crate) fn new(
        primary_key: &'until_build str,
        tables: &'until_build [JoinTableImpl<'until_build, 'post_query>],
    ) -> Option<Self> {
        (!tables.is_empty()).then_some(Self {
            primary_key,
            tables,
        })
    }
}

/**
The target table of an UPDATE or DELETE statement together with the tables it joins

It decides which form the joins are rendered in:
- **Comma form**, if every join is a [`JoinType::Join`]:
  the join tables are listed comma-separated and all join conditions (in join order)
  followed by the statement's condition go into WHERE as one conjunction.
- **Self-join form**, if at least one join is of another type:
  the target table is aliased (see [`target_alias`]),
  a copy of it under its plain name is the first entry of the table list,
  followed by the joins rendered like in [`Select`](crate::select::Select),
  and the copy is correlated to the target by primary key.

In both forms, the join conditions and the statement's condition reference the target table
by its plain name, like in [`Select`](crate::select::Select).
*/
pub(crate) struct JoinedTarget<'until_build, 'post_query> {
    table_name: &'until_build str,
    joins: Option<Joins<'until_build, 'post_query>>,

    /// Alias of the target table, `Some` iff the self-join form is used
    alias: Option<String>,
}

impl<'until_build, 'post_query> JoinedTarget<'until_build, 'post_query> {
    /**
    **Parameter**:
    - `table_name`: Name of the target table
    - `joins`: Tables to join, if any
    */
    pub(crate) fn new(
        table_name: &'until_build str,
        joins: Option<Joins<'until_build, 'post_query>>,
    ) -> Self {
        let alias = joins
            .filter(|joins| {
                joins
                    .tables
                    .iter()
                    .any(|join| !matches!(join.data().join_type, JoinType::Join))
            })
            .map(|joins| target_alias(table_name, joins.tables));
        Self {
            table_name,
            joins,
            alias,
        }
    }

    /// Are there any tables to join?
    pub(crate) fn has_joins(&self) -> bool {
        self.joins.is_some()
    }

    /**
    Writes the target table as it follows `DELETE FROM` or `UPDATE`

    The output is `"<table>"` or, in the self-join form, `"<table>" AS "<alias>"`.
    */
    pub(crate) fn write_target(&self, s: &mut String) {
        write!(s, "\"{}\"", self.table_name).unwrap();
        if let Some(alias) = &self.alias {
            write!(s, " AS \"{alias}\"").unwrap();
        }
    }

    /**
    Writes the table list and the WHERE clause

    The output is `<table list> WHERE <condition>`.
    The caller writes everything around it, i.e. the keyword introducing the table list
    (`DELETE … USING` or `UPDATE … SET … FROM`)
    or the wrapping `EXISTS (SELECT 1 FROM …)` for SQLite's DELETE.

    - Comma form: `"<j1>" AS <a1>, "<j2>" AS <a2> WHERE (<jc1> AND <jc2> AND (<where_clause>))`
    - Self-join form: `"<t>" <type1> "<j1>" AS <a1> ON <jc1> … WHERE "<alias>"."<pk>" = "<t>"."<pk>" AND (<where_clause>)`

    Bind parameters are pushed onto `lookup` in the order they appear in the text.

    Must only be called if there are [joins](Self::has_joins).

    **Parameter**:
    - `s`: String to write to
    - `dialect`: Dialect to build the conditions for
    - `where_clause`: The statement's condition, if any
    - `lookup`: List of values for bind parameter
    */
    pub(crate) fn write_tables_and_where(
        &self,
        s: &mut String,
        dialect: DBImpl,
        where_clause: Option<&Condition<'post_query>>,
        lookup: &mut Vec<Value<'post_query>>,
    ) {
        let Some(joins) = self.joins else {
            unreachable!("Joined statement without any joins");
        };

        let Some(alias) = &self.alias else {
            return write_comma_form(s, dialect, joins.tables, where_clause, lookup);
        };

        write!(s, "\"{}\"", self.table_name).unwrap();
        for join in joins.tables {
            write!(s, " ").unwrap();
            join.build(s, lookup);
        }

        write!(
            s,
            " WHERE \"{alias}\".\"{pk}\" = \"{table}\".\"{pk}\"",
            pk = joins.primary_key,
            table = self.table_name,
        )
        .unwrap();
        write_and_where_clause(s, dialect, where_clause, lookup);
    }
}

/// [`JoinedTarget::write_tables_and_where`] in the comma form
fn write_comma_form<'post_query>(
    s: &mut String,
    dialect: DBImpl,
    joins: &[JoinTableImpl<'_, 'post_query>],
    where_clause: Option<&Condition<'post_query>>,
    lookup: &mut Vec<Value<'post_query>>,
) {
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
    write_and_where_clause(s, dialect, where_clause, lookup);
    write!(s, ")").unwrap();
}

/// Writes ` AND (<where_clause>)`, if there is a `where_clause`
fn write_and_where_clause<'post_query>(
    s: &mut String,
    dialect: DBImpl,
    where_clause: Option<&Condition<'post_query>>,
    lookup: &mut Vec<Value<'post_query>>,
) {
    if let Some(where_clause) = where_clause {
        write!(s, " AND (").unwrap();
        where_clause.build_to_writer(s, dialect, lookup).unwrap();
        write!(s, ")").unwrap();
    }
}

/**
Chooses the target table's alias for the self-join form

It is the first of `__target`, `__target_1`, `__target_2`, …
which collides neither with a join alias nor with the target table's name.
The comparison ignores ASCII case, because the join aliases are rendered unquoted
and Postgres folds unquoted identifiers to lowercase.
*/
fn target_alias(table_name: &str, joins: &[JoinTableImpl<'_, '_>]) -> String {
    let is_taken = |candidate: &str| {
        candidate.eq_ignore_ascii_case(table_name)
            || joins
                .iter()
                .any(|join| candidate.eq_ignore_ascii_case(join.data().join_alias))
    };

    let mut alias = String::from("__target");
    let mut suffix = 0;
    while is_taken(&alias) {
        suffix += 1;
        alias = format!("__target_{suffix}");
    }
    alias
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
