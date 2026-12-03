use crate::db::{AnalisisIa, NormaDetalle};
use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Clone)]
pub struct ConfigLlm {
    pub proveedor: String, // "ollama" | "openai"
    pub endpoint: String,  // ej. "http://localhost:11434" o "https://api.openai.com/v1"
    pub modelo: String,    // ej. "qwen2.5:7b" o "gpt-4o-mini"
    pub api_key: Option<String>,
}

#[derive(Serialize)]
struct OpenAiRequest<'a> {
    model: &'a str,
    messages: Vec<Message<'a>>,
    temperature: f32,
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'a str,
    content: String,
}

#[derive(Serialize)]
struct OllamaRequest<'a> {
    model: &'a str,
    messages: Vec<Message<'a>>,
    stream: bool,
    format: &'a str,
}

fn recortar_texto_inteligente(texto: &str, max_chars: usize) -> String {
    if texto.chars().count() <= max_chars {
        return texto.to_string();
    }
    let inicio: String = texto.chars().take(max_chars - 3000).collect();
    let total = texto.chars().count();
    let final_parte: String = texto.chars().skip(total.saturating_sub(2800)).collect();
    format!(
        "{}\n\n[... ARTICULADO INTERMEDIO RECORTADO POR LONGITUD ...]\n\n{}",
        inicio, final_parte
    )
}

fn extraer_json_limpio(raw: &str) -> Result<AnalisisIa, String> {
    let trimmed = raw.trim();
    let sin_fences = if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            &trimmed[start..=end]
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    serde_json::from_str::<AnalisisIa>(sin_fences)
        .map_err(|e| format!("El modelo no devolvió JSON válido ({e}). Respuesta:\n{raw}"))
}

pub async fn analizar_norma(norma: &NormaDetalle, cfg: &ConfigLlm) -> Result<AnalisisIa, String> {
    let client = Client::new();
    let texto_preparado = recortar_texto_inteligente(&norma.texto_limpio, 24000);

    let system_prompt = r#"Eres un jurista español especialista en traducir normas del BOE a lenguaje claro para ciudadanos, autónomos y empresas. Responde ÚNICAMENTE con un objeto JSON válido con exactamente estas claves:
{
  "titulo_corto": "Titular periodístico claro de máx 15 palabras",
  "resumen_llano": "Explicación sencilla en 3-4 frases de qué cambia esta norma y por qué se aprueba.",
  "a_quien_afecta": ["Etiqueta 1", "Etiqueta 2"],
  "implicaciones_practicas": ["Cambio concreto 1 (cifras, plazos, derechos, obligaciones)", "Cambio concreto 2"],
  "entrada_en_vigor": "Cuándo entra en vigor exactamente",
  "impacto": "alto | medio | bajo"
}
Usa "alto" para leyes/decretos con impacto económico, fiscal, laboral o social general; "medio" para cambios sectoriales; "bajo" para disposiciones puramente organizativas o técnicas."#;

    let user_prompt = format!(
        "Analiza la siguiente disposición oficial del BOE:\nID: {}\nFecha: {}\nRango: {}\nOrganismo: {}\nTítulo oficial: {}\n\nTexto:\n{}",
        norma.id,
        norma.fecha_publicacion,
        norma.rango,
        norma.departamento,
        norma.titulo_oficial,
        texto_preparado
    );

    let raw_content = if cfg.proveedor == "ollama" {
        let base = cfg.endpoint.trim_end_matches('/');
        let url = format!("{base}/api/chat");
        let body = OllamaRequest {
            model: &cfg.modelo,
            messages: vec![
                Message {
                    role: "system",
                    content: system_prompt.to_string(),
                },
                Message {
                    role: "user",
                    content: user_prompt,
                },
            ],
            stream: false,
            format: "json",
        };

        let resp = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Error conectando con Ollama en {url}: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(format!("Ollama devolvió HTTP {status}: {err_txt}"));
        }

        let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        val["message"]["content"].as_str().unwrap_or("").to_string()
    } else {
        let base = cfg.endpoint.trim_end_matches('/');
        let url = format!("{base}/chat/completions");
        let api_key = cfg
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Falta la API Key para el proveedor OpenAI-compatible".to_string())?;

        let body = OpenAiRequest {
            model: &cfg.modelo,
            messages: vec![
                Message {
                    role: "system",
                    content: system_prompt.to_string(),
                },
                Message {
                    role: "user",
                    content: user_prompt,
                },
            ],
            temperature: 0.2,
        };

        let resp = client
            .post(&url)
            .bearer_auth(api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Error conectando con API LLM: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(format!("API LLM devolvió HTTP {status}: {err_txt}"));
        }

        let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        val["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };

    extraer_json_limpio(&raw_content)
}
