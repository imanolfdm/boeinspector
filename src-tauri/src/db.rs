use crate::boe::NormaCompleta;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::path::Path;

#[derive(Debug, Serialize, Clone)]
pub struct NormaResumenLista {
    pub id: String,
    pub fecha_publicacion: String,
    pub rango: String,
    pub departamento: String,
    pub titulo_oficial: String,
    pub estado_analisis: String,
    pub titulo_corto: Option<String>,
    pub resumen_llano: Option<String>,
    pub impacto: Option<String>,
    pub a_quien_afecta: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AnalisisIa {
    pub titulo_corto: String,
    pub resumen_llano: String,
    pub a_quien_afecta: Vec<String>,
    pub implicaciones_practicas: Vec<String>,
    pub entrada_en_vigor: String,
    pub impacto: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct NormaDetalle {
    pub id: String,
    pub fecha_publicacion: String,
    pub rango: String,
    pub departamento: String,
    pub titulo_oficial: String,
    pub texto_limpio: String,
    pub url_pdf: String,
    pub url_xml: String,
    pub estado_analisis: String,
    pub analisis: Option<AnalisisIa>,
    pub modelo_usado: Option<String>,
}

pub async fn init_pool(db_path: &Path) -> Result<SqlitePool, String> {
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .map_err(|e| format!("Error abriendo SQLite: {e}"))?;

    let esquema = [
        r#"
        CREATE TABLE IF NOT EXISTS normas (
            id TEXT PRIMARY KEY,
            fecha_publicacion TEXT NOT NULL,
            rango TEXT NOT NULL,
            departamento TEXT NOT NULL,
            titulo_oficial TEXT NOT NULL,
            texto_limpio TEXT NOT NULL,
            url_pdf TEXT NOT NULL,
            url_xml TEXT NOT NULL,
            estado_analisis TEXT NOT NULL DEFAULT 'pendiente',
            created_at TEXT DEFAULT CURRENT_TIMESTAMP
        );
        "#,
        r#"
        CREATE TABLE IF NOT EXISTS analisis_ia (
            norma_id TEXT PRIMARY KEY REFERENCES normas(id) ON DELETE CASCADE,
            titulo_corto TEXT NOT NULL,
            resumen_llano TEXT NOT NULL,
            a_quien_afecta_json TEXT NOT NULL,
            implicaciones_json TEXT NOT NULL,
            entrada_en_vigor TEXT NOT NULL,
            impacto TEXT NOT NULL,
            modelo_usado TEXT NOT NULL
        );
        "#,
        r#"
        CREATE VIRTUAL TABLE IF NOT EXISTS normas_fts USING fts5(
            norma_id UNINDEXED,
            titulo_oficial,
            texto_limpio,
            resumen_llano
        );
        "#,
    ];

    for sentencia in esquema {
        sqlx::query(sentencia)
            .execute(&pool)
            .await
            .map_err(|e| format!("Error inicializando esquema SQLite: {e}"))?;
    }

    Ok(pool)
}

pub async fn norma_existe(pool: &SqlitePool, id: &str) -> Result<bool, String> {
    let row = sqlx::query("SELECT 1 FROM normas WHERE id = ?1 LIMIT 1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(row.is_some())
}

pub async fn guardar_norma(pool: &SqlitePool, n: &NormaCompleta) -> Result<(), String> {
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO normas (
            id, fecha_publicacion, rango, departamento, titulo_oficial, texto_limpio, url_pdf, url_xml
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
        "#,
    )
    .bind(&n.id)
    .bind(&n.fecha_publicacion)
    .bind(&n.rango)
    .bind(&n.departamento)
    .bind(&n.titulo)
    .bind(&n.texto)
    .bind(&n.url_pdf)
    .bind(&n.url_xml)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    sqlx::query("DELETE FROM normas_fts WHERE norma_id = ?1")
        .bind(&n.id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

    sqlx::query(
        "INSERT INTO normas_fts (norma_id, titulo_oficial, texto_limpio, resumen_llano) VALUES (?1, ?2, ?3, '')",
    )
    .bind(&n.id)
    .bind(&n.titulo)
    .bind(&n.texto)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(())
}

pub async fn guardar_analisis(
    pool: &SqlitePool,
    norma_id: &str,
    analisis: &AnalisisIa,
    modelo: &str,
) -> Result<(), String> {
    let afecta_json =
        serde_json::to_string(&analisis.a_quien_afecta).unwrap_or_else(|_| "[]".into());
    let impl_json =
        serde_json::to_string(&analisis.implicaciones_practicas).unwrap_or_else(|_| "[]".into());

    sqlx::query(
        r#"
        INSERT INTO analisis_ia (
            norma_id, titulo_corto, resumen_llano, a_quien_afecta_json, implicaciones_json, entrada_en_vigor, impacto, modelo_usado
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
        ON CONFLICT(norma_id) DO UPDATE SET
            titulo_corto = excluded.titulo_corto,
            resumen_llano = excluded.resumen_llano,
            a_quien_afecta_json = excluded.a_quien_afecta_json,
            implicaciones_json = excluded.implicaciones_json,
            entrada_en_vigor = excluded.entrada_en_vigor,
            impacto = excluded.impacto,
            modelo_usado = excluded.modelo_usado
        "#,
    )
    .bind(norma_id)
    .bind(&analisis.titulo_corto)
    .bind(&analisis.resumen_llano)
    .bind(&afecta_json)
    .bind(&impl_json)
    .bind(&analisis.entrada_en_vigor)
    .bind(&analisis.impacto)
    .bind(modelo)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    sqlx::query("UPDATE normas SET estado_analisis = 'procesado' WHERE id = ?1")
        .bind(norma_id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

    sqlx::query("UPDATE normas_fts SET resumen_llano = ?1 WHERE norma_id = ?2")
        .bind(&analisis.resumen_llano)
        .bind(norma_id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

    Ok(())
}

fn sanitizar_fts(query: &str) -> Option<String> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{}\"*", w))
        .collect();

    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

pub async fn listar_normas(
    pool: &SqlitePool,
    busqueda: Option<&str>,
    rango_filtro: Option<&str>,
) -> Result<Vec<NormaResumenLista>, String> {
    let fts = busqueda.and_then(sanitizar_fts);
    let rango = rango_filtro
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "TODOS");

    let rows = if let Some(fts_query) = fts {
        sqlx::query(
            r#"
            SELECT n.id, n.fecha_publicacion, n.rango, n.departamento, n.titulo_oficial, n.estado_analisis,
                   a.titulo_corto, a.resumen_llano, a.impacto, a.a_quien_afecta_json
            FROM normas n
            INNER JOIN normas_fts ON normas_fts.norma_id = n.id
            LEFT JOIN analisis_ia a ON a.norma_id = n.id
            WHERE normas_fts MATCH ?1
              AND (?2 IS NULL OR n.rango = ?2)
            ORDER BY n.fecha_publicacion DESC, n.id DESC
            LIMIT 250
            "#,
        )
        .bind(fts_query)
        .bind(rango)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?
    } else {
        sqlx::query(
            r#"
            SELECT n.id, n.fecha_publicacion, n.rango, n.departamento, n.titulo_oficial, n.estado_analisis,
                   a.titulo_corto, a.resumen_llano, a.impacto, a.a_quien_afecta_json
            FROM normas n
            LEFT JOIN analisis_ia a ON a.norma_id = n.id
            WHERE (?1 IS NULL OR n.rango = ?1)
            ORDER BY n.fecha_publicacion DESC, n.id DESC
            LIMIT 250
            "#,
        )
        .bind(rango)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?
    };

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let afecta_raw: Option<String> = row.get("a_quien_afecta_json");
        let a_quien_afecta: Vec<String> = afecta_raw
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        out.push(NormaResumenLista {
            id: row.get("id"),
            fecha_publicacion: row.get("fecha_publicacion"),
            rango: row.get("rango"),
            departamento: row.get("departamento"),
            titulo_oficial: row.get("titulo_oficial"),
            estado_analisis: row.get("estado_analisis"),
            titulo_corto: row.get("titulo_corto"),
            resumen_llano: row.get("resumen_llano"),
            impacto: row.get("impacto"),
            a_quien_afecta,
        });
    }

    Ok(out)
}

pub async fn obtener_detalle(pool: &SqlitePool, id: &str) -> Result<NormaDetalle, String> {
    let row = sqlx::query(
        r#"
        SELECT n.id, n.fecha_publicacion, n.rango, n.departamento, n.titulo_oficial,
               n.texto_limpio, n.url_pdf, n.url_xml, n.estado_analisis,
               a.titulo_corto, a.resumen_llano, a.a_quien_afecta_json,
               a.implicaciones_json, a.entrada_en_vigor, a.impacto, a.modelo_usado
        FROM normas n
        LEFT JOIN analisis_ia a ON a.norma_id = n.id
        WHERE n.id = ?1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?
    .ok_or_else(|| format!("Norma {id} no encontrada"))?;

    let titulo_corto: Option<String> = row.get("titulo_corto");
    let analisis = if let Some(tc) = titulo_corto {
        let afecta_raw: String = row.get("a_quien_afecta_json");
        let impl_raw: String = row.get("implicaciones_json");
        Some(AnalisisIa {
            titulo_corto: tc,
            resumen_llano: row.get("resumen_llano"),
            a_quien_afecta: serde_json::from_str(&afecta_raw).unwrap_or_default(),
            implicaciones_practicas: serde_json::from_str(&impl_raw).unwrap_or_default(),
            entrada_en_vigor: row.get("entrada_en_vigor"),
            impacto: row.get("impacto"),
        })
    } else {
        None
    };

    Ok(NormaDetalle {
        id: row.get("id"),
        fecha_publicacion: row.get("fecha_publicacion"),
        rango: row.get("rango"),
        departamento: row.get("departamento"),
        titulo_oficial: row.get("titulo_oficial"),
        texto_limpio: row.get("texto_limpio"),
        url_pdf: row.get("url_pdf"),
        url_xml: row.get("url_xml"),
        estado_analisis: row.get("estado_analisis"),
        analisis,
        modelo_usado: row.get("modelo_usado"),
    })
}

pub async fn listar_ids_pendientes(pool: &SqlitePool, limite: i64) -> Result<Vec<String>, String> {
    let rows = sqlx::query(
        "SELECT id FROM normas WHERE estado_analisis != 'procesado' ORDER BY fecha_publicacion DESC LIMIT ?1",
    )
    .bind(limite)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(rows.into_iter().map(|r| r.get("id")).collect())
}
