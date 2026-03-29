use std::path::PathBuf;

use anyhow::{Result, anyhow};

use crate::{
    config::AppConfig,
    csv_exporter::save_to_csv,
    db::DatabaseClient,
    models::{AgentRunResult, ColumnSchema, DbConfigPatch, DbConnectionConfig, LlmConfigPatch},
    sql_generator::{LlmSetupStatus, SQLGenerator},
};

#[derive(Clone)]
pub struct DataAnalystAgent {
    default_db: DbConnectionConfig,
    max_result_rows: usize,
    output_dir: PathBuf,
    sql_generator: SQLGenerator,
}

impl DataAnalystAgent {
    pub fn new(config: AppConfig) -> Self {
        let sql_generator = SQLGenerator::new(&config);
        Self {
            default_db: config.default_db,
            max_result_rows: config.max_result_rows,
            output_dir: config.output_dir,
            sql_generator,
        }
    }

    pub async fn test_connection(&self, db_patch: Option<&DbConfigPatch>) -> Result<()> {
        let db_config = self.resolve_db_config(db_patch)?;
        let db = DatabaseClient::new(db_config, self.max_result_rows);
        db.test_connection().await
    }

    pub async fn list_tables(&self, db_patch: Option<&DbConfigPatch>) -> Result<Vec<String>> {
        let db_config = self.resolve_db_config(db_patch)?;
        let db = DatabaseClient::new(db_config, self.max_result_rows);
        db.list_tables().await
    }

    pub async fn get_schema(
        &self,
        table: &str,
        db_patch: Option<&DbConfigPatch>,
    ) -> Result<Vec<ColumnSchema>> {
        let db_config = self.resolve_db_config(db_patch)?;
        let db = DatabaseClient::new(db_config, self.max_result_rows);
        db.get_schema(table).await
    }

    pub async fn generate_sql(
        &self,
        natural_language_query: &str,
        db_patch: Option<&DbConfigPatch>,
        llm_patch: Option<&LlmConfigPatch>,
    ) -> Result<String> {
        let db_config = self.resolve_db_config(db_patch)?;
        let db = DatabaseClient::new(db_config.clone(), self.max_result_rows);
        let tables = db.list_tables().await?;
        if tables.is_empty() {
            return Err(anyhow!("No hay tablas disponibles en la base de datos."));
        }

        let schema_context = self.build_schema_context(&db, &tables).await?;
        self.sql_generator
            .generate_sql(
                natural_language_query,
                &schema_context,
                db_config.db_type.as_str(),
                self.max_result_rows,
                llm_patch,
            )
            .await
    }

    pub async fn execute_query(
        &self,
        sql: &str,
        db_patch: Option<&DbConfigPatch>,
    ) -> Result<crate::models::QueryResult> {
        let db_config = self.resolve_db_config(db_patch)?;
        let db = DatabaseClient::new(db_config, self.max_result_rows);
        db.execute_query(sql).await
    }

    pub fn save_to_csv(&self, data: &crate::models::QueryResult) -> Result<String> {
        save_to_csv(data, &self.output_dir)
    }

    pub async fn run(
        &self,
        natural_language_query: &str,
        db_patch: Option<&DbConfigPatch>,
        llm_patch: Option<&LlmConfigPatch>,
    ) -> Result<AgentRunResult> {
        let sql = self
            .generate_sql(natural_language_query, db_patch, llm_patch)
            .await?;
        let query_result = self.execute_query(&sql, db_patch).await?;
        let csv_path = self.save_to_csv(&query_result)?;

        let row_count = query_result.rows.len();
        let summary = format!("Se encontraron {row_count} registros.");

        Ok(AgentRunResult {
            sql,
            row_count,
            csv_path,
            summary,
            columns: query_result.columns,
            rows: query_result.rows,
        })
    }

    fn resolve_db_config(&self, patch: Option<&DbConfigPatch>) -> Result<DbConnectionConfig> {
        let resolved = self.default_db.apply_patch(patch);
        resolved.validate()?;
        Ok(resolved)
    }

    pub fn inspect_llm_setup(&self, llm_patch: Option<&LlmConfigPatch>) -> LlmSetupStatus {
        self.sql_generator.inspect_setup(llm_patch)
    }

    async fn build_schema_context(&self, db: &DatabaseClient, tables: &[String]) -> Result<String> {
        let mut lines = Vec::new();
        for table in tables {
            let columns = db.get_schema(table).await?;
            if columns.is_empty() {
                continue;
            }
            let columns_text = columns
                .iter()
                .map(|column| format!("{} ({})", column.name, column.data_type))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("- {}: {}", table, columns_text));
        }
        Ok(lines.join("\n"))
    }
}
