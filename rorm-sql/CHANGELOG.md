# Changelog

All notable changes to `rorm-sql` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Changes which require you to adjust existing code are marked as **Breaking**.

This file starts after version 0.13.0.
Some earlier changes are listed in the changelog of [`rorm-db`](../rorm-db/CHANGELOG.md).

## [Unreleased]

### Changed

- **Breaking:** `SELECT`, `INSERT`, `UPDATE` and `DELETE` statements are plain structs with public fields
  (`Select`, `Insert`, `Update` and `Delete`) instead of builders created by `DBImpl`.
  Their `build` method takes the `DBImpl` to use.
  They are based on the new `builder` module.
- **Breaking:** Replaced `conditional::Condition` with `expr::Expr`, which is generic over its columns and values.
- **Breaking:** Renamed or moved the types those statements consist of:
    - `ordering::Ordering` → `select::Ordering`
    - `ordering::OrderByEntry` → `select::OrderBy`
    - `join_table::JoinTableData` → `join_table::Join`
    - `select_column::SelectColumnData` → `select_column::SelectColumn`
    - `limit_clause::LimitClause` → the fields `limit` and `offset` of `Select`
- **Breaking:** `Update::build` panics instead of returning an error, if there are no columns to update.

### Removed

- **Breaking:** `DBImpl::select`, `insert`, `update`, `delete`, `join_table`, `select_column` and `select_expr`,
  together with the traits and dialect specific enums they returned.
- **Breaking:** `Value::Column`, use `expr::ColumnOrValue::Column` instead.
- **Breaking:** The deprecated `Value::Ident`.

### Fixed

- `LIKE` and `NOT LIKE` always failed on SQLite with "ESCAPE expression must be a single character".
- Column names weren't quoted in conditions, nor in SQLite's `ORDER BY`.
  SQLite rejected columns named like an SQL keyword (e.g. `order`)
  and Postgres didn't find columns with upper-case letters.

[Unreleased]: https://github.com/rorm-orm/rorm/compare/rorm-sql/v0.13.0...HEAD
