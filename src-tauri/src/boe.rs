use chrono::NaiveDate;
use reqwest::Client;
use serde::Serialize;

#[derive(Debug, Serialize, Clone)]
pub struct SumarioItem {
    pub id: String,
    pub titulo: String,
    pub departamento: String,
    pub url_xml: String,
    pub url_pdf: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct NormaCompleta {
    pub id: String,
    pub fecha_publicacion: String,
    pub rango: String,
    pub departamento: String,
    pub titulo: String,
    pub texto: String,
    pub url_pdf: String,
    pub url_xml: String,
}

pub async fn obtener_disposiciones_generales(
    client: &Client,
    fecha: NaiveDate,
) -> Result<Vec<SumarioItem>, String> {
    let fecha_str = fecha.format("%Y%m%d").to_string();
    let url = format!(
        "https://www.boe.es/datosabiertos/api/boe/sumario/{}",
        fecha_str
    );

    let resp = client
        .get(&url)
        .header("Accept", "application/xml")
        .send()
        .await
        .map_err(|e| format!("Error de red al consultar sumario: {e}"))?;

    if resp.status().as_u16() == 404 {
        return Ok(vec![]);
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {} al consultar {}", resp.status(), url));
    }

    let xml_text = resp.text().await.map_err(|e| e.to_string())?;
    let doc = roxmltree::Document::parse(&xml_text).map_err(|e| e.to_string())?;

    let mut items = Vec::new();

    for seccion in doc.descendants().filter(|n| n.has_tag_name("seccion")) {
        if seccion.attribute("codigo") != Some("1") {
            continue;
        }

        for depto in seccion
            .children()
            .filter(|n| n.has_tag_name("departamento"))
        {
            let nombre_depto = depto
                .attribute("nombre")
                .unwrap_or("Desconocido")
                .trim()
                .to_string();

            for item in depto.descendants().filter(|n| n.has_tag_name("item")) {
                let get_child = |tag: &str| {
                    item.children()
                        .find(|n| n.has_tag_name(tag))
                        .and_then(|n| n.text())
                        .unwrap_or("")
                        .trim()
                        .to_string()
                };

                let id = get_child("identificador");
                let url_xml = get_child("url_xml");
                if id.is_empty() || url_xml.is_empty() {
                    continue;
                }

                items.push(SumarioItem {
                    id,
                    titulo: get_child("titulo"),
                    departamento: nombre_depto.clone(),
                    url_xml,
                    url_pdf: get_child("url_pdf"),
                });
            }
        }
    }

    Ok(items)
}

pub async fn descargar_norma_xml(
    client: &Client,
    item: &SumarioItem,
    fecha_fallback: NaiveDate,
) -> Result<NormaCompleta, String> {
    let xml_text = client
        .get(&item.url_xml)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    let doc = roxmltree::Document::parse(&xml_text).map_err(|e| e.to_string())?;

    let find_text = |tag: &str| -> String {
        doc.descendants()
            .find(|n| n.has_tag_name(tag))
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim()
            .to_string()
    };

    let raw_fecha = find_text("fecha_publicacion");
    let fecha_publicacion = if raw_fecha.len() == 8 {
        format!(
            "{}-{}-{}",
            &raw_fecha[0..4],
            &raw_fecha[4..6],
            &raw_fecha[6..8]
        )
    } else {
        fecha_fallback.format("%Y-%m-%d").to_string()
    };

    let mut parrafos = Vec::new();
    // En el XML hay varios <texto> (referencias a normas anteriores); el
    // articulado real es el único que contiene párrafos <p>.
    let texto_cuerpo = doc
        .descendants()
        .filter(|n| n.has_tag_name("texto"))
        .find(|n| n.descendants().any(|d| d.has_tag_name("p")));

    if let Some(texto_node) = texto_cuerpo {
        for node in texto_node.descendants().filter(|n| n.has_tag_name("p")) {
            let p_text: String = node
                .descendants()
                .filter_map(|n| n.text())
                .collect::<Vec<_>>()
                .join(" ");
            let limpio = p_text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !limpio.is_empty() {
                parrafos.push(limpio);
            }
        }
    }

    let rango = find_text("rango");

    Ok(NormaCompleta {
        id: item.id.clone(),
        fecha_publicacion,
        rango: if rango.is_empty() {
            "Disposición".to_string()
        } else {
            rango
        },
        departamento: item.departamento.clone(),
        titulo: item.titulo.clone(),
        texto: parrafos.join("\n\n"),
        url_pdf: item.url_pdf.clone(),
        url_xml: item.url_xml.clone(),
    })
}

pub fn coincide_filtro_rango(rango: &str, solo_leyes_y_decretos: bool) -> bool {
    if !solo_leyes_y_decretos {
        return true;
    }
    let r = rango.to_lowercase();
    r.contains("ley") || r.contains("real decreto")
}
