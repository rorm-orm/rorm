use crate::builder::BuildSql;
use crate::builder::SqlBuilder;
use crate::on_conflict::OnConflict;
use crate::DBImpl;
use crate::Value;

/// AST of an `INSERT` statement
#[derive(Debug)]
pub struct Insert<'a> {
    /// Table name
    pub table: String,

    /// Column names
    pub columns: Vec<String>,

    /// List of rows to insert
    ///
    /// The outer vec stores rows where each row is an inner vec which stores the row's values.
    /// All inner vecs must have the same length as `columns`.
    pub row_values: Vec<Vec<Value<'a>>>,

    /// What to do if the inserted rows conflict with other rows?
    pub on_conflict: OnConflict,

    /// Columns to return for each inserted row
    pub returning: Option<Vec<String>>,
}

impl Insert<'_> {
    /// Constructs the sql string for `dialect`
    pub fn build(&self, dialect: DBImpl) -> (String, Vec<Value<'_>>) {
        let mut builder = SqlBuilder::new(dialect);
        self.push_to(&mut builder);
        builder.finish()
    }
}

impl BuildSql for Insert<'_> {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        builder.push_str("INSERT ");
        if builder.is_sqlite() {
            builder.push_str(match self.on_conflict {
                OnConflict::ABORT => "OR ABORT ",
                OnConflict::ROLLBACK => "OR ROLLBACK ",
            })
        }
        builder.push_fmt(format_args!("INTO \"{}\" ", self.table));

        if self.columns.is_empty() {
            builder.push_str("DEFAULT VALUES");
        } else {
            builder.push_str("(");
            for (idx, column) in self.columns.iter().enumerate() {
                builder.push_fmt(format_args!("\"{column}\""));
                if idx != self.columns.len() - 1 {
                    builder.push_str(", ");
                }
            }
            builder.push_str(") VALUES ");

            for (idx, row) in self.row_values.iter().enumerate() {
                builder.push_str("(");

                for (idx_2, column) in row.iter().enumerate() {
                    builder.push_value(*column);
                    if idx_2 != row.len() - 1 {
                        builder.push_str(", ");
                    }
                }

                builder.push_str(")");
                if idx != self.row_values.len() - 1 {
                    builder.push_str(", ");
                }
            }
        }

        if let Some(ret_clause) = &self.returning {
            builder.push_str(" RETURNING ");

            for (idx, column) in ret_clause.iter().enumerate() {
                builder.push_fmt(format_args!("\"{column}\""));

                if idx != ret_clause.len() - 1 {
                    builder.push_str(", ");
                }
            }
        }
        builder.push_str(";");
    }
}
