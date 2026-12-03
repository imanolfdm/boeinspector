mod boe;
mod db;
mod llm;
mod opencode;

use chrono::{Local, NaiveDate};
use db::{AnalisisIa, NormaDetalle, NormaResumenLista};
use llm::ConfigLlm;
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

struct AppState {
    pool: SqlitePool,
}

#[derive(Clone, Serialize)]
struct SyncProgress {
    fecha_actual: String,
    dias_procesados: usize,
    dias_totales: usize,
    normas_guardadas: usize,
    finalizado: bool,
    mensaje: String,
}

#[tauri::command]
async fn sincronizar_boe_desde(
    app: AppHandle,
    state: State<'_, AppState>,
    fecha_inicio: String,
    solo_leyes_y_decretos: bool,
) -> Result<String, String> {
    let inicio = NaiveDate::parse_from_str(&fecha_inicio, "%Y-%m-%d")
        .map_err(|_| "Formato de fecha inválido (usa YYYY-MM-DD)".to_string())?;
    let hoy = Local::now().date_naive();

    if inicio > hoy {
        return Err("La fecha de inicio no puede ser posterior a hoy.".to_string());
    }

    let dias_totales = (hoy - inicio).num_days() as usize + 1;
    let pool = state.pool.clone();

    tauri::async_runtime::spawn(async move {
        let client = reqwest::Client::builder()
            .user_agent("BoeInspector/0.1 (https://github.com/imanolfdm/boeinspector)")
            .build()
            .expect("No se pudo crear cliente HTTP");

        let mut fecha = inicio;
        let mut dias_procesados = 0usize;
        let mut normas_guardadas = 0usize;

        while fecha <= hoy {
            dias_procesados += 1;
            let _ = app.emit(
                "boe-sync-progress",
                SyncProgress {
                    fecha_actual: fecha.format("%Y-%m-%d").to_string(),
                    dias_procesados,
                    dias_totales,
                    normas_guardadas,
                    finalizado: false,
                    mensaje: format!("Consultando sumario del {}...", fecha.format("%d/%m/%Y")),
                },
            );

            match boe::obtener_disposiciones_generales(&client, fecha).await {
                Ok(items) => {
                    for item in items {
                        if db::norma_existe(&pool, &item.id).await.unwrap_or(false) {
                            continue;
                        }
                        if let Ok(norma) = boe::descargar_norma_xml(&client, &item, fecha).await {
                            if boe::coincide_filtro_rango(&norma.rango, solo_leyes_y_decretos) {
                                if db::guardar_norma(&pool, &norma).await.is_ok() {
                                    normas_guardadas += 1;
                                }
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                    }
                }
                Err(err) => {
                    let _ = app.emit(
                        "boe-sync-progress",
                        SyncProgress {
                            fecha_actual: fecha.format("%Y-%m-%d").to_string(),
                            dias_procesados,
                            dias_totales,
                            normas_guardadas,
                            finalizado: false,
                            mensaje: format!("Aviso en {}: {}", fecha, err),
                        },
                    );
                }
            }

            fecha = match fecha.succ_opt() {
                Some(next) => next,
                None => break,
            };
        }

        let _ = app.emit(
            "boe-sync-progress",
            SyncProgress {
                fecha_actual: hoy.format("%Y-%m-%d").to_string(),
                dias_procesados: dias_totales,
                dias_totales,
                normas_guardadas,
                finalizado: true,
                mensaje: format!(
                    "Sincronización completada. {} nuevas normas guardadas.",
                    normas_guardadas
                ),
            },
        );
    });

    Ok("Sincronización iniciada".to_string())
}

#[tauri::command]
async fn listar_normas(
    state: State<'_, AppState>,
    busqueda: Option<String>,
    rango_filtro: Option<String>,
) -> Result<Vec<NormaResumenLista>, String> {
    db::listar_normas(&state.pool, busqueda.as_deref(), rango_filtro.as_deref()).await
}

#[tauri::command]
async fn obtener_detalle_norma(
    state: State<'_, AppState>,
    id: String,
) -> Result<NormaDetalle, String> {
    db::obtener_detalle(&state.pool, &id).await
}

#[tauri::command]
async fn analizar_norma_ia(
    state: State<'_, AppState>,
    id: String,
    config: ConfigLlm,
) -> Result<AnalisisIa, String> {
    let norma = db::obtener_detalle(&state.pool, &id).await?;
    let analisis = llm::analizar_norma(&norma, &config).await?;
    db::guardar_analisis(&state.pool, &id, &analisis, &config.modelo).await?;
    Ok(analisis)
}

#[tauri::command]
async fn analizar_pendientes_lote(
    app: AppHandle,
    state: State<'_, AppState>,
    config: ConfigLlm,
    limite: i64,
) -> Result<usize, String> {
    let ids = db::listar_ids_pendientes(&state.pool, limite).await?;
    let mut procesadas = 0usize;

    for id in ids {
        if let Ok(norma) = db::obtener_detalle(&state.pool, &id).await {
            if let Ok(analisis) = llm::analizar_norma(&norma, &config).await {
                if db::guardar_analisis(&state.pool, &id, &analisis, &config.modelo)
                    .await
                    .is_ok()
                {
                    procesadas += 1;
                    let _ = app.emit("boe-ia-updated", id);
                }
            }
        }
    }

    Ok(procesadas)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("No se pudo resolver app_data_dir");
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("boeinspector.db");
            let pool = tauri::async_runtime::block_on(db::init_pool(&db_path))
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            app.manage(AppState { pool });

            let workspace = data_dir.join("opencode-workspace");
            std::fs::create_dir_all(&workspace)?;
            app.manage(opencode::OpencodeState::new(workspace));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            sincronizar_boe_desde,
            listar_normas,
            obtener_detalle_norma,
            analizar_norma_ia,
            analizar_pendientes_lote,
            opencode::opencode_run,
            opencode::opencode_cancel,
            opencode::opencode_models,
            opencode::opencode_sessions,
            opencode::opencode_session_export,
            opencode::opencode_auth,
            opencode::opencode_version
        ])
        .build(tauri::generate_context!())
        .expect("Error al construir BOE Inspector");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<opencode::OpencodeState>() {
                state.shutdown();
            }
        }
    });
}
