use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Write;

use crate::expr::BuildCondition;
use crate::expr::Expr;
use crate::expr::ExprLeaf;
use crate::value::Value;
use crate::DBImpl;

/**
Data of a JOIN expression.
*/
#[derive(Debug, Clone)]
pub struct Join<ExprLeaf> {
    /// Type of the join operation
    pub join_type: JoinType,
    /// Name of the join table
    pub table: String,
    /// Alias for the join table
    pub alias: String,
    /// Condition to apply the join on
    pub condition: Expr<ExprLeaf>,
}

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
Tables joined to the target table of an UPDATE or DELETE statement
together with the target table's primary key

Set by [`Delete::join_tables`](crate::delete::Delete::join_tables)
and [`Update::join_tables`](crate::update::Update::join_tables).
*/
#[derive(Clone, Debug)]
pub struct Joins<ExprLeaf> {
    /// Name of the target table's primary key column, only rendered in the self-join form
    pub primary_key: String,

    /// Tables to join, never empty
    pub tables: Vec<Join<ExprLeaf>>,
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
pub(crate) struct JoinedTarget<'a, ExprLeaf> {
    table_name: &'a str,
    joins: Option<&'a Joins<ExprLeaf>>,

    /// Alias of the target table, `Some` iff the self-join form is used
    alias: Option<String>,
}

impl<'a, Leaf: ExprLeaf> JoinedTarget<'a, Leaf> {
    /**
    **Parameter**:
    - `table_name`: Name of the target table
    - `joins`: Tables to join, if any
    */
    pub(crate) fn new(table_name: &'a str, joins: Option<&'a Joins<Leaf>>) -> Self {
        let alias = joins
            .as_ref()
            .filter(|joins| {
                joins
                    .tables
                    .iter()
                    .any(|join| !matches!(join.join_type, JoinType::Join))
            })
            .map(|joins| target_alias(&table_name, &joins.tables));
        Self {
            table_name,
            joins,
            alias,
        }
    }

    /// Are there any tables to join?
    pub(crate) fn has_joins(&self) -> bool {
        self.joins.as_ref().is_some_and(|x| !x.tables.is_empty())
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
        where_clause: Option<&'a Expr<Leaf>>,
        lookup: &mut Vec<Value<'a>>,
    ) {
        let Some(joins) = &self.joins else {
            unreachable!("Joined statement without any joins");
        };

        let Some(alias) = &self.alias else {
            return write_comma_form(s, dialect, &joins.tables, where_clause, lookup);
        };

        write!(s, "\"{}\"", self.table_name).unwrap();
        for join in &joins.tables {
            write!(s, " ").unwrap();
            join.build(dialect, s, lookup);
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
fn write_comma_form<'a, Leaf: ExprLeaf>(
    s: &mut String,
    dialect: DBImpl,
    joins: &'a [Join<Leaf>],
    where_clause: Option<&'a Expr<Leaf>>,
    lookup: &mut Vec<Value<'a>>,
) {
    for (index, join) in joins.iter().enumerate() {
        if index > 0 {
            write!(s, ", ").unwrap();
        }
        write!(s, "\"{}\" AS {}", join.table, join.alias).unwrap();
    }

    write!(s, " WHERE (").unwrap();
    for (index, join) in joins.iter().enumerate() {
        if index > 0 {
            write!(s, " AND ").unwrap();
        }
        join.condition.build_to_writer(s, dialect, lookup).unwrap();
    }
    write_and_where_clause(s, dialect, where_clause, lookup);
    write!(s, ")").unwrap();
}

/// Writes ` AND (<where_clause>)`, if there is a `where_clause`
fn write_and_where_clause<'a, Leaf: ExprLeaf>(
    s: &mut String,
    dialect: DBImpl,
    where_clause: Option<&'a Expr<Leaf>>,
    lookup: &mut Vec<Value<'a>>,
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
fn target_alias<Leaf>(table_name: &str, joins: &[Join<Leaf>]) -> String {
    let is_taken = |candidate: &str| {
        candidate.eq_ignore_ascii_case(table_name)
            || joins
                .iter()
                .any(|join| candidate.eq_ignore_ascii_case(&join.alias))
    };

    let mut alias = String::from("__target");
    let mut suffix = 0;
    while is_taken(&alias) {
        suffix += 1;
        alias = format!("__target_{suffix}");
    }
    alias
}

impl<Leaf: ExprLeaf> Join<Leaf> {
    pub(crate) fn build<'a>(
        &'a self,
        db_impl: DBImpl,
        s: &mut String,
        lookup: &mut Vec<Value<'a>>,
    ) {
        write!(
            s,
            "{} \"{}\" AS {} ON {}",
            self.join_type,
            self.table,
            self.alias,
            self.condition.build(db_impl, lookup)
        )
        .unwrap()
    }
}
