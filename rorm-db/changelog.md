# 0.14.2

- Really removed "slow statement" warnings

# 0.14.1

- Replaced `!` with `Infallible`

# 0.14.0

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
