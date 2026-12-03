use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_shell::{
    process::{Command as ShellCommand, CommandChild, CommandEvent},
    ShellExt,
};

/// Estado compartido del panel de OpenCode embebido.
///
/// El binario de OpenCode se ejecuta como *sidecar* de Tauri. Solo puede haber
/// una respuesta en curso a la vez; `child` guarda el proceso para poder
/// cancelarlo desde la interfaz.
pub struct OpencodeState {
    child: Mutex<Option<CommandChild>>,
    cancelado: AtomicBool,
    workspace: PathBuf,
}

impl OpencodeState {
    pub fn new(workspace: PathBuf) -> Self {
        Self {
            child: Mutex::new(None),
            cancelado: AtomicBool::new(false),
            workspace,
        }
    }

    /// Detiene el proceso de OpenCode al cerrar la aplicación.
    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.take() {
                let _ = child.kill();
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OpencodeDone {
    pub session_id: Option<String>,
    pub code: Option<i32>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SesionOpencode {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub updated: i64,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub directory: String,
}

fn sidecar(app: &AppHandle, workspace: &Path) -> Result<ShellCommand, String> {
    app.shell()
        .sidecar("boeinspector-opencode")
        .map(|cmd| {
            cmd.current_dir(workspace)
                .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
                .env("NO_COLOR", "1")
                .set_process_group(true)
                .kill_on_drop(true)
        })
        .map_err(|e| format!("No se encontró el binario de OpenCode: {e}"))
}

fn limpio(valor: Option<String>) -> Option<String> {
    valor
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn titulo_sesion(prompt: &str, contexto: &str) -> String {
    let base = if !prompt.trim().is_empty() {
        prompt
    } else {
        contexto
    };
    let linea = base
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("BOE Inspector")
        .trim();
    let recortado: String = linea.chars().take(64).collect();
    if recortado.is_empty() {
        "BOE Inspector".to_string()
    } else {
        recortado
    }
}

fn salida_texto(output: &tauri_plugin_shell::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn error_salida(output: &tauri_plugin_shell::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.is_empty() {
        format!("OpenCode terminó con código {:?}", output.status.code())
    } else {
        stderr
    }
}

/// Lanza un mensaje en OpenCode y transmite los eventos NDJSON a la interfaz.
#[tauri::command]
pub fn opencode_run(
    app: AppHandle,
    state: State<'_, OpencodeState>,
    prompt: String,
    session_id: Option<String>,
    model: Option<String>,
    agent: Option<String>,
    auto: bool,
    contexto: Option<String>,
) -> Result<(), String> {
    let prompt = prompt.trim().to_string();
    let contexto = contexto.unwrap_or_default();

    if prompt.is_empty() && contexto.trim().is_empty() {
        return Err("Escribe un mensaje o selecciona una norma para analizar.".to_string());
    }

    std::fs::create_dir_all(&state.workspace).map_err(|e| e.to_string())?;

    let mut args: Vec<String> = vec![
        "run".to_string(),
        "--standalone".to_string(),
        "--format".to_string(),
        "json".to_string(),
    ];

    if auto {
        args.push("--auto".to_string());
    }

    if let Some(model) = limpio(model) {
        args.push("--model".to_string());
        args.push(model);
    }

    if let Some(agent) = limpio(agent) {
        args.push("--agent".to_string());
        args.push(agent);
    }

    match limpio(session_id) {
        Some(id) => {
            args.push("--session".to_string());
            args.push(id);
        }
        None => {
            args.push("--title".to_string());
            args.push(titulo_sesion(&prompt, &contexto));
        }
    }

    if !contexto.trim().is_empty() {
        let ruta = state.workspace.join("norma-contexto.txt");
        std::fs::write(&ruta, &contexto).map_err(|e| e.to_string())?;
        args.push("--file".to_string());
        args.push(ruta.to_string_lossy().to_string());
    }

    args.push("--".to_string());
    if prompt.is_empty() {
        args.push("Analiza el documento adjunto y explícamelo en lenguaje llano.".to_string());
    } else {
        args.push(prompt);
    }

    let mut guard = state
        .child
        .lock()
        .map_err(|_| "El estado de OpenCode no está disponible.".to_string())?;
    if guard.is_some() {
        return Err(
            "OpenCode ya está respondiendo. Espera o cancela la respuesta actual.".to_string(),
        );
    }

    let (mut rx, child) = sidecar(&app, &state.workspace)?
        .args(args)
        .spawn()
        .map_err(|e| format!("No se pudo iniciar OpenCode: {e}"))?;

    *guard = Some(child);
    state.cancelado.store(false, Ordering::SeqCst);
    drop(guard);

    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut session_id: Option<String> = None;

        while let Some(event) = rx.recv().await {
            match event {
                CommandEvent::Stdout(bytes) => {
                    let linea = String::from_utf8_lossy(&bytes).trim().to_string();
                    if linea.is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<Value>(&linea) {
                        Ok(valor) => {
                            if let Some(sid) = valor.get("sessionID").and_then(Value::as_str) {
                                session_id = Some(sid.to_string());
                            }
                            let _ = app_handle.emit("opencode-event", valor);
                        }
                        Err(_) => {
                            let _ = app_handle.emit("opencode-log", linea);
                        }
                    }
                }
                CommandEvent::Stderr(bytes) => {
                    let linea = String::from_utf8_lossy(&bytes).trim().to_string();
                    if !linea.is_empty() {
                        let _ = app_handle.emit("opencode-log", linea);
                    }
                }
                CommandEvent::Error(error) => {
                    let _ = app_handle.emit("opencode-error", error);
                }
                CommandEvent::Terminated(payload) => {
                    let estado = app_handle.state::<OpencodeState>();
                    let cancelado = estado.cancelado.swap(false, Ordering::SeqCst);
                    if let Ok(mut guard) = estado.child.lock() {
                        *guard = None;
                    }
                    let _ = app_handle.emit(
                        "opencode-done",
                        OpencodeDone {
                            session_id: session_id.clone(),
                            code: payload.code,
                            cancelled: cancelado,
                        },
                    );
                }
                _ => {}
            }
        }
    });

    Ok(())
}

/// Cancela la respuesta en curso (mata el proceso y su grupo).
#[tauri::command]
pub fn opencode_cancel(state: State<'_, OpencodeState>) -> Result<(), String> {
    let child = {
        let mut guard = state
            .child
            .lock()
            .map_err(|_| "El estado de OpenCode no está disponible.".to_string())?;
        state.cancelado.store(true, Ordering::SeqCst);
        guard.take()
    };

    if let Some(child) = child {
        let _ = child.kill();
    }

    Ok(())
}

/// Lista los modelos disponibles en la instalación de OpenCode.
#[tauri::command]
pub async fn opencode_models(
    app: AppHandle,
    state: State<'_, OpencodeState>,
) -> Result<Vec<String>, String> {
    let output = sidecar(&app, &state.workspace)?
        .args(["models", "--standalone"])
        .output()
        .await
        .map_err(|e| format!("No se pudieron listar los modelos: {e}"))?;

    let texto = salida_texto(&output);
    let modelos: Vec<String> = texto
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.contains('/'))
        .map(str::to_string)
        .collect();

    if modelos.is_empty() {
        return Err(error_salida(&output));
    }

    Ok(modelos)
}

/// Lista las sesiones del espacio de trabajo de la app.
#[tauri::command]
pub async fn opencode_sessions(
    app: AppHandle,
    state: State<'_, OpencodeState>,
) -> Result<Vec<SesionOpencode>, String> {
    let output = sidecar(&app, &state.workspace)?
        .args([
            "session",
            "list",
            "--standalone",
            "--format",
            "json",
            "-n",
            "50",
        ])
        .output()
        .await
        .map_err(|e| format!("No se pudieron listar las sesiones: {e}"))?;

    let texto = salida_texto(&output);
    if texto.is_empty() {
        return Ok(Vec::new());
    }

    serde_json::from_str::<Vec<SesionOpencode>>(&texto)
        .map_err(|e| format!("Respuesta inesperada de OpenCode: {e}"))
}

/// Exporta una sesión completa (mensajes y herramientas) como JSON.
#[tauri::command]
pub async fn opencode_session_export(
    app: AppHandle,
    state: State<'_, OpencodeState>,
    session_id: String,
) -> Result<Value, String> {
    let output = sidecar(&app, &state.workspace)?
        .args(["session", "export", &session_id, "--standalone"])
        .output()
        .await
        .map_err(|e| format!("No se pudo cargar la sesión: {e}"))?;

    let texto = salida_texto(&output);
    if texto.is_empty() {
        return Err(error_salida(&output));
    }

    serde_json::from_str::<Value>(&texto)
        .map_err(|e| format!("Respuesta inesperada de OpenCode: {e}"))
}

/// Estado de autenticación de OpenCode (proveedores conectados).
#[tauri::command]
pub async fn opencode_auth(
    app: AppHandle,
    state: State<'_, OpencodeState>,
) -> Result<Value, String> {
    let output = sidecar(&app, &state.workspace)?
        .args(["auth", "list", "--standalone", "--format", "json"])
        .output()
        .await
        .map_err(|e| format!("No se pudo consultar la autenticación: {e}"))?;

    let texto = salida_texto(&output);
    if texto.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }

    serde_json::from_str::<Value>(&texto)
        .map_err(|e| format!("Respuesta inesperada de OpenCode: {e}"))
}

/// Versión del binario de OpenCode embebido.
#[tauri::command]
pub async fn opencode_version(
    app: AppHandle,
    state: State<'_, OpencodeState>,
) -> Result<String, String> {
    let output = sidecar(&app, &state.workspace)?
        .arg("--version")
        .output()
        .await
        .map_err(|e| format!("No se pudo leer la versión de OpenCode: {e}"))?;

    let texto = salida_texto(&output);
    if texto.is_empty() {
        return Err(error_salida(&output));
    }
    Ok(texto)
}
