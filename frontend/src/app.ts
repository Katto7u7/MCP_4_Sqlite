type StatusKind = "idle" | "working" | "ok" | "error";
type BubbleKind = "user" | "assistant" | "error";
type DbType = "sqlite" | "postgres";
type TokenKind = "OPENAI_API_KEY" | "access_token" | "invalid" | "none";

interface DbConfig {
  db_type: DbType;
  sqlite_path?: string;
  postgres_host?: string;
  postgres_port?: number;
  postgres_db?: string;
  postgres_user?: string;
  postgres_password?: string;
}

interface LlmConfig {
  openai_api_key?: string;
  codex_cli_bin?: string;
  codex_session_path?: string;
  codex_auth_path?: string;
}

interface LlmStatusResponse {
  ready: boolean;
  openai_key_present: boolean;
  codex_cli_available: boolean;
  session_path_exists: boolean;
  auth_path_exists: boolean;
  auth_token_kind: TokenKind;
  notes?: string[];
}

interface ChatResponse {
  success: boolean;
  summary?: string;
  sql?: string;
  row_count?: number;
  csv_path?: string;
  columns?: string[];
  rows?: Record<string, unknown>[];
  error?: string;
}

interface GenericResponse {
  success: boolean;
  error?: string;
  tables?: string[];
}

interface ImportLlmResponse {
  success: boolean;
  error?: string;
  status?: LlmStatusResponse;
}

const elements = {
  dbType: document.getElementById("db-type") as HTMLSelectElement,
  sqliteFields: document.getElementById("sqlite-fields") as HTMLDivElement,
  postgresFields: document.getElementById("postgres-fields") as HTMLDivElement,
  sqlitePath: document.getElementById("sqlite-path") as HTMLInputElement,
  pgHost: document.getElementById("pg-host") as HTMLInputElement,
  pgPort: document.getElementById("pg-port") as HTMLInputElement,
  pgDb: document.getElementById("pg-db") as HTMLInputElement,
  pgUser: document.getElementById("pg-user") as HTMLInputElement,
  pgPassword: document.getElementById("pg-password") as HTMLInputElement,
  llmOpenAiKey: document.getElementById("llm-openai-key") as HTMLInputElement,
  llmCodexCliBin: document.getElementById("llm-codex-cli-bin") as HTMLInputElement,
  llmSessionPath: document.getElementById("llm-session-path") as HTMLInputElement,
  llmAuthPath: document.getElementById("llm-auth-path") as HTMLInputElement,
  llmReadyPill: document.getElementById("llm-ready-pill") as HTMLElement,
  llmStatusText: document.getElementById("llm-status-text") as HTMLElement,
  btnImportCodex: document.getElementById("btn-import-codex") as HTMLButtonElement,
  btnTest: document.getElementById("btn-test") as HTMLButtonElement,
  btnTables: document.getElementById("btn-tables") as HTMLButtonElement,
  tableCount: document.getElementById("table-count") as HTMLSpanElement,
  tablesList: document.getElementById("tables-list") as HTMLUListElement,
  chatForm: document.getElementById("chat-form") as HTMLFormElement,
  chatInput: document.getElementById("chat-input") as HTMLTextAreaElement,
  chatLog: document.getElementById("chat-log") as HTMLElement,
  resultBox: document.getElementById("result-box") as HTMLElement,
  statusPill: document.getElementById("status-pill") as HTMLElement,
  btnSend: document.getElementById("btn-send") as HTMLButtonElement
};

boot();

function boot(): void {
  elements.dbType.addEventListener("change", toggleDbFields);
  elements.btnImportCodex.addEventListener("click", onImportLlmSession);
  elements.btnTest.addEventListener("click", onTestConnection);
  elements.btnTables.addEventListener("click", onListTables);
  elements.chatForm.addEventListener("submit", onSendMessage);

  loadLlmConfigFromStorage();
  toggleDbFields();

  addBubble(
    "assistant",
    "Servicio listo. Configura la base de datos y escribe una consulta en lenguaje natural."
  );
}

function toggleDbFields(): void {
  const isSqlite = elements.dbType.value === "sqlite";
  elements.sqliteFields.classList.toggle("hidden", !isSqlite);
  elements.postgresFields.classList.toggle("hidden", isSqlite);
}

async function onImportLlmSession(event: Event): Promise<void> {
  event.preventDefault();
  elements.btnImportCodex.disabled = true;
  setLlmStatusPill("status-working", "Validando...");

  try {
    const llmConfig = getLlmConfig();
    const response = await apiPost<ImportLlmResponse>("/api/llm/import", {
      llm_config: llmConfig
    });
    if (!response.success) {
      throw new Error(response.error || "No se pudo importar la sesion.");
    }

    renderLlmStatus(response.status);
    saveLlmConfigToStorage(llmConfig);
    addBubble(
      "assistant",
      response.status?.ready
        ? "Sesion LLM importada y validada."
        : "Sesion importada, pero faltan componentes. Revisa el panel."
    );
  } catch (error) {
    setLlmStatusPill("status-error", "Error");
    elements.llmStatusText.textContent = String((error as Error).message || error);
    addBubble("error", String((error as Error).message || error));
  } finally {
    elements.btnImportCodex.disabled = false;
  }
}

async function onTestConnection(event: Event): Promise<void> {
  event.preventDefault();
  setStatus("working", "Probando...");
  elements.btnTest.disabled = true;
  try {
    const response = await apiPost<GenericResponse>("/api/test_connection", {
      db_config: getDbConfig()
    });
    if (!response.success) {
      throw new Error(response.error || "No se pudo validar la conexion.");
    }
    setStatus("ok", "Conexion OK");
    addBubble("assistant", "Conexion validada correctamente.");
  } catch (error) {
    setStatus("error", "Error");
    addBubble("error", String((error as Error).message || error));
  } finally {
    elements.btnTest.disabled = false;
  }
}

async function onListTables(event: Event): Promise<void> {
  event.preventDefault();
  setStatus("working", "Leyendo tablas...");
  elements.btnTables.disabled = true;
  try {
    const response = await apiPost<GenericResponse>("/api/list_tables", {
      db_config: getDbConfig()
    });
    if (!response.success) {
      throw new Error(response.error || "No se pudo leer tablas.");
    }
    renderTables(response.tables || []);
    setStatus("ok", "Tablas actualizadas");
  } catch (error) {
    setStatus("error", "Error");
    addBubble("error", String((error as Error).message || error));
  } finally {
    elements.btnTables.disabled = false;
  }
}

async function onSendMessage(event: Event): Promise<void> {
  event.preventDefault();
  const message = elements.chatInput.value.trim();
  if (!message) {
    return;
  }

  addBubble("user", message);
  elements.chatInput.value = "";
  setStatus("working", "Generando SQL...");
  elements.btnSend.disabled = true;

  try {
    const response = await apiPost<ChatResponse>("/api/chat", {
      message,
      db_config: getDbConfig(),
      llm_config: getLlmConfig()
    });
    if (!response.success) {
      throw new Error(response.error || "No se pudo ejecutar la consulta.");
    }

    const summary = `${response.summary || "Consulta ejecutada"}\nArchivo CSV: ${
      response.csv_path || ""
    }`;
    addBubble("assistant", summary);
    renderResult(response);
    setStatus("ok", "Listo");
  } catch (error) {
    setStatus("error", "Error");
    addBubble("error", String((error as Error).message || error));
  } finally {
    elements.btnSend.disabled = false;
  }
}

function getDbConfig(): DbConfig {
  const dbType = elements.dbType.value as DbType;
  if (dbType === "sqlite") {
    return {
      db_type: "sqlite",
      sqlite_path: elements.sqlitePath.value.trim()
    };
  }

  const postgresPort = Number(elements.pgPort.value);
  return {
    db_type: "postgres",
    postgres_host: elements.pgHost.value.trim(),
    postgres_port: Number.isFinite(postgresPort) ? postgresPort : undefined,
    postgres_db: elements.pgDb.value.trim(),
    postgres_user: elements.pgUser.value.trim(),
    postgres_password: elements.pgPassword.value
  };
}

function getLlmConfig(): LlmConfig {
  return {
    openai_api_key: elements.llmOpenAiKey.value.trim(),
    codex_cli_bin: elements.llmCodexCliBin.value.trim(),
    codex_session_path: elements.llmSessionPath.value.trim(),
    codex_auth_path: elements.llmAuthPath.value.trim()
  };
}

function renderLlmStatus(status?: LlmStatusResponse): void {
  if (!status) {
    setLlmStatusPill("status-error", "Error");
    elements.llmStatusText.textContent = "No se recibio estado LLM.";
    return;
  }

  setLlmStatusPill(status.ready ? "status-ok" : "status-error", status.ready ? "Listo" : "Incompleto");

  const notes = Array.isArray(status.notes) ? status.notes : [];
  const detail = [
    `CLI: ${status.codex_cli_available ? "OK" : "No"}`,
    `Auth: ${status.auth_path_exists ? "OK" : "No"}`,
    `Session: ${status.session_path_exists ? "OK" : "No"}`,
    `Token auth: ${status.auth_token_kind}`,
    ...notes
  ];
  elements.llmStatusText.textContent = detail.join(" | ");
}

function setLlmStatusPill(className: string, text: string): void {
  elements.llmReadyPill.textContent = text;
  elements.llmReadyPill.classList.remove("status-idle", "status-working", "status-ok", "status-error");
  elements.llmReadyPill.classList.add(className);
}

function loadLlmConfigFromStorage(): void {
  try {
    const raw = localStorage.getItem("clientemcp_llm_config");
    if (!raw) {
      setLlmDefaults();
      return;
    }
    const parsed = JSON.parse(raw) as LlmConfig;
    elements.llmCodexCliBin.value = parsed.codex_cli_bin || "codex";
    elements.llmSessionPath.value = parsed.codex_session_path || ".codex/session.md";
    elements.llmAuthPath.value = parsed.codex_auth_path || "~/.codex/auth.json";
    elements.llmOpenAiKey.value = parsed.openai_api_key || "";
  } catch {
    setLlmDefaults();
  }
}

function setLlmDefaults(): void {
  elements.llmCodexCliBin.value = "codex";
  elements.llmSessionPath.value = ".codex/session.md";
  elements.llmAuthPath.value = "~/.codex/auth.json";
  elements.llmOpenAiKey.value = "";
}

function saveLlmConfigToStorage(llmConfig: LlmConfig): void {
  try {
    localStorage.setItem("clientemcp_llm_config", JSON.stringify(llmConfig));
  } catch {
    // no-op
  }
}

function renderTables(tables: string[]): void {
  elements.tablesList.innerHTML = "";
  elements.tableCount.textContent = String(tables.length);

  if (!tables.length) {
    const li = document.createElement("li");
    li.textContent = "Sin tablas disponibles";
    elements.tablesList.appendChild(li);
    return;
  }

  for (const table of tables) {
    const li = document.createElement("li");
    li.textContent = table;
    elements.tablesList.appendChild(li);
  }
}

function renderResult(data: ChatResponse): void {
  const columns = Array.isArray(data.columns) ? data.columns : [];
  const rows = Array.isArray(data.rows) ? data.rows : [];
  const previewRows = rows.slice(0, 100);

  elements.resultBox.classList.remove("hidden");
  elements.resultBox.innerHTML = `
    <h3>Resultado</h3>
    <div class="meta-grid">
      <div class="item"><strong>Registros:</strong> ${Number(data.row_count || 0)}</div>
      <div class="item"><strong>CSV:</strong> ${escapeHtml(String(data.csv_path || ""))}</div>
    </div>
    <p class="mono">${escapeHtml(String(data.sql || ""))}</p>
    ${
      columns.length
        ? `<div class="table-wrap">${renderTable(columns, previewRows)}</div>`
        : "<p class='muted'>La consulta no devolvio columnas.</p>"
    }
  `;
}

function renderTable(columns: string[], rows: Record<string, unknown>[]): string {
  const thead = `<thead><tr>${columns
    .map((column) => `<th>${escapeHtml(column)}</th>`)
    .join("")}</tr></thead>`;
  const tbodyRows = rows
    .map((row) => {
      const cells = columns
        .map((column) => `<td>${escapeHtml(toCell(row[column]))}</td>`)
        .join("");
      return `<tr>${cells}</tr>`;
    })
    .join("");
  const tbody = `<tbody>${tbodyRows}</tbody>`;
  return `<table>${thead}${tbody}</table>`;
}

function toCell(value: unknown): string {
  if (value === null || value === undefined) {
    return "";
  }
  if (typeof value === "object") {
    try {
      return JSON.stringify(value);
    } catch {
      return "[object]";
    }
  }
  return String(value);
}

function addBubble(kind: BubbleKind, text: string): void {
  const el = document.createElement("article");
  el.className = `bubble ${kind}`;
  el.textContent = text;
  elements.chatLog.appendChild(el);
  elements.chatLog.scrollTop = elements.chatLog.scrollHeight;
}

function setStatus(kind: StatusKind, text: string): void {
  elements.statusPill.textContent = text;
  elements.statusPill.classList.remove("status-idle", "status-working", "status-ok", "status-error");
  elements.statusPill.classList.add(
    kind === "working"
      ? "status-working"
      : kind === "ok"
        ? "status-ok"
        : kind === "error"
          ? "status-error"
          : "status-idle"
  );
}

async function apiPost<T>(url: string, payload: unknown): Promise<T> {
  const response = await fetch(url, {
    method: "POST",
    headers: {
      "Content-Type": "application/json"
    },
    body: JSON.stringify(payload)
  });

  const data = (await response.json().catch(() => ({}))) as Record<string, unknown>;
  if (!response.ok) {
    throw new Error((data.error as string) || `HTTP ${response.status}`);
  }
  return data as T;
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#039;");
}
