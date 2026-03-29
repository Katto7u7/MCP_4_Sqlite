use std::{env, path::PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::models::{DbConnectionConfig, DbType, LlmProvider};

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub server_host: String,
    pub server_port: u16,
    pub output_dir: PathBuf,
    pub max_result_rows: usize,
    pub default_db: DbConnectionConfig,
    pub llm_provider: LlmProvider,
    pub openai_api_key: String,
    pub openai_model: String,
    pub codex_session_path: String,
    pub codex_auth_path: String,
    pub codex_cli_bin: String,
    pub ollama_base_url: String,
    pub ollama_model: String,
    pub llama_server_base_url: String,
    pub llama_server_model: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self> {
        let db_type = parse_db_type(&env_or("DB_TYPE", "sqlite"))?;
        let llm_provider = parse_llm_provider(&env_or("LLM_PROVIDER", "auto"))?;
        let server_bind_mode = env::var("SERVER_BIND_MODE").ok();
        let server_host = resolve_server_host(
            server_bind_mode.as_deref(),
            &env_or("SERVER_HOST", "0.0.0.0"),
        )?;
        let server_port = env_or("SERVER_PORT", "8787")
            .parse::<u16>()
            .context("SERVER_PORT debe ser numerico.")?;

        let max_result_rows = env_or("MAX_RESULT_ROWS", "1000")
            .parse::<usize>()
            .context("MAX_RESULT_ROWS debe ser numerico.")?;

        let default_db = DbConnectionConfig {
            db_type,
            sqlite_path: env_or("SQLITE_PATH", "./database.db"),
            postgres_host: env_or("POSTGRES_HOST", "localhost"),
            postgres_port: env_or("POSTGRES_PORT", "5432")
                .parse::<u16>()
                .context("POSTGRES_PORT debe ser numerico.")?,
            postgres_db: env_or("POSTGRES_DB", "database"),
            postgres_user: env_or("POSTGRES_USER", "user"),
            postgres_password: env_or("POSTGRES_PASSWORD", "password"),
        };

        Ok(Self {
            server_host,
            server_port,
            output_dir: PathBuf::from(env_or("OUTPUT_DIR", "./outputs")),
            max_result_rows,
            default_db,
            llm_provider,
            openai_api_key: env_or("OPENAI_API_KEY", ""),
            openai_model: env_or("OPENAI_MODEL", "gpt-5.4-mini"),
            codex_session_path: env_or("CODEX_SESSION_PATH", ".codex/session.md"),
            codex_auth_path: env_or("CODEX_AUTH_PATH", "~/.codex/auth.json"),
            codex_cli_bin: env_or("CODEX_CLI_BIN", "codex"),
            ollama_base_url: env_or("OLLAMA_BASE_URL", "http://127.0.0.1:11434"),
            ollama_model: env_or("OLLAMA_MODEL", ""),
            llama_server_base_url: env_or("LLAMA_SERVER_BASE_URL", "http://127.0.0.1:8080"),
            llama_server_model: env_or("LLAMA_SERVER_MODEL", ""),
        })
    }
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

fn parse_db_type(value: &str) -> Result<DbType> {
    match value.to_ascii_lowercase().as_str() {
        "sqlite" => Ok(DbType::Sqlite),
        "postgres" | "postgresql" => Ok(DbType::Postgres),
        _ => Err(anyhow!("DB_TYPE invalido: {value}. Usa sqlite o postgres.")),
    }
}

fn parse_llm_provider(value: &str) -> Result<LlmProvider> {
    match value.to_ascii_lowercase().as_str() {
        "auto" => Ok(LlmProvider::Auto),
        "openai" => Ok(LlmProvider::Openai),
        "codex" => Ok(LlmProvider::Codex),
        "ollama" => Ok(LlmProvider::Ollama),
        "llama_server" | "llama-server" | "llama" => Ok(LlmProvider::LlamaServer),
        _ => Err(anyhow!(
            "LLM_PROVIDER invalido: {value}. Usa auto, openai, codex, ollama o llama_server."
        )),
    }
}

fn resolve_server_host(bind_mode: Option<&str>, configured_host: &str) -> Result<String> {
    let Some(mode) = bind_mode else {
        return Ok(configured_host.to_string());
    };

    match mode.trim().to_ascii_lowercase().as_str() {
        "localhost" | "local" => Ok("127.0.0.1".to_string()),
        "all" | "public" => Ok("0.0.0.0".to_string()),
        "custom" => {
            if configured_host.trim().is_empty() {
                Err(anyhow!(
                    "SERVER_BIND_MODE=custom requiere SERVER_HOST con host/IP valido."
                ))
            } else {
                Ok(configured_host.to_string())
            }
        }
        other => Err(anyhow!(
            "SERVER_BIND_MODE invalido: {other}. Usa localhost, all o custom."
        )),
    }
}
