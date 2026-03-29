"use strict";
const elements = {
    dbType: document.getElementById("db-type"),
    sqliteFields: document.getElementById("sqlite-fields"),
    postgresFields: document.getElementById("postgres-fields"),
    sqlitePath: document.getElementById("sqlite-path"),
    pgHost: document.getElementById("pg-host"),
    pgPort: document.getElementById("pg-port"),
    pgDb: document.getElementById("pg-db"),
    pgUser: document.getElementById("pg-user"),
    pgPassword: document.getElementById("pg-password"),
    llmProvider: document.getElementById("llm-provider"),
    llmOpenAiKey: document.getElementById("llm-openai-key"),
    llmOpenAiModel: document.getElementById("llm-openai-model"),
    llmCodexCliBin: document.getElementById("llm-codex-cli-bin"),
    llmSessionPath: document.getElementById("llm-session-path"),
    llmAuthPath: document.getElementById("llm-auth-path"),
    llmOllamaBaseUrl: document.getElementById("llm-ollama-base-url"),
    llmOllamaModel: document.getElementById("llm-ollama-model"),
    llmLlamaBaseUrl: document.getElementById("llm-llama-base-url"),
    llmLlamaModel: document.getElementById("llm-llama-model"),
    llmGroupOpenai: document.getElementById("llm-group-openai"),
    llmGroupCodex: document.getElementById("llm-group-codex"),
    llmGroupOllama: document.getElementById("llm-group-ollama"),
    llmGroupLlama: document.getElementById("llm-group-llama"),
    llmReadyPill: document.getElementById("llm-ready-pill"),
    llmStatusText: document.getElementById("llm-status-text"),
    btnImportCodex: document.getElementById("btn-import-codex"),
    btnTest: document.getElementById("btn-test"),
    btnTables: document.getElementById("btn-tables"),
    tableCount: document.getElementById("table-count"),
    tablesList: document.getElementById("tables-list"),
    chatForm: document.getElementById("chat-form"),
    chatInput: document.getElementById("chat-input"),
    chatLog: document.getElementById("chat-log"),
    resultBox: document.getElementById("result-box"),
    statusPill: document.getElementById("status-pill"),
    btnSend: document.getElementById("btn-send")
};
boot();
function boot() {
    elements.dbType.addEventListener("change", toggleDbFields);
    elements.llmProvider.addEventListener("change", toggleLlmProviderFields);
    elements.btnImportCodex.addEventListener("click", onImportLlmSession);
    elements.btnTest.addEventListener("click", onTestConnection);
    elements.btnTables.addEventListener("click", onListTables);
    elements.chatForm.addEventListener("submit", onSendMessage);
    loadLlmConfigFromStorage();
    toggleDbFields();
    toggleLlmProviderFields();
    addBubble("assistant", "Servicio listo. Configura la base de datos y escribe una consulta en lenguaje natural.");
}
function toggleDbFields() {
    const isSqlite = elements.dbType.value === "sqlite";
    elements.sqliteFields.classList.toggle("hidden", !isSqlite);
    elements.postgresFields.classList.toggle("hidden", isSqlite);
}
function toggleLlmProviderFields() {
    const provider = elements.llmProvider.value;
    const isAuto = provider === "auto";
    elements.llmGroupOpenai.classList.toggle("hidden", !(isAuto || provider === "openai"));
    elements.llmGroupCodex.classList.toggle("hidden", !(isAuto || provider === "codex"));
    elements.llmGroupOllama.classList.toggle("hidden", !(isAuto || provider === "ollama"));
    elements.llmGroupLlama.classList.toggle("hidden", !(isAuto || provider === "llama_server"));
}
async function onImportLlmSession(event) {
    event.preventDefault();
    elements.btnImportCodex.disabled = true;
    setLlmStatusPill("status-working", "Validando...");
    try {
        const llmConfig = getLlmConfig();
        const response = await apiPost("/api/llm/import", {
            llm_config: llmConfig
        });
        if (!response.success) {
            throw new Error(response.error || "No se pudo importar la sesion.");
        }
        renderLlmStatus(response.status);
        saveLlmConfigToStorage(llmConfig);
        addBubble("assistant", response.status?.ready
            ? "Sesion LLM importada y validada."
            : "Sesion importada, pero faltan componentes. Revisa el panel.");
    }
    catch (error) {
        setLlmStatusPill("status-error", "Error");
        elements.llmStatusText.textContent = String(error.message || error);
        addBubble("error", String(error.message || error));
    }
    finally {
        elements.btnImportCodex.disabled = false;
    }
}
async function onTestConnection(event) {
    event.preventDefault();
    setStatus("working", "Probando...");
    elements.btnTest.disabled = true;
    try {
        const response = await apiPost("/api/test_connection", {
            db_config: getDbConfig()
        });
        if (!response.success) {
            throw new Error(response.error || "No se pudo validar la conexion.");
        }
        setStatus("ok", "Conexion OK");
        addBubble("assistant", "Conexion validada correctamente.");
    }
    catch (error) {
        setStatus("error", "Error");
        addBubble("error", String(error.message || error));
    }
    finally {
        elements.btnTest.disabled = false;
    }
}
async function onListTables(event) {
    event.preventDefault();
    setStatus("working", "Leyendo tablas...");
    elements.btnTables.disabled = true;
    try {
        const response = await apiPost("/api/list_tables", {
            db_config: getDbConfig()
        });
        if (!response.success) {
            throw new Error(response.error || "No se pudo leer tablas.");
        }
        renderTables(response.tables || []);
        setStatus("ok", "Tablas actualizadas");
    }
    catch (error) {
        setStatus("error", "Error");
        addBubble("error", String(error.message || error));
    }
    finally {
        elements.btnTables.disabled = false;
    }
}
async function onSendMessage(event) {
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
        const response = await apiPost("/api/chat", {
            message,
            db_config: getDbConfig(),
            llm_config: getLlmConfig()
        });
        if (!response.success) {
            throw new Error(response.error || "No se pudo ejecutar la consulta.");
        }
        const summary = `${response.summary || "Consulta ejecutada"}\nArchivo CSV: ${response.csv_path || ""}`;
        addBubble("assistant", summary);
        renderResult(response);
        setStatus("ok", "Listo");
    }
    catch (error) {
        setStatus("error", "Error");
        addBubble("error", String(error.message || error));
    }
    finally {
        elements.btnSend.disabled = false;
    }
}
function getDbConfig() {
    const dbType = elements.dbType.value;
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
function getLlmConfig() {
    return {
        llm_provider: elements.llmProvider.value,
        openai_api_key: elements.llmOpenAiKey.value.trim(),
        openai_model: elements.llmOpenAiModel.value.trim(),
        codex_cli_bin: elements.llmCodexCliBin.value.trim(),
        codex_session_path: elements.llmSessionPath.value.trim(),
        codex_auth_path: elements.llmAuthPath.value.trim(),
        ollama_base_url: elements.llmOllamaBaseUrl.value.trim(),
        ollama_model: elements.llmOllamaModel.value.trim(),
        llama_server_base_url: elements.llmLlamaBaseUrl.value.trim(),
        llama_server_model: elements.llmLlamaModel.value.trim()
    };
}
function renderLlmStatus(status) {
    if (!status) {
        setLlmStatusPill("status-error", "Error");
        elements.llmStatusText.textContent = "No se recibio estado LLM.";
        return;
    }
    setLlmStatusPill(status.ready ? "status-ok" : "status-error", status.ready ? "Listo" : "Incompleto");
    const notes = Array.isArray(status.notes) ? status.notes : [];
    const detail = [
        `Provider: ${status.effective_provider || "auto"}`,
        status.effective_model ? `Model: ${status.effective_model}` : "",
        `CLI: ${status.codex_cli_available ? "OK" : "No"}`,
        `Auth: ${status.auth_path_exists ? "OK" : "No"}`,
        `Session: ${status.session_path_exists ? "OK" : "No"}`,
        `Token auth: ${status.auth_token_kind}`,
        `Ollama: ${status.ollama_configured ? "OK" : "No"}`,
        `llama-server: ${status.llama_server_configured ? "OK" : "No"}`,
        status.effective_ollama_model
            ? `Ollama model: ${status.effective_ollama_model}`
            : "",
        status.effective_llama_server_model
            ? `llama model: ${status.effective_llama_server_model}`
            : "",
        ...notes
    ].filter((part) => part.length > 0);
    elements.llmStatusText.textContent = detail.join(" | ");
}
function setLlmStatusPill(className, text) {
    elements.llmReadyPill.textContent = text;
    elements.llmReadyPill.classList.remove("status-idle", "status-working", "status-ok", "status-error");
    elements.llmReadyPill.classList.add(className);
}
function loadLlmConfigFromStorage() {
    try {
        const raw = localStorage.getItem("clientemcp_llm_config");
        if (!raw) {
            setLlmDefaults();
            return;
        }
        const parsed = JSON.parse(raw);
        elements.llmProvider.value = parsed.llm_provider || "auto";
        elements.llmCodexCliBin.value = parsed.codex_cli_bin || "codex";
        elements.llmSessionPath.value = parsed.codex_session_path || ".codex/session.md";
        elements.llmAuthPath.value = parsed.codex_auth_path || "~/.codex/auth.json";
        elements.llmOpenAiKey.value = parsed.openai_api_key || "";
        elements.llmOpenAiModel.value = parsed.openai_model || "gpt-5.4-mini";
        elements.llmOllamaBaseUrl.value = parsed.ollama_base_url || "http://127.0.0.1:11434";
        elements.llmOllamaModel.value = parsed.ollama_model || "";
        elements.llmLlamaBaseUrl.value =
            parsed.llama_server_base_url || "http://127.0.0.1:8080";
        elements.llmLlamaModel.value = parsed.llama_server_model || "";
        toggleLlmProviderFields();
    }
    catch {
        setLlmDefaults();
    }
}
function setLlmDefaults() {
    elements.llmProvider.value = "auto";
    elements.llmCodexCliBin.value = "codex";
    elements.llmSessionPath.value = ".codex/session.md";
    elements.llmAuthPath.value = "~/.codex/auth.json";
    elements.llmOpenAiKey.value = "";
    elements.llmOpenAiModel.value = "gpt-5.4-mini";
    elements.llmOllamaBaseUrl.value = "http://127.0.0.1:11434";
    elements.llmOllamaModel.value = "";
    elements.llmLlamaBaseUrl.value = "http://127.0.0.1:8080";
    elements.llmLlamaModel.value = "";
    toggleLlmProviderFields();
}
function saveLlmConfigToStorage(llmConfig) {
    try {
        localStorage.setItem("clientemcp_llm_config", JSON.stringify(llmConfig));
    }
    catch {
        // no-op
    }
}
function renderTables(tables) {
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
function renderResult(data) {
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
    ${columns.length
        ? `<div class="table-wrap">${renderTable(columns, previewRows)}</div>`
        : "<p class='muted'>La consulta no devolvio columnas.</p>"}
  `;
}
function renderTable(columns, rows) {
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
function toCell(value) {
    if (value === null || value === undefined) {
        return "";
    }
    if (typeof value === "object") {
        try {
            return JSON.stringify(value);
        }
        catch {
            return "[object]";
        }
    }
    return String(value);
}
function addBubble(kind, text) {
    const el = document.createElement("article");
    el.className = `bubble ${kind}`;
    el.textContent = text;
    elements.chatLog.appendChild(el);
    elements.chatLog.scrollTop = elements.chatLog.scrollHeight;
}
function setStatus(kind, text) {
    elements.statusPill.textContent = text;
    elements.statusPill.classList.remove("status-idle", "status-working", "status-ok", "status-error");
    elements.statusPill.classList.add(kind === "working"
        ? "status-working"
        : kind === "ok"
            ? "status-ok"
            : kind === "error"
                ? "status-error"
                : "status-idle");
}
async function apiPost(url, payload) {
    const response = await fetch(url, {
        method: "POST",
        headers: {
            "Content-Type": "application/json"
        },
        body: JSON.stringify(payload)
    });
    const data = (await response.json().catch(() => ({})));
    if (!response.ok) {
        throw new Error(data.error || `HTTP ${response.status}`);
    }
    return data;
}
function escapeHtml(text) {
    return text
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;")
        .replace(/'/g, "&#039;");
}
