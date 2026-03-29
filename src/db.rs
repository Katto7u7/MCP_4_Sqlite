use std::{sync::LazyLock, time::Duration};

use anyhow::{Context, Result, anyhow};
use regex::Regex;
use rusqlite::types::ValueRef;
use serde_json::{Map, Value, json};
use tokio_postgres::{NoTls, types::Type};

use crate::models::{ColumnSchema, DbConnectionConfig, DbType, QueryResult};

static DESTRUCTIVE_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(delete|drop|truncate|alter|update|insert|create|replace)\b").unwrap()
});
static SELECT_ONLY_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*(select|with)\b").unwrap());
static LIMIT_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\blimit\s+\d+\b").unwrap());
static IDENTIFIER_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap());

#[derive(Debug, Clone)]
pub struct DatabaseClient {
    config: DbConnectionConfig,
    max_result_rows: usize,
}

impl DatabaseClient {
    pub fn new(config: DbConnectionConfig, max_result_rows: usize) -> Self {
        Self {
            config,
            max_result_rows,
        }
    }

    pub async fn test_connection(&self) -> Result<()> {
        match self.config.db_type {
            DbType::Sqlite => self.sqlite_test_connection().await,
            DbType::Postgres => self.postgres_test_connection().await,
        }
    }

    pub async fn list_tables(&self) -> Result<Vec<String>> {
        match self.config.db_type {
            DbType::Sqlite => self.sqlite_list_tables().await,
            DbType::Postgres => self.postgres_list_tables().await,
        }
    }

    pub async fn get_schema(&self, table: &str) -> Result<Vec<ColumnSchema>> {
        validate_identifier(table)?;
        match self.config.db_type {
            DbType::Sqlite => self.sqlite_get_schema(table).await,
            DbType::Postgres => self.postgres_get_schema(table).await,
        }
    }

    pub async fn execute_query(&self, sql: &str) -> Result<QueryResult> {
        let validated_sql = self.validate_sql(sql)?;
        let safe_sql = self.ensure_limit(&validated_sql);
        match self.config.db_type {
            DbType::Sqlite => self.sqlite_execute_query(safe_sql).await,
            DbType::Postgres => self.postgres_execute_query(safe_sql).await,
        }
    }

    fn validate_sql(&self, sql: &str) -> Result<String> {
        let clean_sql = sql.trim().trim_end_matches(';').trim().to_string();
        if clean_sql.is_empty() {
            return Err(anyhow!("La consulta SQL esta vacia."));
        }
        if clean_sql.contains(';') {
            return Err(anyhow!(
                "Solo se permite una consulta SQL por ejecucion (sin ';' intermedios)."
            ));
        }
        if !SELECT_ONLY_PATTERN.is_match(&clean_sql) {
            return Err(anyhow!(
                "Solo se permiten queries SELECT o CTE (WITH ... SELECT)."
            ));
        }
        if DESTRUCTIVE_PATTERN.is_match(&clean_sql) {
            return Err(anyhow!("Query bloqueada por seguridad (destructiva)."));
        }
        Ok(clean_sql)
    }

    fn ensure_limit(&self, sql: &str) -> String {
        if LIMIT_PATTERN.is_match(sql) {
            sql.to_string()
        } else {
            format!("{sql} LIMIT {}", self.max_result_rows)
        }
    }

    async fn sqlite_test_connection(&self) -> Result<()> {
        let sqlite_path = self.config.sqlite_path.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let connection = rusqlite::Connection::open(&sqlite_path)
                .with_context(|| format!("No se pudo abrir SQLite en ruta: {sqlite_path}"))?;
            let mut statement = connection.prepare("SELECT 1")?;
            let _: i64 = statement.query_row([], |row| row.get(0))?;
            Ok(())
        })
        .await
        .context("Error en tarea de conexion SQLite.")??;

        Ok(())
    }

    async fn sqlite_list_tables(&self) -> Result<Vec<String>> {
        let sqlite_path = self.config.sqlite_path.clone();
        tokio::task::spawn_blocking(move || -> Result<Vec<String>> {
            let connection = rusqlite::Connection::open(&sqlite_path)
                .with_context(|| format!("No se pudo abrir SQLite en ruta: {sqlite_path}"))?;
            let mut statement = connection.prepare(
                r#"
                SELECT name
                FROM sqlite_master
                WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
                ORDER BY name
                "#,
            )?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            let mut tables = Vec::new();
            for row in rows {
                tables.push(row?);
            }
            Ok(tables)
        })
        .await
        .context("Error en tarea SQLite (list_tables).")?
    }

    async fn sqlite_get_schema(&self, table: &str) -> Result<Vec<ColumnSchema>> {
        let sqlite_path = self.config.sqlite_path.clone();
        let table_name = table.to_string();
        tokio::task::spawn_blocking(move || -> Result<Vec<ColumnSchema>> {
            let connection = rusqlite::Connection::open(&sqlite_path)
                .with_context(|| format!("No se pudo abrir SQLite en ruta: {sqlite_path}"))?;
            let pragma = format!(r#"PRAGMA table_info("{table_name}")"#);
            let mut statement = connection.prepare(&pragma)?;
            let rows = statement.query_map([], |row| {
                let data_type = row.get::<_, String>(2)?;
                let not_null = row.get::<_, i64>(3)?;
                Ok(ColumnSchema {
                    name: row.get(1)?,
                    data_type: if data_type.trim().is_empty() {
                        "TEXT".to_string()
                    } else {
                        data_type
                    },
                    nullable: not_null == 0,
                })
            })?;

            let mut schema = Vec::new();
            for row in rows {
                schema.push(row?);
            }
            Ok(schema)
        })
        .await
        .context("Error en tarea SQLite (get_schema).")?
    }

    async fn sqlite_execute_query(&self, sql: String) -> Result<QueryResult> {
        let sqlite_path = self.config.sqlite_path.clone();
        tokio::task::spawn_blocking(move || -> Result<QueryResult> {
            let connection = rusqlite::Connection::open(&sqlite_path)
                .with_context(|| format!("No se pudo abrir SQLite en ruta: {sqlite_path}"))?;
            let mut statement = connection.prepare(&sql)?;
            let columns = statement
                .column_names()
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>();

            let mut rows = statement.query([])?;
            let mut output_rows = Vec::new();
            while let Some(row) = rows.next()? {
                let mut data = Map::new();
                for (index, column_name) in columns.iter().enumerate() {
                    let value = row.get_ref(index)?;
                    data.insert(column_name.clone(), sqlite_value_to_json(value));
                }
                output_rows.push(data);
            }

            Ok(QueryResult {
                columns,
                rows: output_rows,
            })
        })
        .await
        .context("Error en tarea SQLite (execute_query).")?
    }

    async fn postgres_test_connection(&self) -> Result<()> {
        let client = self.connect_postgres().await?;
        let row = client.query_one("SELECT 1", &[]).await?;
        let _: i32 = row.get(0);
        Ok(())
    }

    async fn postgres_list_tables(&self) -> Result<Vec<String>> {
        let client = self.connect_postgres().await?;
        let rows = client
            .query(
                r#"
                SELECT table_name
                FROM information_schema.tables
                WHERE table_schema = 'public' AND table_type = 'BASE TABLE'
                ORDER BY table_name
                "#,
                &[],
            )
            .await?;
        Ok(rows.iter().map(|row| row.get::<_, String>(0)).collect())
    }

    async fn postgres_get_schema(&self, table: &str) -> Result<Vec<ColumnSchema>> {
        let client = self.connect_postgres().await?;
        let rows = client
            .query(
                r#"
                SELECT column_name, data_type, is_nullable
                FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = $1
                ORDER BY ordinal_position
                "#,
                &[&table],
            )
            .await?;

        Ok(rows
            .iter()
            .map(|row| ColumnSchema {
                name: row.get::<_, String>(0),
                data_type: row.get::<_, String>(1),
                nullable: row.get::<_, String>(2).eq_ignore_ascii_case("YES"),
            })
            .collect())
    }

    async fn postgres_execute_query(&self, sql: String) -> Result<QueryResult> {
        let client = self.connect_postgres().await?;
        let statement = client.prepare(&sql).await?;
        let columns = statement
            .columns()
            .iter()
            .map(|column| column.name().to_string())
            .collect::<Vec<_>>();
        let rows = client.query(&statement, &[]).await?;

        let parsed_rows = rows
            .iter()
            .map(|row| {
                let mut data = Map::new();
                for (index, column_name) in columns.iter().enumerate() {
                    data.insert(column_name.clone(), postgres_value_to_json(row, index));
                }
                data
            })
            .collect::<Vec<_>>();

        Ok(QueryResult {
            columns,
            rows: parsed_rows,
        })
    }

    async fn connect_postgres(&self) -> Result<tokio_postgres::Client> {
        let mut config = tokio_postgres::Config::new();
        config.host(&self.config.postgres_host);
        config.port(self.config.postgres_port);
        config.dbname(&self.config.postgres_db);
        config.user(&self.config.postgres_user);
        config.password(&self.config.postgres_password);
        config.connect_timeout(Duration::from_secs(8));

        let (client, connection) = config.connect(NoTls).await.with_context(|| {
            format!(
                "No se pudo conectar a PostgreSQL {}:{} / {}",
                self.config.postgres_host, self.config.postgres_port, self.config.postgres_db
            )
        })?;

        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::error!("Conexion PostgreSQL cerrada con error: {error}");
            }
        });

        Ok(client)
    }
}

fn validate_identifier(identifier: &str) -> Result<()> {
    if IDENTIFIER_PATTERN.is_match(identifier) {
        Ok(())
    } else {
        Err(anyhow!("Nombre de tabla invalido: {identifier}"))
    }
}

fn sqlite_value_to_json(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => json!(number),
        ValueRef::Real(number) => json!(number),
        ValueRef::Text(bytes) => Value::String(String::from_utf8_lossy(bytes).to_string()),
        ValueRef::Blob(bytes) => Value::String(format!("<{} bytes>", bytes.len())),
    }
}

fn postgres_value_to_json(row: &tokio_postgres::Row, index: usize) -> Value {
    let column_type = row.columns()[index].type_();

    if column_type == &Type::BOOL {
        return option_to_json(row.try_get::<_, Option<bool>>(index).ok().flatten());
    }
    if column_type == &Type::INT2 {
        return option_to_json(
            row.try_get::<_, Option<i16>>(index)
                .ok()
                .flatten()
                .map(i64::from),
        );
    }
    if column_type == &Type::INT4 {
        return option_to_json(
            row.try_get::<_, Option<i32>>(index)
                .ok()
                .flatten()
                .map(i64::from),
        );
    }
    if column_type == &Type::INT8 {
        return option_to_json(row.try_get::<_, Option<i64>>(index).ok().flatten());
    }
    if column_type == &Type::FLOAT4 {
        return option_to_json(
            row.try_get::<_, Option<f32>>(index)
                .ok()
                .flatten()
                .map(f64::from),
        );
    }
    if column_type == &Type::FLOAT8 {
        return option_to_json(row.try_get::<_, Option<f64>>(index).ok().flatten());
    }
    if column_type == &Type::JSON || column_type == &Type::JSONB {
        return row
            .try_get::<_, Option<Value>>(index)
            .ok()
            .flatten()
            .unwrap_or(Value::Null);
    }
    if column_type == &Type::TIMESTAMP {
        return option_to_json(
            row.try_get::<_, Option<chrono::NaiveDateTime>>(index)
                .ok()
                .flatten()
                .map(|value| value.to_string()),
        );
    }
    if column_type == &Type::TIMESTAMPTZ {
        return option_to_json(
            row.try_get::<_, Option<chrono::DateTime<chrono::Utc>>>(index)
                .ok()
                .flatten()
                .map(|value| value.to_rfc3339()),
        );
    }
    if column_type == &Type::DATE {
        return option_to_json(
            row.try_get::<_, Option<chrono::NaiveDate>>(index)
                .ok()
                .flatten()
                .map(|value| value.to_string()),
        );
    }
    if column_type == &Type::TIME {
        return option_to_json(
            row.try_get::<_, Option<chrono::NaiveTime>>(index)
                .ok()
                .flatten()
                .map(|value| value.to_string()),
        );
    }
    if column_type == &Type::BYTEA {
        return option_to_json(
            row.try_get::<_, Option<Vec<u8>>>(index)
                .ok()
                .flatten()
                .map(|value| format!("<{} bytes>", value.len())),
        );
    }

    if let Some(value) = row.try_get::<_, Option<String>>(index).ok().flatten() {
        return Value::String(value);
    }
    if let Some(value) = row.try_get::<_, Option<i64>>(index).ok().flatten() {
        return json!(value);
    }
    if let Some(value) = row.try_get::<_, Option<f64>>(index).ok().flatten() {
        return json!(value);
    }
    if let Some(value) = row.try_get::<_, Option<bool>>(index).ok().flatten() {
        return json!(value);
    }

    Value::String("<valor no serializable>".to_string())
}

fn option_to_json<T>(value: Option<T>) -> Value
where
    T: Into<Value>,
{
    value.map_or(Value::Null, Into::into)
}
