# MCP_4_Sqlite (Rust SQL Analyst + Web UI)

Servicio en Rust que convierte preguntas en lenguaje natural a SQL, ejecuta la consulta en SQLite o PostgreSQL, y exporta resultados a CSV.

## Que hace este proyecto

- API REST con `axum`.
- UI web embebida en el binario (`web/index.html`, `web/styles.css`, `web/app.js`).
- Generacion de SQL con fallback por este orden:
1. OpenAI (`OPENAI_API_KEY`)
2. `codex exec` (CLI local)
3. Token/API key desde `~/.codex/auth.json`
- Validacion de seguridad SQL:
1. Solo `SELECT` o `WITH ... SELECT`
2. Bloqueo de keywords destructivas (`delete`, `drop`, `update`, etc.)
3. Una sola sentencia por ejecucion
4. `LIMIT` automatico si no viene en la consulta
- Exportacion de resultados a CSV en `OUTPUT_DIR`.

## Stack tecnico

- Rust 2024
- `axum`, `tokio`
- `rusqlite` (con `bundled`)
- `tokio-postgres`
- `reqwest` (OpenAI Responses API)
- Frontend TypeScript compilado a `web/app.js`

## Requisitos

- Rust estable (recomendado `1.85+` por Edition 2024)
- Cargo
- Node.js + npm (solo si quieres recompilar frontend)
- Base de datos SQLite o PostgreSQL
- Opcional: `codex` CLI instalado (si no usas `OPENAI_API_KEY`)

## Ejecucion rapida

1. Configura el archivo `.env` (ejemplo abajo).
2. Ejecuta:

```bash
cargo run
```

3. Abre en navegador:

```text
http://127.0.0.1:8787
```

## Configuracion (`.env`)

```env
SERVER_BIND_MODE=localhost
SERVER_HOST=127.0.0.1
SERVER_PORT=8787
OUTPUT_DIR=./outputs
MAX_RESULT_ROWS=1000

DB_TYPE=sqlite
SQLITE_PATH=./database.db

POSTGRES_HOST=localhost
POSTGRES_PORT=5432
POSTGRES_DB=database
POSTGRES_USER=user
POSTGRES_PASSWORD=password

OPENAI_API_KEY=
OPENAI_MODEL=gpt-5.4-mini
CODEX_SESSION_PATH=.codex/session.md
CODEX_AUTH_PATH=~/.codex/auth.json
CODEX_CLI_BIN=codex
```

`SERVER_BIND_MODE` soporta:

- `localhost`: fuerza `127.0.0.1`
- `all`: fuerza `0.0.0.0`
- `custom`: usa exactamente `SERVER_HOST`

## Uso desde la UI

1. Selecciona tipo de DB (`sqlite` o `postgres`) y credenciales.
2. Usa `Probar Conexion` y `Listar Tablas`.
3. En panel `Sesion LLM`, valida con `Importar Sesion .codex`.
4. Escribe una pregunta en el chat.
5. Recibiras:
- SQL generado
- preview de filas
- ruta absoluta del CSV exportado

## Endpoints API

- `GET /api/health`
- `POST /api/llm/import`
- `POST /api/test_connection`
- `POST /api/list_tables`
- `POST /api/schema`
- `POST /api/chat`

### Ejemplo `POST /api/chat`

```json
{
  "message": "Top 10 clientes con mas compras",
  "db_config": {
    "db_type": "sqlite",
    "sqlite_path": "./database.db"
  },
  "llm_config": {
    "openai_api_key": "sk-...",
    "codex_cli_bin": "codex",
    "codex_session_path": ".codex/session.md",
    "codex_auth_path": "~/.codex/auth.json"
  }
}
```

## Recompilar frontend (opcional)

Solo si editas `frontend/src/app.ts`:

```bash
cd frontend
npm install
npm run build
```

El build escribe directamente en `../web/app.js`.

## Estructura del proyecto

```text
src/
  main.rs            # Arranque del servidor
  web.rs             # Rutas HTTP y handlers
  agent.rs           # Orquestacion del flujo NL -> SQL -> DB -> CSV
  sql_generator.rs   # Integracion OpenAI/Codex y fallback
  db.rs              # Cliente DB, validaciones y ejecucion segura
  csv_exporter.rs    # Exportacion a CSV
  config.rs          # Lectura de .env
  models.rs          # Tipos compartidos

frontend/
  src/app.ts         # Fuente TypeScript de la UI

web/
  index.html
  styles.css
  app.js             # Artefacto servido por el backend
```

## Notas de seguridad y publicacion

- No subas credenciales reales en `.env`.
- Recomendado agregar `.env` a `.gitignore` antes de publicar.
- `target/`, `outputs/` y `frontend/node_modules/` ya estan ignorados.
