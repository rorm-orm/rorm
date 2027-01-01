# Changelog

All notable changes to `rorm` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Changes which require you to adjust existing code are marked as **Breaking**.

## [Unreleased]

### Added

- `rorm::expr::Expr`, a single type for all SQL expressions.
  It replaces the `Condition` trait and has methods to combine expressions by hand,
  e.g. `Expr::and`, `Expr::or` and `Expr::not`.
- `Expr` (formerly `Condition`) carries the "origin" table.
  CRUD builder check the `Expr`'s table to match.
- Queries can use `offset` without `limit` when calling `all` or `stream`.
- `rorm::fields::proxy::fake_type`, which lets a custom field type forward a comparison
  to another type's implementation.
- Default implementations for the negated methods of the comparison traits (`field_not_equals`, `field_not_like`,
  `field_not_regexp`, `field_not_in` and `field_not_ilike`).
- `rorm::crud::query::QueryStream`, the return type of `stream`, is public
  and no longer bound to the lifetime of the query's condition.

### Changed

- **Breaking:** Conditions are values of type `Expr` instead of types implementing `Condition`.
  This includes the parameter of `condition` and the return types of all comparison methods, `as_condition`
  and `into_condition`.
  Since there is only one type, conditions don't have to be boxed anymore.

  Before:

  ```rust
  let mut conditions: Vec<Box<dyn Condition<'_>>> = vec![User.name.equals(name).boxed()];
  if let Some(min_age) = min_age {
      conditions.push(User.age.greater_equals(min_age).boxed());
  }
  let condition = DynamicCollection::and(conditions).unwrap();
  ```

  After:

  ```rust
  let mut conditions: Vec<Expr<'_>> = vec![User.name.equals(name)];
  if let Some(min_age) = min_age {
      conditions.push(User.age.greater_equals(min_age));
  }
  let condition = Expr::and(conditions).unwrap();
  ```

- **Breaking:** Moved `Value` to `rorm::value`.
- **Breaking:** Moved `BinaryOperator`, `TernaryOperator` and `UnaryOperator`
  from `rorm::conditions` to `rorm::expr`.
- **Breaking:** The comparison traits (`FieldEq`, `FieldOrd`, `FieldLike`, `FieldRegexp`, `FieldIn` and `FieldILike`)
  don't have associated condition types anymore.
  Their methods return `Expr` and require the field to be of the implementing type
  (`I: FieldProxyImpl<Field: Field<Type = Self>>`).
  This only affects you if you implement them for your own field types.
- **Breaking:** `QueryBuilder` has separate generic parameters for its limit and its offset.
- **Breaking:** The `fetch_...` methods of `rorm::db::Executor` take the query and its values as a single argument.
  Wrap your existing arguments in a tuple, i.e. `db.fetch_all((query, values))`,
  or pass just the string if there are no values.
- **Breaking:** Moved `Ordering` from `rorm::db::sql::ordering` to `rorm::db::sql::select`.
  See the changelogs of [`rorm-db`](../rorm-db/CHANGELOG.md) and [`rorm-sql`](../rorm-sql/CHANGELOG.md)
  for everything else in `rorm::db`.

### Removed

- **Breaking:** The `Condition` trait and the types implementing it: `Binary`, `Unary`, `Ternary`, `Column`, `In`,
  `DynamicCollection` and `StaticCollection`. Use `Expr` instead.
- **Breaking:** `rorm::model::PatchAsCondition`. Use `Expr` instead.
- **Breaking:** `Limit` and the traits `LimitMarker`, `OffsetMarker`, `LimOffMarker` and `AcceptsOffset`
  from `rorm::crud::query`.

### Fixed

- `like`, `not_like`, `contains`, `starts_with` and `ends_with` always failed on SQLite
  with "ESCAPE expression must be a single character".
- Column names weren't quoted in conditions, nor in SQLite's `ORDER BY`.
  SQLite rejected fields named like an SQL keyword (e.g. `order`)
  and Postgres didn't find columns with upper-case letters.
- `and!` and `or!` didn't compile with more than 8 elements.

## [0.13.0] - 2026-12-08

- Simplified decoding FieldType's
    - Removed select aliases
    - Removed Decoder::by_name
    - Renamed Decoder::by_index to Decoder::decode
    - Replaced FieldType::Decoder type with FieldType::decode method
- Added support for schemars v1 keeping support for v0.8
- Removed MySQL field from RawSQL migration operation
- Made `const_fn!` support `where` clauses
- Implemented multi-column fields (functional but experimental)
- Added support for `max_length` on binary fields (`Vec<u8>`, `Json<T>`, `MsgPack<T>`, ...)
    - Postgres enforces it with the same `CHECK` constraint as on strings, but counting bytes (for `Json<T>` and
      `MsgPack<T>` that's the size of the serialized value)
    - Changing it migrates the column in place instead of dropping and recreating it
    - If your migrations already contain a binary field with `max_length`,
      databases migrated from scratch will get its constraint while existing ones won't
      and `make-migrations` can't tell the difference.
      The next change of that `max_length` would then fail on the existing databases,
      trying to drop a constraint which isn't there.
      To prevent this, add a migration like the following before changing it,
      numbered after your latest one (e.g. `0005_binary_max_length.toml`).
      `<table>` and `<column>` are the model's and the field's `Name` in your migration files.
      It works on both kinds of databases, but fails on one with a value already exceeding `<max_length>`:

          [Migration]
          Hash = "<the previous migration's hash>"
          Initial = false
          Dependency = <the previous migration's id>
          Replaces = []

          [[Migration.Operations]]
          Type = "RawSQL"
          StructureSafe = true
          SQLite = "SELECT 1;"
          Postgres = 'ALTER TABLE "<table>" DROP CONSTRAINT IF EXISTS "<table>_<column>_max_length", ADD CONSTRAINT "<table>_<column>_max_length" CHECK (length("<column>") <= <max_length>);'
- Removed FieldType::Check; every field runs the shared linter and nothing else
- Restricted `max_length` to string and binary columns
    - This is a breaking change: on any other type (integers, `bool`, floats, dates and times, `Uuid`, ...)
      it is now a compile error
    - `rorm-cli` rejects it as well when linting the internal models
- Fixed sqlite decoding NULL as T::default()
- Replaced tracing event with span
  The span is closed once the first row is yielded.
  The span's duration is an okay approximation of the query's "expensiveness".
- Implemented FromStr and TryFrom for MaxStr
- Added support for relation paths in `delete`'s and `update`'s conditions
  Like in `query`, they are joined INNER:
  A row whose foreign key is `NULL` never matches a condition using that path, even inside `or!`.
- Removed deprecated rorm main macro
- Added `Model.count()` selecting `COUNT(*)`
  Counting rows this way can be much cheaper than counting a column (`Model.id.count()`).
- rorm-db: `ColumnSelector` is now an alias for rorm-sql's new `SelectExpr` enum (breaking)
  Columns are selected with `SelectExpr::Column(SelectColumnData { .. })`,
  the new `SelectExpr::CountAll` selects `COUNT(*)`.

[Unreleased]: https://github.com/rorm-orm/rorm/compare/rorm/v0.13.0...HEAD
[0.13.0]: https://github.com/rorm-orm/rorm/releases/tag/rorm/v0.13.0
