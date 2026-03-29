use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderValue, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    agent::DataAnalystAgent,
    models::{DbConfigPatch, LlmConfigPatch},
};

pub fn build_router(agent: Arc<DataAnalystAgent>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/assets/styles.css", get(styles))
        .route("/assets/app.js", get(app_js))
        .route("/api/health", get(health))
        .route("/api/chat", post(chat))
        .route("/api/llm/import", post(import_llm_session))
        .route("/api/test_connection", post(test_connection))
        .route("/api/list_tables", post(list_tables))
        .route("/api/schema", post(get_schema))
        .with_state(agent)
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../web/index.html"))
}

async fn styles() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/css; charset=utf-8"),
        )],
        include_str!("../web/styles.css"),
    )
        .into_response()
}

async fn app_js() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/javascript; charset=utf-8"),
        )],
        include_str!("../web/app.js"),
    )
        .into_response()
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

#[derive(Debug, Deserialize)]
struct ChatRequest {
    message: String,
    #[serde(default)]
    db_config: Option<DbConfigPatch>,
    #[serde(default)]
    llm_config: Option<LlmConfigPatch>,
}

#[derive(Debug, Deserialize, Default)]
struct DbRequest {
    #[serde(default)]
    db_config: Option<DbConfigPatch>,
}

#[derive(Debug, Deserialize, Default)]
struct LlmRequest {
    #[serde(default)]
    llm_config: Option<LlmConfigPatch>,
}

#[derive(Debug, Deserialize)]
struct SchemaRequest {
    table: String,
    #[serde(default)]
    db_config: Option<DbConfigPatch>,
}

async fn chat(
    State(agent): State<Arc<DataAnalystAgent>>,
    Json(payload): Json<ChatRequest>,
) -> Json<Value> {
    let message = payload.message.trim();
    if message.is_empty() {
        return Json(error_payload("El mensaje no puede estar vacio."));
    }

    match agent
        .run(
            message,
            payload.db_config.as_ref(),
            payload.llm_config.as_ref(),
        )
        .await
    {
        Ok(result) => Json(json!({
            "success": true,
            "summary": result.summary,
            "sql": result.sql,
            "row_count": result.row_count,
            "csv_path": result.csv_path,
            "columns": result.columns,
            "rows": result.rows,
        })),
        Err(error) => Json(error_payload(&error.to_string())),
    }
}

async fn import_llm_session(
    State(agent): State<Arc<DataAnalystAgent>>,
    Json(payload): Json<LlmRequest>,
) -> Json<Value> {
    let status = agent.inspect_llm_setup(payload.llm_config.as_ref());
    Json(json!({
        "success": true,
        "status": status,
        "message": if status.ready {
            "Configuracion LLM importada."
        } else {
            "Configuracion importada, pero faltan componentes para generar SQL."
        }
    }))
}

async fn test_connection(
    State(agent): State<Arc<DataAnalystAgent>>,
    Json(payload): Json<DbRequest>,
) -> Json<Value> {
    match agent.test_connection(payload.db_config.as_ref()).await {
        Ok(()) => Json(json!({
            "success": true,
            "message": "Conexion exitosa."
        })),
        Err(error) => Json(error_payload(&error.to_string())),
    }
}

async fn list_tables(
    State(agent): State<Arc<DataAnalystAgent>>,
    Json(payload): Json<DbRequest>,
) -> Json<Value> {
    match agent.list_tables(payload.db_config.as_ref()).await {
        Ok(tables) => Json(json!({
            "success": true,
            "tables": tables
        })),
        Err(error) => Json(error_payload(&error.to_string())),
    }
}

async fn get_schema(
    State(agent): State<Arc<DataAnalystAgent>>,
    Json(payload): Json<SchemaRequest>,
) -> Json<Value> {
    let table = payload.table.trim();
    if table.is_empty() {
        return Json(error_payload("Debes indicar una tabla."));
    }

    match agent.get_schema(table, payload.db_config.as_ref()).await {
        Ok(columns) => Json(json!({
            "success": true,
            "table": table,
            "columns": columns
        })),
        Err(error) => Json(error_payload(&error.to_string())),
    }
}

fn error_payload(message: &str) -> Value {
    json!({
        "success": false,
        "error": message
    })
}
