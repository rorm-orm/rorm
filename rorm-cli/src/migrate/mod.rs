use std::cmp::Ordering;
use std::path::Path;

use anyhow::anyhow;
use anyhow::Context;
use rorm_db::executor::Executor;
use rorm_db::sql::create_table::CreateTable;
use rorm_db::transaction::Transaction;
use rorm_db::transaction::TransactionError;
use rorm_db::Database;
use rorm_declaration::config::DatabaseConfig;
use rorm_declaration::imr::Annotation;
use rorm_declaration::imr::DbType;
use tracing::error;
use tracing::info;

use crate::migrate::apply::apply_migration;
use crate::migrate::config::create_db_config;
use crate::migrate::config::deserialize_db_conf;
pub use crate::utils::migrations::get_existing_migrations;

pub mod apply;
pub mod config;

/// Options for running migrations
pub struct MigrateOptions {
    /// Directory, migrations exist in
    pub migration_dir: String,

    /// Path to the database configuration file
    pub database_config: String,

    /// Apply only to (inclusive) the given id, if set
    pub apply_until: Option<u16>,
}

/// Applies migrations on the given database with a given driver
pub async fn run_migrate_custom(
    db_conf: DatabaseConfig,
    migration_dir: String,
    apply_until: Option<u16>,
) -> anyhow::Result<()> {
    let p = Path::new(migration_dir.as_str());
    if !p.exists() || p.is_file() {
        error!(
            "Couldn't find the migration directory in {} \n\n\
            You can specify an alternative path with --migration-dir <PATH>",
            migration_dir.as_str()
        );
        return Ok(());
    }

    let existing_migrations = get_existing_migrations(migration_dir.as_str())
        .with_context(|| "Couldn't retrieve existing migrations")?;

    if existing_migrations.is_empty() {
        info!("No migrations found.\nExiting.");
        return Ok(());
    }

    let db = Database::connect(rorm_db::DatabaseConfiguration {
        driver: db_conf.driver,
        min_connections: 1,
        max_connections: 1,
    })
    .await?;

    let last_migration_table_name = db_conf
        .last_migration_table_name
        .as_ref()
        .map_or("_rorm__last_migration", |x| x.as_str());

    let mut tx = db
        .start_transaction()
        .await
        .with_context(|| "Could not create transaction")?;

    create_last_migration_table(&mut tx, last_migration_table_name)
        .await
        .with_context(|| "Couldn't create internal last migration table")?;

    tx.commit()
        .await
        .map_err(|x| match x {
            TransactionError::Database(x) => x,
            TransactionError::Hook(_) => unreachable!("rorm-cli does not use hooks"),
        })
        .with_context(|| "Couldn't create internal last migration table")?;

    let last_migration: Option<i32> = db
        .fetch_optional(
            format!(
                "SELECT migration_id FROM {} ORDER BY id DESC LIMIT 1;",
                last_migration_table_name
            ),
            Vec::new(),
        )
        .await
        .and_then(|option| option.map(|row| row.get(0)).transpose().map_err(Into::into))
        .with_context(|| {
            "Couldn't fetch information about successful migrations from migration table"
        })?;

    match last_migration {
        None => {
            // Apply all migrations
            for migration in &existing_migrations {
                apply_migration(&db, migration, last_migration_table_name).await?;
                info!("Applied migration {:04}_{}", migration.id, migration.name);

                if let Some(apply_until) = apply_until {
                    if migration.id == apply_until {
                        info!(
                            "Applied all migrations until (inclusive) migration {apply_until:04}"
                        );
                        break;
                    }
                }
            }
        }
        Some(id) => {
            let id = id as u16;
            // Search for last applied migration
            if existing_migrations.iter().any(|x| x.id == id) {
                let mut apply = false;
                for (idx, migration) in existing_migrations.iter().enumerate() {
                    if apply {
                        apply_migration(&db, migration, last_migration_table_name).await?;
                        info!("Applied migration {:04}_{}", migration.id, migration.name);
                        continue;
                    }

                    if migration.id == id {
                        apply = true;

                        if idx == existing_migrations.len() - 1 {
                            info!("All migration have already been applied.");
                        }
                    }

                    if let Some(apply_until) = apply_until {
                        match migration.id.cmp(&apply_until) {
                            Ordering::Equal => {
                                if apply {
                                    info!(
                                        "Applied all migrations until (inclusive) migration {apply_until:04}"
                                    );
                                } else {
                                    info!(
                                        "All migrations until (inclusive) migration {apply_until:04} have already been applied"
                                    );
                                }
                                break;
                            }
                            Ordering::Greater => break,
                            Ordering::Less => {}
                        }
                    }
                }
            } else {
                // If last applied migration could not be found in existing migrations,
                // panic as there's no way to determine what to do next
                return Err(anyhow!(
                    r#"Last applied migration {id} was not found in current migrations.
 
Can not proceed any further without damaging data.
To correct, empty the {last_migration_table_name} table or reset the whole database."#,
                ));
            }
        }
    }

    db.close().await;
    Ok(())
}

/// Applies migrations on the given database
pub async fn run_migrate(options: MigrateOptions) -> anyhow::Result<()> {
    let db_conf_path = Path::new(options.database_config.as_str());

    if !&db_conf_path.exists() {
        error!(
            "Couldn't find the database configuration file, created {} and exiting",
            options.database_config.as_str()
        );
        create_db_config(db_conf_path)?;
        return Ok(());
    }

    let db_conf = deserialize_db_conf(db_conf_path)?;

    run_migrate_custom(db_conf, options.migration_dir, options.apply_until).await
}

/// Creates the "last_migration_table" if it doesn't exist already
///
/// This table is used to track which migrations have already been applied.
///
/// This would be its rorm shape:
/// ```text
/// #[derive(Model)
/// #[rorm(name = "<table_name>")]
/// struct LastMigrationTable {
///     #[rorm(id)]
///     id: i64,
///
///     #[rorm(auto_update_time)]
///     updated_at: OffsetDateTime,
///
///     migration_id: i32,
/// }
/// ```
pub async fn create_last_migration_table(
    tx: &mut Transaction,
    table_name: &str,
) -> Result<(), rorm_db::Error> {
    let db_impl = tx.dialect();
    let statements = db_impl
        .create_table(table_name)
        .add_column(db_impl.create_column(
            table_name,
            "id",
            DbType::Int64,
            &[Annotation::PrimaryKey, Annotation::AutoIncrement],
        ))
        .add_column(db_impl.create_column(
            table_name,
            "updated_at",
            DbType::DateTime,
            &[Annotation::AutoUpdateTime],
        ))
        .add_column(db_impl.create_column(
            table_name,
            "migration_id",
            DbType::Int32,
            &[Annotation::NotNull],
        ))
        .if_not_exists()
        .build()?;

    for (query_string, bind_params) in statements {
        tx.fetch_nothing(query_string, bind_params).await?;
    }

    Ok(())
}
