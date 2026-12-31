# Changelog

All notable changes to `rorm-db` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Changes which require you to adjust existing code are marked as **Breaking**.

## [Unreleased]

### Added

- `rorm_db::executor::Executable`, everything an `Executor` can execute:
  a string, a tuple of a string and its values
  or a reference to `rorm-sql`'s `Select`, `Insert`, `Update` or `Delete`.

### Changed

- **Breaking:** The `fetch_...` methods of `Executor` take a single `impl Executable`
  instead of a `String` and a `Vec<Value>`.
  Wrap your existing arguments in a tuple, i.e. `fetch_all((query, values))`,
  or pass just the string if there are no values.
- **Breaking:** `query`, `insert`, `insert_returning`, `insert_bulk`, `insert_bulk_returning`, `update` and `delete`
  take owned values (`String` and `Vec`) instead of slices.
  Conditions are `rorm-sql`'s new `Expr` instead of `Condition`.
- **Breaking:** `query` takes its limit and its offset as separate parameters, so an offset no longer requires a limit.
  The limit is `Option<u64>` for `FetchAll` and `FetchStream`, and `()` for `FetchOne` and `FetchOptional`.
- **Breaking:** `update` panics instead of returning an error, if there are no columns to update.

### Deprecated

- `query`, `insert`, `insert_returning`, `update` and `delete` from `rorm_db::database`.
  Pass a `Select`, `Insert`, `Update` or `Delete` to the `Executor` instead,
  e.g. `executor.fetch_affected_rows(&Delete { .. })`.

### Removed

- **Breaking:** The following items from `rorm_db::database`, use their replacements from `rorm_db::sql`:
    - `ColumnSelector` → `select_column::SelectExpr`
    - `JoinTable` → `join_table::Join`
    - `Joins` → `join_table::Joins`

## [0.14.2] - 2026-12-15

- Really removed "slow statement" warnings

## [0.14.1] - 2026-12-09

- Replaced `!` with `Infallible`

## [0.14.0] - 2026-12-08

- Replaced tracing event with span
  The span is closed once the first row is yielded.
  The span's duration is an okay approximation of the query's "expensiveness".
- Redesigned `Executor` trait
    - Removed query strategy indirection
    - Replaced `execute` method with many `fetch_...` methods
- Fixed SQLite's UPDATE statement not quoting its table name
  Updates on tables whose name is an SQL keyword (e.g. `group`) failed with a syntax error.
- Fixed SQLite's ORDER BY clause not quoting its table names
  Ordered queries on tables whose name is an SQL keyword (e.g. `group`) failed with a syntax error.
- Added joins to `database::delete` and `database::update`
    - Added `Joins` bundling the join tables with the target table's primary key
    - This is a breaking change: `delete` and `update` take an `Option<Joins>` before their condition
    - rorm-sql: Added `Delete::join_tables` and `Update::join_tables` supporting all join types
      Postgres renders `DELETE ... USING ...`, SQLite `DELETE ... WHERE EXISTS (SELECT 1 FROM ...)`.
      Both render `UPDATE ... SET ... FROM ...`.
      Joins other than `JoinType::Join` (INNER) alias the target table and join a copy of it,
      which is correlated to the target by primary key.
      Relative to the target, `RIGHT JOIN` behaves like `JOIN` and `FULL JOIN` like `LEFT JOIN`.
- Removed "slow statement" warnings

[Unreleased]: https://github.com/rorm-orm/rorm/compare/rorm-db/v0.14.2...HEAD
[0.14.2]: https://github.com/rorm-orm/rorm/compare/rorm-db/v0.14.1...rorm-db/v0.14.2
[0.14.1]: https://github.com/rorm-orm/rorm/compare/rorm-db/v0.14.0...rorm-db/v0.14.1
[0.14.0]: https://github.com/rorm-orm/rorm/releases/tag/rorm-db/v0.14.0
