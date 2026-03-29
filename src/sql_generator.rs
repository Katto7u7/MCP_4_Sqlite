use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command as StdCommand, Stdio},
    sync::LazyLock,
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use regex::Regex;
use reqwest::StatusCode;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    io::AsyncWriteExt,
    process::Command as TokioCommand,
    time::{error::Elapsed, timeout},
};

use crate::{config::AppConfig, models::LlmConfigPatch};

static CODE_BLOCK_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)```(?:sql)?\s*(.*?)```").unwrap());

#[derive(Debug, Clone)]
pub struct SQLGenerator {
    openai_api_key: String,
    openai_model: String,
    codex_session_path: String,
    codex_auth_path: String,
    codex_cli_bin: String,
    client: reqwest::Client,
}

#[derive(Debug, Clone)]
struct EffectiveLlmConfig {
    openai_api_key: String,
    openai_model: String,
    codex_session_path: String,
    codex_auth_path: String,
    codex_cli_bin: String,
}

#[derive(Debug, Clone)]
struct CodexExecSpec {
    program: String,
    pre_args: Vec<String>,
    resolved_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmSetupStatus {
    pub ready: bool,
    pub openai_key_present: bool,
    pub codex_cli_available: bool,
    pub session_path_exists: bool,
    pub auth_path_exists: bool,
    pub auth_token_kind: String,
    pub effective_model: String,
    pub effective_codex_cli_bin: String,
    pub effective_session_path: String,
    pub effective_auth_path: String,
    pub notes: Vec<String>,
}

impl SQLGenerator {
    pub fn new(config: &AppConfig) -> Self {
        Self {
            openai_api_key: config.openai_api_key.clone(),
            openai_model: config.openai_model.clone(),
            codex_session_path: config.codex_session_path.clone(),
            codex_auth_path: config.codex_auth_path.clone(),
            codex_cli_bin: config.codex_cli_bin.clone(),
            client: reqwest::Client::new(),
        }
    }

    pub async fn generate_sql(
        &self,
        natural_language_query: &str,
        schema_context: &str,
        db_type: &str,
        default_limit: usize,
        llm_patch: Option<&LlmConfigPatch>,
    ) -> Result<String> {
        let llm = self.resolve_config(llm_patch);
        let codex_session_context = load_codex_context(&llm.codex_session_path);

        let mut system_prompt = format!(
            "Eres un generador de SQL estricto.\n\
             Base de datos objetivo: {db_type}.\n\
             Responde solo SQL ejecutable, sin explicacion.\n\
             Reglas:\n\
             1) Solo SELECT o WITH ... SELECT.\n\
             2) Nunca uses DELETE, DROP, INSERT, UPDATE, ALTER, TRUNCATE.\n\
             3) Si el usuario no indica limite, agrega LIMIT {default_limit}.\n\
             4) Usa unicamente tablas/columnas presentes en el esquema.\n"
        );

        if !codex_session_context.trim().is_empty() {
            system_prompt.push_str("\nContexto de sesion Codex:\n");
            system_prompt.push_str(&codex_session_context);
            system_prompt.push('\n');
        }

        let user_prompt = format!(
            "Consulta de usuario (lenguaje natural):\n\
             {natural_language_query}\n\n\
             Esquema disponible:\n\
             {schema_context}\n"
        );

        let payload = json!({
            "model": llm.openai_model,
            "temperature": 0,
            "input": [
                {
                    "role": "system",
                    "content": [{ "type": "input_text", "text": system_prompt }]
                },
                {
                    "role": "user",
                    "content": [{ "type": "input_text", "text": user_prompt }]
                }
            ]
        });

        let raw_text = self
            .generate_with_fallbacks(&payload, &system_prompt, &user_prompt, &llm)
            .await?;
        let sql = extract_sql(&raw_text);
        if sql.trim().is_empty() {
            return Err(anyhow!("No se pudo obtener SQL valido del modelo."));
        }

        Ok(sql)
    }

    pub fn inspect_setup(&self, llm_patch: Option<&LlmConfigPatch>) -> LlmSetupStatus {
        let llm = self.resolve_config(llm_patch);

        let session_path = expand_tilde(&llm.codex_session_path);
        let auth_path = expand_tilde(&llm.codex_auth_path);
        let resolved_codex = resolve_codex_exec_spec(&llm.codex_cli_bin).ok();
        let codex_cli_available = resolved_codex.is_some();
        let session_path_exists = session_path.exists();
        let auth_path_exists = auth_path.exists();
        let auth_token_kind = inspect_codex_auth_token_kind(&auth_path);
        let openai_key_present = !llm.openai_api_key.trim().is_empty();

        let mut notes = Vec::new();
        if auth_token_kind == "access_token" {
            notes.push(
                "auth.json solo tiene access_token; puede fallar con api.responses.write."
                    .to_string(),
            );
        }
        if !openai_key_present {
            notes.push("OPENAI_API_KEY no esta configurada para el backend.".to_string());
        }
        if !codex_cli_available {
            notes.push(format!(
                "No se encontro '{}'. Ajusta CODEX_CLI_BIN a la ruta real (ej. codex.cmd).",
                llm.codex_cli_bin
            ));
        } else if let Some(spec) = &resolved_codex {
            notes.push(format!("Codex resuelto como: {}", spec.resolved_path));
        }

        let ready =
            openai_key_present || codex_cli_available || auth_token_kind == "OPENAI_API_KEY";

        LlmSetupStatus {
            ready,
            openai_key_present,
            codex_cli_available,
            session_path_exists,
            auth_path_exists,
            auth_token_kind,
            effective_model: llm.openai_model,
            effective_codex_cli_bin: resolved_codex
                .map(|spec| spec.resolved_path)
                .unwrap_or(llm.codex_cli_bin),
            effective_session_path: session_path.to_string_lossy().to_string(),
            effective_auth_path: auth_path.to_string_lossy().to_string(),
            notes,
        }
    }

    async fn generate_with_fallbacks(
        &self,
        payload: &Value,
        system_prompt: &str,
        user_prompt: &str,
        llm: &EffectiveLlmConfig,
    ) -> Result<String> {
        let mut errors = Vec::new();

        if !llm.openai_api_key.trim().is_empty() {
            match self
                .call_openai(payload, &llm.openai_api_key, "env_openai_api_key")
                .await
            {
                Ok(text) => return Ok(text),
                Err(error) => errors.push(error.to_string()),
            }
        }

        match self
            .call_codex_cli(system_prompt, user_prompt, &llm.codex_cli_bin)
            .await
        {
            Ok(text) => return Ok(text),
            Err(error) => errors.push(error.to_string()),
        }

        match self
            .resolve_token_from_codex_auth(&llm.codex_auth_path)
            .await
        {
            Ok((token, source)) => match self.call_openai(payload, &token, &source).await {
                Ok(text) => return Ok(text),
                Err(error) => errors.push(error.to_string()),
            },
            Err(error) => errors.push(error.to_string()),
        }

        Err(anyhow!(
            "No se pudo generar SQL. Detalles: {}",
            errors.join(" | ")
        ))
    }

    async fn call_openai(
        &self,
        payload: &Value,
        token: &str,
        token_source: &str,
    ) -> Result<String> {
        let response = self
            .client
            .post("https://api.openai.com/v1/responses")
            .bearer_auth(token)
            .json(payload)
            .send()
            .await
            .context("No se pudo conectar a OpenAI.")?;

        let status = response.status();
        let body = response
            .text()
            .await
            .context("No se pudo leer respuesta de OpenAI.")?;

        if !status.is_success() {
            if status == StatusCode::UNAUTHORIZED && token_source == "codex_access_token" {
                return Err(anyhow!(
                    "Se encontro sesion de Codex en ~/.codex/auth.json, \
                     pero no tiene permisos api.responses.write. \
                     Solucion: usa OPENAI_API_KEY en .env o inicia Codex con API key."
                ));
            }
            return Err(anyhow!("Error de OpenAI ({status}): {body}"));
        }

        let data: Value =
            serde_json::from_str(&body).context("Respuesta JSON invalida de OpenAI.")?;
        if let Some(output_text) = data.get("output_text").and_then(Value::as_str) {
            if !output_text.trim().is_empty() {
                return Ok(output_text.trim().to_string());
            }
        }

        let mut texts = Vec::new();
        if let Some(output) = data.get("output").and_then(Value::as_array) {
            for item in output {
                let Some(contents) = item.get("content").and_then(Value::as_array) else {
                    continue;
                };
                for content in contents {
                    if let Some(text) = content.get("text").and_then(Value::as_str) {
                        texts.push(text.to_string());
                    }
                }
            }
        }

        Ok(texts.join("\n").trim().to_string())
    }

    async fn call_codex_cli(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        codex_cli_bin: &str,
    ) -> Result<String> {
        let exec_spec = resolve_codex_exec_spec(codex_cli_bin).with_context(|| {
            format!(
                "No se encontro binario '{}' para fallback de sesion.",
                codex_cli_bin
            )
        })?;

        let cli_prompt = format!(
            "{system_prompt}\n\
             Responde estrictamente con una sola consulta SQL.\n\n\
             {user_prompt}\n"
        );

        let mut child = TokioCommand::new(&exec_spec.program)
            .args(&exec_spec.pre_args)
            .args(["exec", "--skip-git-repo-check", "--json", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| {
                format!(
                    "No se pudo iniciar 'codex exec'. Resuelto: {}",
                    exec_spec.resolved_path
                )
            })?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(cli_prompt.as_bytes())
                .await
                .context("No se pudo escribir prompt al proceso Codex CLI.")?;
        }

        let output = timeout(Duration::from_secs(180), child.wait_with_output())
            .await
            .map_err(|error: Elapsed| anyhow!("Timeout ejecutando codex exec: {error}"))?
            .context("Error esperando salida de codex exec.")?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            return Err(anyhow!(
                "Fallo codex exec (exit {}): {}",
                output.status.code().unwrap_or(-1),
                if stderr.trim().is_empty() {
                    "sin stderr".to_string()
                } else {
                    stderr.trim().to_string()
                }
            ));
        }

        let message = extract_codex_message(&stdout);
        if message.trim().is_empty() {
            return Err(anyhow!("codex exec no devolvio mensaje util."));
        }
        Ok(message)
    }

    async fn resolve_token_from_codex_auth(
        &self,
        codex_auth_path: &str,
    ) -> Result<(String, String)> {
        let auth_path = expand_tilde(codex_auth_path);
        let auth_raw = fs::read_to_string(&auth_path).with_context(|| {
            format!(
                "No existe o no se pudo leer archivo de auth de Codex: {}",
                auth_path.display()
            )
        })?;

        let auth_data: Value =
            serde_json::from_str(&auth_raw).context("Archivo auth.json de Codex invalido.")?;

        if let Some(api_key) = auth_data.get("OPENAI_API_KEY").and_then(Value::as_str) {
            let token = api_key.trim();
            if !token.is_empty() {
                return Ok((token.to_string(), "codex_openai_api_key".to_string()));
            }
        }

        if let Some(access_token) = auth_data
            .get("tokens")
            .and_then(|tokens| tokens.get("access_token"))
            .and_then(Value::as_str)
        {
            let token = access_token.trim();
            if !token.is_empty() {
                return Ok((token.to_string(), "codex_access_token".to_string()));
            }
        }

        Err(anyhow!(
            "No se encontro OPENAI_API_KEY ni access_token util en ~/.codex/auth.json."
        ))
    }

    fn resolve_config(&self, llm_patch: Option<&LlmConfigPatch>) -> EffectiveLlmConfig {
        EffectiveLlmConfig {
            openai_api_key: pick_str(
                llm_patch.and_then(|patch| patch.openai_api_key.as_ref()),
                &self.openai_api_key,
            ),
            openai_model: pick_str(
                llm_patch.and_then(|patch| patch.openai_model.as_ref()),
                &self.openai_model,
            ),
            codex_session_path: pick_str(
                llm_patch.and_then(|patch| patch.codex_session_path.as_ref()),
                &self.codex_session_path,
            ),
            codex_auth_path: pick_str(
                llm_patch.and_then(|patch| patch.codex_auth_path.as_ref()),
                &self.codex_auth_path,
            ),
            codex_cli_bin: pick_str(
                llm_patch.and_then(|patch| patch.codex_cli_bin.as_ref()),
                &self.codex_cli_bin,
            ),
        }
    }
}

fn extract_sql(text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    if let Some(captures) = CODE_BLOCK_PATTERN.captures(text) {
        if let Some(first_group) = captures.get(1) {
            return first_group
                .as_str()
                .trim()
                .trim_end_matches(';')
                .to_string();
        }
    }
    text.trim().trim_end_matches(';').to_string()
}

fn extract_codex_message(stdout: &str) -> String {
    let mut last_text = String::new();
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };

        if event.get("type").and_then(Value::as_str) != Some("item.completed") {
            continue;
        }
        let Some(item) = event.get("item") else {
            continue;
        };
        if item.get("type").and_then(Value::as_str) != Some("agent_message") {
            continue;
        }
        if let Some(text) = item.get("text").and_then(Value::as_str) {
            if !text.trim().is_empty() {
                last_text = text.trim().to_string();
            }
        }
    }
    last_text
}

fn load_codex_context(session_path: &str) -> String {
    let path = expand_tilde(session_path);
    if !path.exists() {
        return String::new();
    }

    match fs::read_to_string(path) {
        Ok(content) => content.chars().take(4000).collect(),
        Err(_) => String::new(),
    }
}

fn inspect_codex_auth_token_kind(auth_path: &Path) -> String {
    let Ok(auth_raw) = fs::read_to_string(auth_path) else {
        return "none".to_string();
    };
    let Ok(auth_data) = serde_json::from_str::<Value>(&auth_raw) else {
        return "invalid".to_string();
    };

    if auth_data
        .get("OPENAI_API_KEY")
        .and_then(Value::as_str)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        return "OPENAI_API_KEY".to_string();
    }

    if auth_data
        .get("tokens")
        .and_then(|tokens| tokens.get("access_token"))
        .and_then(Value::as_str)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        return "access_token".to_string();
    }

    "none".to_string()
}

fn resolve_codex_exec_spec(command: &str) -> Result<CodexExecSpec> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("CODEX_CLI_BIN esta vacio."));
    }

    let direct_path = expand_tilde(trimmed);
    if direct_path.exists() {
        return build_exec_spec_from_path(direct_path);
    }

    if cfg!(windows) {
        let candidates = windows_where_candidates(trimmed);
        if let Some(best) = pick_windows_executable_candidate(&candidates) {
            return build_exec_spec_from_path(best);
        }
    }

    let resolved =
        which::which(trimmed).with_context(|| format!("No se encontro '{trimmed}' en PATH."))?;
    build_exec_spec_from_path(resolved)
}

fn build_exec_spec_from_path(path: PathBuf) -> Result<CodexExecSpec> {
    let resolved_path = path.to_string_lossy().to_string();
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if cfg!(windows) {
        if ext == "ps1" {
            return Ok(CodexExecSpec {
                program: "powershell".to_string(),
                pre_args: vec![
                    "-NoProfile".to_string(),
                    "-ExecutionPolicy".to_string(),
                    "Bypass".to_string(),
                    "-File".to_string(),
                    resolved_path.clone(),
                ],
                resolved_path,
            });
        }
        if ext == "cmd" || ext == "bat" {
            return Ok(CodexExecSpec {
                program: "cmd".to_string(),
                pre_args: vec!["/C".to_string(), resolved_path.clone()],
                resolved_path,
            });
        }
        if ext.is_empty() {
            return Err(anyhow!(
                "Ruta de codex sin extension ejecutable en Windows: {}. Usa .cmd o .exe.",
                resolved_path
            ));
        }
    }

    Ok(CodexExecSpec {
        program: resolved_path.clone(),
        pre_args: Vec::new(),
        resolved_path,
    })
}

fn windows_where_candidates(command: &str) -> Vec<PathBuf> {
    let output = StdCommand::new("where").arg(command).output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn pick_windows_executable_candidate(candidates: &[PathBuf]) -> Option<PathBuf> {
    fn rank(path: &Path) -> usize {
        let ext = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "cmd" => 0,
            "exe" => 1,
            "bat" => 2,
            "ps1" => 3,
            "com" => 4,
            _ => 99,
        }
    }

    candidates
        .iter()
        .filter(|path| path.exists())
        .min_by_key(|path| rank(path))
        .cloned()
}

fn pick_str(candidate: Option<&String>, fallback: &str) -> String {
    match candidate {
        Some(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => fallback.to_string(),
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if path == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(path));
    }

    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }

    PathBuf::from(path)
}
