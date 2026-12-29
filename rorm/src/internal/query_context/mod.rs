//! The query context holds some of a query's data which rorm-db borrows.

use std::collections::HashMap;
use std::fmt;
use std::fmt::Write;
use std::mem;
use std::ops::Deref;
use std::ops::DerefMut;

use rorm_db::sql::join_table::JoinType;
use rorm_db::sql::select::Ordering;
use rorm_db::sql::select_column::SelectColumn;
use rorm_db::sql::select_column::SelectExpr;
use tracing::trace;
use tracing::trace_span;
use tracing::Span;

use crate::conditions::Value;
use crate::crud::selector::AggregatedColumn;
use crate::expr::Expr;
use crate::expr::Join;
use crate::fields::proxy::FieldProxyImpl;
use crate::fields::traits::Array;
use crate::fields::traits::FieldType;
use crate::fields::utils::column_name::ColumnName;
use crate::internal::field::Field;
use crate::internal::query_context::flat_conditions::FlatCondition;
use crate::internal::relation_path::Path;
use crate::internal::relation_path::PathField;
use crate::internal::relation_path::PathId;
use crate::Model;

pub mod flat_conditions;

/// Context for creating queries.
///
/// Since rorm-db borrows all of its parameters, there has to be someone who own it.
/// This struct owns all the implicit data required to query something i.e. join and alias information.
pub struct QueryContext<'v> {
    span: Span,
    base_path: Option<PathId>,
    join_aliases: HashMap<PathId, String>,
    selects: Vec<Select>,
    joins: Vec<QueryContextJoin>,
    order_bys: Vec<OrderBy>,
    conditions: Vec<FlatCondition>,
    values: Vec<Value<'v>>,
}
impl Default for QueryContext<'_> {
    fn default() -> Self {
        Self {
            span: Span::none(),
            base_path: Default::default(),
            join_aliases: Default::default(),
            selects: Default::default(),
            joins: Default::default(),
            order_bys: Default::default(),
            conditions: Default::default(),
            values: Default::default(),
        }
    }
}
impl<'v> QueryContext<'v> {
    /// Create an empty context
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a field to select returning its index
    ///
    /// This method will select all columns of a **multi-column field**
    /// and return the index of the first column.
    /// The columns will be continuous and in the order defined by the field type.
    /// (I.e. [`Field::EFFECTIVE_NAMES`] which is computed from [`FieldType::GetNames`](crate::fields::traits::FieldType::GetNames))
    pub fn select_field<F: Field, P: Path>(&mut self) -> usize {
        let path_id = P::add_to_context(self);
        let index = self.selects.len();

        self.span.in_scope(|| {
            for column_name in F::EFFECTIVE_NAMES {
                self.selects.push(Select::Column {
                    table_name: path_id,
                    column_name,
                    aggregation: None,
                });

                trace!(
                    table_name = self.join_aliases.get(&path_id),
                    column_name = &*column_name,
                    index,
                    "QueryContext::select_field"
                )
            }
        });

        index
    }

    /// Add a field to aggregate returning its index and alias
    pub fn select_aggregation<I, R>(&mut self, column: AggregatedColumn<I, R>) -> usize
    where
        I: FieldProxyImpl<Field: Field<Type: FieldType<Columns = Array<1>>>>,
    {
        let path_id = I::Path::add_to_context(self);
        let [column_name] = I::Field::EFFECTIVE_NAMES;
        let index = self.selects.len();

        self.selects.push(Select::Column {
            table_name: path_id,
            column_name,
            aggregation: Some(column.sql),
        });

        self.span.in_scope(|| {
            trace!(
                table_name = self.join_aliases.get(&path_id),
                column_name = column_name.as_str(),
                index,
                aggregation = ?column.sql,
                "QueryContext::select_aggregation"
            )
        });

        index
    }

    /// Adds a `COUNT(*)` to select returning its index
    pub fn select_count_all(&mut self) -> usize {
        let index = self.selects.len();

        self.selects.push(Select::CountAll);

        self.span
            .in_scope(|| trace!(index, "QueryContext::select_count_all"));

        index
    }

    /// Add a field to order by
    ///
    /// # Multi-Column Fields
    /// This will order by all columns in the order of their declaration.
    pub fn order_by_field<F: Field, P: Path>(&mut self, ordering: Ordering) {
        let path_id = P::add_to_context(self);

        self.span.in_scope(|| {
            for column_name in F::EFFECTIVE_NAMES {
                self.order_bys.push(OrderBy {
                    column_name,
                    table_name: path_id,
                    ordering,
                });

                trace!(
                    table_name = self.join_aliases.get(&path_id),
                    column_name = &*column_name,
                    "QueryContext::select_field"
                )
            }
        });
    }

    /// Create a vector borrowing the joins in rorm_db's format which can be passed to it as slice.
    pub fn take_joins(&mut self) -> Vec<Join<'static>> {
        self.joins
            .drain(..)
            .map(
                |QueryContextJoin {
                     table_name,
                     join_alias,
                     join_condition,
                 }| Join {
                    join_type: JoinType::Join,
                    table: table_name.to_string(),
                    alias: self.join_aliases.get(&join_alias).unwrap().clone(),
                    condition: join_condition.assume_prepared(),
                },
            )
            .collect()
    }

    /// Create a vector borrowing the selects in rorm_db's format which can be passed to it as slice.
    pub fn get_selects(&self) -> Vec<SelectExpr> {
        self.selects
            .iter()
            .map(|select| match select {
                Select::Column {
                    table_name,
                    column_name,
                    aggregation,
                } => SelectExpr::Column(SelectColumn {
                    table_name: Some(self.join_aliases.get(table_name).unwrap().clone()),
                    column_name: column_name.to_string(),
                    select_alias: None,
                    aggregation: *aggregation,
                }),
                Select::CountAll => SelectExpr::CountAll { select_alias: None },
            })
            .collect()
    }

    /// Create a vector borrowing the order bys in rorm_db's format which can be passed to it as slice.
    pub fn get_order_bys(&self) -> Vec<rorm_db::sql::select::OrderBy> {
        self.order_bys
            .iter()
            .map(|order_by| rorm_db::sql::select::OrderBy {
                ordering: order_by.ordering,
                table: Some(self.join_aliases.get(&order_by.table_name).unwrap().clone()),
                column: order_by.column_name.to_string(),
            })
            .collect()
    }

    /// Create a vector borrowing the selects only by their `column_name` to be used in `INSERT RETURNING`.
    ///
    /// This method also checks, if the context would be valid in the first place.
    pub fn get_returning(&self) -> Option<Vec<String>> {
        // Disallow joins
        if !self.joins.is_empty() {
            return None;
        }

        let mut returning = Vec::with_capacity(self.selects.len());
        let mut first_table_name = None;
        for select in &self.selects {
            // Disallow aggregation
            let Select::Column {
                table_name,
                column_name,
                aggregation: None,
            } = select
            else {
                return None;
            };

            // Disallow different tables (theoretically unnecessary?)
            if *first_table_name.get_or_insert(*table_name) != *table_name {
                return None;
            }

            returning.push(column_name.to_string());
        }
        // Disallow empty selects
        first_table_name?;
        Some(returning)
    }

    /// Creates a temporary scope in which every path used will be implicitly appended to a base path `P`.
    ///
    /// The caller is responsible for ensuring those joins to be valid.
    /// Failing to do so can lead to weird and hard to troubleshoot bugs in rorm's internals.
    /// Similarly, the `QueryContext` may not be used until the guard returned by this method is dropped.
    ///
    /// ```
    /// # use rorm::fields::proxy::{FieldProxy, FieldProxyImpl};
    /// # use rorm::internal::query_context::QueryContext;
    /// # use rorm::internal::relation_path::{PathId, Path};
    /// # use rorm::prelude::*;
    /// # #[derive(Model)]
    /// # struct Group {
    /// #     #[rorm(id)]
    /// #     id: i64,
    /// #     name: String,
    /// # }
    /// # #[derive(Model)]
    /// # struct User {
    /// #     #[rorm(id)]
    /// #     id: i64,
    /// #     group: ForeignModel<Group>,
    /// # }
    /// # #[derive(Model)]
    /// # struct Comment {
    /// #     #[rorm(id)]
    /// #     id: i64,
    /// #     user: ForeignModel<User>,
    /// # }
    /// use rorm::crud::selector::Selector;
    ///
    /// let mut ctx = QueryContext::new();
    /// Comment.user.group.id.select(&mut ctx);
    /// {
    ///     let mut ctx = ctx.with_base_path::<(__Comment_user, Comment)>();
    ///     User.group.name.select(&mut *ctx);
    /// }
    /// use rorm::db::sql::select_column::SelectExpr;
    ///
    /// let selects = ctx.get_selects();
    /// let SelectExpr::Column(first) = &selects[0] else { unreachable!() };
    /// let SelectExpr::Column(second) = &selects[1] else { unreachable!() };
    /// assert_eq!(&first.table_name, &second.table_name);
    /// ```
    pub fn with_base_path<'ctx, P: Path>(&'ctx mut self) -> WithBasePath<'ctx, 'v> {
        let new_base_path = P::add_to_context(self);

        let new_span = self.span.in_scope(|| {
            trace!(
                table_name = self.join_aliases.get(&new_base_path),
                "QueryContext::with_base_path"
            );
            trace_span!(
                "QueryContext::with_base_path",
                table_name = self.join_aliases.get(&new_base_path),
            )
        });

        #[allow(clippy::mem_replace_option_with_some)]
        WithBasePath {
            prev_span: mem::replace(&mut self.span, new_span),
            prev_base_path: mem::replace(&mut self.base_path, Some(new_base_path)),
            ctx: self,
        }
    }
}
/// Guard like wrapper for `QueryContext` returned by [`QueryContext::with_base_path`]
pub struct WithBasePath<'ctx, 'v> {
    prev_span: Span,
    prev_base_path: Option<PathId>,

    ctx: &'ctx mut QueryContext<'v>,
}
impl Drop for WithBasePath<'_, '_> {
    fn drop(&mut self) {
        mem::swap(&mut self.ctx.span, &mut self.prev_span);
        mem::swap(&mut self.ctx.base_path, &mut self.prev_base_path);
    }
}
impl<'v> Deref for WithBasePath<'_, 'v> {
    type Target = QueryContext<'v>;

    fn deref(&self) -> &Self::Target {
        &*self.ctx
    }
}
impl DerefMut for WithBasePath<'_, '_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut *self.ctx
    }
}

impl QueryContext<'_> {
    /// **Use [`Path::add_to_context`], this method is its impl detail!**
    ///
    /// Add the origin model to the builder
    pub(crate) fn add_origin_path<M: Model>(&mut self) -> PathId {
        let path_id = M::id(self.base_path);
        if self.base_path.is_none() {
            self.join_aliases
                .entry(path_id)
                .or_insert_with(|| M::TABLE.to_string());
        }
        path_id
    }

    /// **Use [`Path::add_to_context`], this method is its impl detail!**
    ///
    /// Recursively add a relation path to the builder
    ///
    /// The generic parameters are the parameters defining the outer most [PathStep].
    pub(crate) fn add_relation_path<F, P>(&mut self) -> PathId
    where
        F: PathField,
        P: Path<Current = <F::ParentField as Field>::Model>,
    {
        let path_id = <P::Step<F>>::id(self.base_path);
        if !self.join_aliases.contains_key(&path_id) {
            let parent_id = P::add_to_context(self);
            let alias = format!("{}", NumberAsAZ(self.join_aliases.len()));
            self.join_aliases.insert(path_id, alias.clone());
            self.joins.push({
                QueryContextJoin {
                    table_name: <<F as PathField>::ChildField as Field>::Model::TABLE,
                    join_alias: path_id.clone(),
                    join_condition: Expr::equals(
                        Expr::prepared_column(&<F as PathField>::ChildField::NAME, alias),
                        Expr::prepared_column(
                            &<F as PathField>::ParentField::NAME,
                            self.join_aliases.get(&parent_id).unwrap().clone(),
                        ),
                    ),
                }
            });
        }
        path_id
    }

    pub(crate) fn get_join_alias(&self, path_id: &PathId) -> String {
        self.join_aliases.get(path_id).unwrap().clone()
    }
}

#[derive(Debug, Clone)]
enum Select {
    Column {
        table_name: PathId,
        column_name: ColumnName,
        aggregation: Option<rorm_db::sql::aggregation::SelectAggregator>,
    },
    CountAll,
}

struct QueryContextJoin {
    table_name: &'static str,
    join_alias: PathId,
    join_condition: Expr<'static>,
}

#[derive(Debug, Clone)]
struct OrderBy {
    column_name: ColumnName,
    table_name: PathId,
    ordering: Ordering,
}

/// Adapter to display a number using the alphabet as digits
struct NumberAsAZ(usize);
impl fmt::Display for NumberAsAZ {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const LEN: usize = 26;
        static ALPHABET: [char; LEN] = [
            'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q',
            'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z',
        ];
        let mut x = self.0;
        match x {
            0..LEN => f.write_char(ALPHABET[x]),
            _ => {
                while x >= LEN {
                    f.write_char(ALPHABET[x % LEN])?;
                    x /= LEN;
                    x -= 1;
                }
                f.write_char(ALPHABET[x])
            }
        }
    }
}

#[cfg(test)]
mod test {
    use super::NumberAsAZ;

    #[test]
    fn test_number_as_az() {
        assert_eq!(NumberAsAZ(0).to_string(), "a");
        assert_eq!(NumberAsAZ(25).to_string(), "z");
        assert_eq!(NumberAsAZ(26).to_string(), "aa");
        assert_eq!(NumberAsAZ(27).to_string(), "ba");
        assert_eq!(NumberAsAZ(51).to_string(), "za");
        assert_eq!(NumberAsAZ(52).to_string(), "ab");
    }
}
