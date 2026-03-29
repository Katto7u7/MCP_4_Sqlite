use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum DbType {
    #[default]
    Sqlite,
    Postgres,
}

impl DbType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DbConnectionConfig {
    pub db_type: DbType,
    pub sqlite_path: String,
    pub postgres_host: String,
    pub postgres_port: u16,
    pub postgres_db: String,
    pub postgres_user: String,
    pub postgres_password: String,
}

impl DbConnectionConfig {
    pub fn apply_patch(&self, patch: Option<&DbConfigPatch>) -> Self {
        let Some(patch) = patch else {
            return self.clone();
        };

        Self {
            db_type: patch
                .db_type
                .clone()
                .unwrap_or_else(|| self.db_type.clone()),
            sqlite_path: patch
                .sqlite_path
                .clone()
                .unwrap_or_else(|| self.sqlite_path.clone()),
            postgres_host: patch
                .postgres_host
                .clone()
                .unwrap_or_else(|| self.postgres_host.clone()),
            postgres_port: patch.postgres_port.unwrap_or(self.postgres_port),
            postgres_db: patch
                .postgres_db
                .clone()
                .unwrap_or_else(|| self.postgres_db.clone()),
            postgres_user: patch
                .postgres_user
                .clone()
                .unwrap_or_else(|| self.postgres_user.clone()),
            postgres_password: patch
                .postgres_password
                .clone()
                .unwrap_or_else(|| self.postgres_password.clone()),
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self.db_type {
            DbType::Sqlite => {
                if self.sqlite_path.trim().is_empty() {
                    return Err(anyhow!(
                        "Para SQLite debes enviar sqlite_path en db_config."
                    ));
                }
            }
            DbType::Postgres => {
                if self.postgres_host.trim().is_empty()
                    || self.postgres_db.trim().is_empty()
                    || self.postgres_user.trim().is_empty()
                {
                    return Err(anyhow!(
                        "Para PostgreSQL debes enviar host, db, user y password validos."
                    ));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DbConfigPatch {
    pub db_type: Option<DbType>,
    pub sqlite_path: Option<String>,
    pub postgres_host: Option<String>,
    pub postgres_port: Option<u16>,
    pub postgres_db: Option<String>,
    pub postgres_user: Option<String>,
    pub postgres_password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlmConfigPatch {
    pub llm_provider: Option<LlmProvider>,
    pub openai_api_key: Option<String>,
    pub openai_model: Option<String>,
    pub codex_session_path: Option<String>,
    pub codex_auth_path: Option<String>,
    pub codex_cli_bin: Option<String>,
    pub ollama_base_url: Option<String>,
    pub ollama_model: Option<String>,
    pub llama_server_base_url: Option<String>,
    pub llama_server_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LlmProvider {
    #[default]
    Auto,
    Openai,
    Codex,
    Ollama,
    LlamaServer,
}

impl LlmProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Openai => "openai",
            Self::Codex => "codex",
            Self::Ollama => "ollama",
            Self::LlamaServer => "llama_server",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ColumnSchema {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Map<String, Value>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentRunResult {
    pub sql: String,
    pub row_count: usize,
    pub csv_path: String,
    pub summary: String,
    pub columns: Vec<String>,
    pub rows: Vec<Map<String, Value>>,
}
