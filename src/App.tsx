import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import OpenCodePanel, { type NormaContexto } from "./OpenCodePanel";

interface NormaResumen {
  id: string;
  fecha_publicacion: string;
  rango: string;
  departamento: string;
  titulo_oficial: string;
  estado_analisis: string;
  titulo_corto: string | null;
  resumen_llano: string | null;
  impacto: string | null;
  a_quien_afecta: string[];
}

interface AnalisisIa {
  titulo_corto: string;
  resumen_llano: string;
  a_quien_afecta: string[];
  implicaciones_practicas: string[];
  entrada_en_vigor: string;
  impacto: string;
}

interface NormaDetalle {
  id: string;
  fecha_publicacion: string;
  rango: string;
  departamento: string;
  titulo_oficial: string;
  texto_limpio: string;
  url_pdf: string;
  url_xml: string;
  estado_analisis: string;
  analisis: AnalisisIa | null;
  modelo_usado: string | null;
}

interface SyncProgress {
  fecha_actual: string;
  dias_procesados: number;
  dias_totales: number;
  normas_guardadas: number;
  finalizado: boolean;
  mensaje: string;
}

interface ConfigLlm {
  proveedor: "ollama" | "openai";
  endpoint: string;
  modelo: string;
  api_key: string;
}

function defaultStartDate(): string {
  const d = new Date();
  d.setDate(d.getDate() - 14);
  return d.toISOString().slice(0, 10);
}

export default function App() {
  const [fechaInicio, setFechaInicio] = useState<string>(defaultStartDate);
  const [soloLeyesYDecretos, setSoloLeyesYDecretos] = useState<boolean>(true);
  const [busqueda, setBusqueda] = useState<string>("");
  const [rangoFiltro, setRangoFiltro] = useState<string>("TODOS");

  const [normas, setNormas] = useState<NormaResumen[]>([]);
  const [seleccionada, setSeleccionada] = useState<NormaDetalle | null>(null);
  const [syncProgress, setSyncProgress] = useState<SyncProgress | null>(null);
  const [analizandoId, setAnalizandoId] = useState<string | null>(null);
  const [analizandoLote, setAnalizandoLote] = useState<boolean>(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [mostrarConfig, setMostrarConfig] = useState<boolean>(false);
  const [mostrarOpenCode, setMostrarOpenCode] = useState<boolean>(false);

  const [configLlm, setConfigLlm] = useState<ConfigLlm>(() => {
    const saved = localStorage.getItem("boeinspector_llm");
    if (saved) {
      try {
        return JSON.parse(saved);
      } catch {
        // ignore
      }
    }
    return {
      proveedor: "ollama",
      endpoint: "http://localhost:11434",
      modelo: "qwen2.5:7b",
      api_key: "",
    };
  });

  useEffect(() => {
    localStorage.setItem("boeinspector_llm", JSON.stringify(configLlm));
  }, [configLlm]);

  async function cargarNormas() {
    try {
      const lista = await invoke<NormaResumen[]>("listar_normas", {
        busqueda: busqueda.trim() || null,
        rangoFiltro: rangoFiltro === "TODOS" ? null : rangoFiltro,
      });
      setNormas(lista);
    } catch (e) {
      setErrorMsg(String(e));
    }
  }

  useEffect(() => {
    cargarNormas();
  }, [busqueda, rangoFiltro]);

  useEffect(() => {
    const unlistenSync = listen<SyncProgress>("boe-sync-progress", (ev) => {
      setSyncProgress(ev.payload);
      if (ev.payload.finalizado || ev.payload.normas_guardadas > 0) {
        cargarNormas();
      }
    });
    const unlistenIa = listen<string>("boe-ia-updated", () => {
      cargarNormas();
    });

    return () => {
      unlistenSync.then((fn) => fn());
      unlistenIa.then((fn) => fn());
    };
  }, []);

  async function iniciarSincronizacion() {
    setErrorMsg(null);
    try {
      await invoke("sincronizar_boe_desde", {
        fechaInicio,
        soloLeyesYDecretos,
      });
    } catch (e) {
      setErrorMsg(String(e));
    }
  }

  async function abrirDetalle(id: string) {
    setErrorMsg(null);
    try {
      const det = await invoke<NormaDetalle>("obtener_detalle_norma", { id });
      setSeleccionada(det);
    } catch (e) {
      setErrorMsg(String(e));
    }
  }

  async function analizarNorma(id: string) {
    setErrorMsg(null);
    setAnalizandoId(id);
    try {
      await invoke<AnalisisIa>("analizar_norma_ia", {
        id,
        config: {
          ...configLlm,
          api_key: configLlm.api_key || null,
        },
      });
      await cargarNormas();
      if (seleccionada?.id === id) {
        await abrirDetalle(id);
      }
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setAnalizandoId(null);
    }
  }

  async function analizarLote() {
    setErrorMsg(null);
    setAnalizandoLote(true);
    try {
      await invoke<number>("analizar_pendientes_lote", {
        config: {
          ...configLlm,
          api_key: configLlm.api_key || null,
        },
        limite: 5,
      });
      await cargarNormas();
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setAnalizandoLote(false);
    }
  }

  const rangosUnicos = Array.from(new Set(normas.map((n) => n.rango))).sort();

  const normaContexto: NormaContexto | null = seleccionada
    ? {
        id: seleccionada.id,
        titulo: seleccionada.titulo_oficial,
        rango: seleccionada.rango,
        departamento: seleccionada.departamento,
        fecha: seleccionada.fecha_publicacion,
        resumen: seleccionada.analisis?.resumen_llano ?? null,
        texto: seleccionada.texto_limpio,
        url: seleccionada.url_xml || seleccionada.url_pdf || null,
      }
    : null;

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand">
          <span className="brand-badge">BOE</span>
          <div>
            <h1>BOE Inspector</h1>
            <p>Seguimiento simplificado de leyes y decretos de España</p>
          </div>
        </div>

        <div className="sync-controls">
          <label>
            Desde:
            <input
              type="date"
              value={fechaInicio}
              onChange={(e) => setFechaInicio(e.target.value)}
            />
          </label>
          <label className="checkbox-label">
            <input
              type="checkbox"
              checked={soloLeyesYDecretos}
              onChange={(e) => setSoloLeyesYDecretos(e.target.checked)}
            />
            Solo Leyes y Reales Decretos
          </label>
          <button className="btn-primary" onClick={iniciarSincronizacion}>
            Digerir BOE
          </button>
          <button
            className="btn-secondary"
            disabled={analizandoLote}
            onClick={analizarLote}
          >
            {analizandoLote ? "Analizando (5)..." : "Resumir 5 pendientes"}
          </button>
          <button
            className="btn-ghost"
            onClick={() => setMostrarConfig((v) => !v)}
          >
            Configurar IA
          </button>
          <button
            className={`btn-ghost ${mostrarOpenCode ? "btn-ghost-active" : ""}`}
            onClick={() => setMostrarOpenCode((v) => !v)}
          >
            {mostrarOpenCode ? "Ocultar agente" : "Agente OpenCode"}
          </button>
        </div>
      </header>

      {mostrarConfig && (
        <section className="config-panel">
          <label>
            Proveedor:
            <select
              value={configLlm.proveedor}
              onChange={(e) => {
                const prov = e.target.value as "ollama" | "openai";
                setConfigLlm({
                  proveedor: prov,
                  endpoint:
                    prov === "ollama"
                      ? "http://localhost:11434"
                      : "https://api.openai.com/v1",
                  modelo: prov === "ollama" ? "qwen2.5:7b" : "gpt-4o-mini",
                  api_key: configLlm.api_key,
                });
              }}
            >
              <option value="ollama">Ollama (100% local y privado)</option>
              <option value="openai">OpenAI / API compatible</option>
            </select>
          </label>
          <label>
            Endpoint:
            <input
              type="text"
              value={configLlm.endpoint}
              onChange={(e) =>
                setConfigLlm({ ...configLlm, endpoint: e.target.value })
              }
            />
          </label>
          <label>
            Modelo:
            <input
              type="text"
              value={configLlm.modelo}
              onChange={(e) =>
                setConfigLlm({ ...configLlm, modelo: e.target.value })
              }
            />
          </label>
          {configLlm.proveedor === "openai" && (
            <label>
              API Key:
              <input
                type="password"
                placeholder="sk-..."
                value={configLlm.api_key}
                onChange={(e) =>
                  setConfigLlm({ ...configLlm, api_key: e.target.value })
                }
              />
            </label>
          )}
        </section>
      )}

      {syncProgress && (
        <div className="progress-bar-wrap">
          <div className="progress-info">
            <span>{syncProgress.mensaje}</span>
            <span>
              {syncProgress.dias_procesados}/{syncProgress.dias_totales} días ·{" "}
              {syncProgress.normas_guardadas} normas nuevas
            </span>
          </div>
          <div className="progress-track">
            <div
              className="progress-fill"
              style={{
                width: `${Math.min(
                  100,
                  Math.round(
                    (syncProgress.dias_procesados /
                      Math.max(1, syncProgress.dias_totales)) *
                      100
                  )
                )}%`,
              }}
            />
          </div>
        </div>
      )}

      {errorMsg && (
        <div className="error-banner">
          <span>{errorMsg}</span>
          <button onClick={() => setErrorMsg(null)}>Cerrar</button>
        </div>
      )}

      <div className={`workspace ${mostrarOpenCode ? "opencode-open" : ""}`}>
        <aside className="sidebar">
          <div className="filters">
            <input
              type="search"
              placeholder="Buscar en leyes, títulos o resúmenes..."
              value={busqueda}
              onChange={(e) => setBusqueda(e.target.value)}
            />
            <select
              value={rangoFiltro}
              onChange={(e) => setRangoFiltro(e.target.value)}
            >
              <option value="TODOS">Todos los rangos ({normas.length})</option>
              {rangosUnicos.map((r) => (
                <option key={r} value={r}>
                  {r}
                </option>
              ))}
            </select>
          </div>

          <div className="normas-list">
            {normas.length === 0 ? (
              <div className="empty-state">
                No hay normas guardadas todavía. Elige una fecha arriba y pulsa{" "}
                <strong>Digerir BOE</strong>.
              </div>
            ) : (
              normas.map((n) => (
                <article
                  key={n.id}
                  className={`norma-card ${
                    seleccionada?.id === n.id ? "active" : ""
                  }`}
                  onClick={() => abrirDetalle(n.id)}
                >
                  <div className="card-meta">
                    <span className="tag-rango">{n.rango}</span>
                    <span className="fecha">{n.fecha_publicacion}</span>
                  </div>
                  <h3>{n.titulo_corto || n.titulo_oficial}</h3>
                  {n.resumen_llano && (
                    <p className="card-summary">{n.resumen_llano}</p>
                  )}
                  <div className="card-footer">
                    <span className="depto">{n.departamento}</span>
                    {n.impacto ? (
                      <span className={`impacto impacto-${n.impacto}`}>
                        Impacto {n.impacto}
                      </span>
                    ) : (
                      <span className="pendiente">Sin resumir</span>
                    )}
                  </div>
                </article>
              ))
            )}
          </div>
        </aside>

        <main className="detail-pane">
          {!seleccionada ? (
            <div className="empty-detail">
              Selecciona una ley o decreto de la lista para ver su resumen
              simplificado, implicaciones prácticas y texto oficial completo.
            </div>
          ) : (
            <div className="detail-content">
              <div className="detail-header">
                <div>
                  <span className="tag-rango">{seleccionada.rango}</span>{" "}
                  <span className="boe-id">{seleccionada.id}</span> ·{" "}
                  <span>{seleccionada.fecha_publicacion}</span>
                  <h2>{seleccionada.titulo_oficial}</h2>
                  <p className="depto-full">{seleccionada.departamento}</p>
                </div>
                <div className="detail-actions">
                  <button
                    className="btn-primary"
                    disabled={analizandoId === seleccionada.id}
                    onClick={() => analizarNorma(seleccionada.id)}
                  >
                    {analizandoId === seleccionada.id
                      ? "Analizando con IA..."
                      : seleccionada.analisis
                      ? "Regenerar análisis IA"
                      : "Simplificar con IA"}
                  </button>
                  {seleccionada.url_pdf && (
                    <button
                      className="btn-secondary"
                      onClick={() => openUrl(seleccionada.url_pdf)}
                    >
                      Abrir PDF oficial del BOE
                    </button>
                  )}
                  <button
                    className="btn-secondary"
                    onClick={() => setMostrarOpenCode(true)}
                    title="Abrir el agente con esta norma como contexto"
                  >
                    Preguntar al agente
                  </button>
                </div>
              </div>

              {seleccionada.analisis ? (
                <section className="ia-box">
                  <div className="ia-box-top">
                    <h3>{seleccionada.analisis.titulo_corto}</h3>
                    <span
                      className={`impacto impacto-${seleccionada.analisis.impacto}`}
                    >
                      Impacto {seleccionada.analisis.impacto}
                    </span>
                  </div>
                  <p className="resumen-llano">
                    {seleccionada.analisis.resumen_llano}
                  </p>

                  <div className="ia-grid">
                    <div>
                      <h4>A quién afecta</h4>
                      <div className="chips">
                        {seleccionada.analisis.a_quien_afecta.map((tag, i) => (
                          <span key={i} className="chip">
                            {tag}
                          </span>
                        ))}
                      </div>
                    </div>
                    <div>
                      <h4>Entrada en vigor</h4>
                      <p>{seleccionada.analisis.entrada_en_vigor}</p>
                    </div>
                  </div>

                  <h4>Implicaciones prácticas clave</h4>
                  <ul className="implicaciones-list">
                    {seleccionada.analisis.implicaciones_practicas.map(
                      (item, i) => (
                        <li key={i}>{item}</li>
                      )
                    )}
                  </ul>
                  <small className="modelo-nota">
                    Análisis generado con {seleccionada.modelo_usado}. Consulta
                    siempre el PDF oficial para validez jurídica.
                  </small>
                </section>
              ) : (
                <div className="ia-placeholder">
                  Esta norma aún no ha sido simplificada. Pulsa{" "}
                  <strong>Simplificar con IA</strong> arriba para obtener el
                  resumen en lenguaje llano y sus implicaciones.
                </div>
              )}

              <section className="texto-oficial">
                <h4>Texto completo extraído del BOE</h4>
                <pre>{seleccionada.texto_limpio}</pre>
              </section>
            </div>
          )}
        </main>

        <OpenCodePanel
          open={mostrarOpenCode}
          onClose={() => setMostrarOpenCode(false)}
          norma={normaContexto}
        />
      </div>
    </div>
  );
}
