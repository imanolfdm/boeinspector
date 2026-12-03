import { useCallback, useEffect, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Norma seleccionada en la vista principal, usada como contexto del agente. */
export interface NormaContexto {
  id: string;
  titulo: string;
  rango: string;
  departamento: string;
  fecha: string;
  resumen: string | null;
  texto: string;
  url: string | null;
}

interface SesionOpenCode {
  id: string;
  title: string;
  updated: number;
  created: number;
  directory: string;
}

interface OpencodeDone {
  session_id: string | null;
  code: number | null;
  cancelled: boolean;
}

type ChatItem =
  | { kind: "user"; id: string; text: string }
  | { kind: "assistant"; id: string; text: string }
  | {
      kind: "tool";
      id: string;
      tool: string;
      input: unknown;
      output: string;
      status: string;
    }
  | { kind: "error"; id: string; text: string };

interface Uso {
  input: number;
  output: number;
  cost: number;
}

interface Props {
  open: boolean;
  onClose: () => void;
  norma: NormaContexto | null;
}

const CLAVE_MODELO = "boeinspector_opencode_modelo";
const CLAVE_AGENTE = "boeinspector_opencode_agente";
const CLAVE_AUTO = "boeinspector_opencode_auto";

let contador = 0;
function nuevoId(prefijo: string): string {
  contador += 1;
  return `${prefijo}-${Date.now()}-${contador}`;
}

function salidaHerramienta(state: unknown): string {
  if (!state || typeof state !== "object") return "";
  const s = state as Record<string, unknown>;
  if (typeof s.output === "string") return s.output;
  if (Array.isArray(s.content)) {
    return s.content
      .map((c) =>
        c && typeof c === "object" && typeof (c as { text?: unknown }).text === "string"
          ? (c as { text: string }).text
          : ""
      )
      .filter(Boolean)
      .join("\n");
  }
  if (s.output != null) return JSON.stringify(s.output, null, 2);
  return "";
}

function textoDeEntrada(input: unknown): string {
  if (input == null) return "";
  if (typeof input === "string") return input;
  try {
    return JSON.stringify(input, null, 2);
  } catch {
    return String(input);
  }
}

/** Convierte una sesión exportada de OpenCode en elementos del chat. */
function itemsDeExportacion(datos: unknown): ChatItem[] {
  const raiz = datos as { messages?: unknown };
  if (!raiz || !Array.isArray(raiz.messages)) return [];

  const items: ChatItem[] = [];
  for (const mensaje of raiz.messages as Array<Record<string, unknown>>) {
    if (!mensaje || typeof mensaje !== "object") continue;
    if (mensaje.type === "user") {
      const texto = typeof mensaje.text === "string" ? mensaje.text : "";
      if (texto.trim()) {
        items.push({
          kind: "user",
          id: typeof mensaje.id === "string" ? mensaje.id : nuevoId("user"),
          text: texto,
        });
      }
    } else if (mensaje.type === "assistant" && Array.isArray(mensaje.content)) {
      for (const parte of mensaje.content as Array<Record<string, unknown>>) {
        if (!parte || typeof parte !== "object") continue;
        if (parte.type === "text" && typeof parte.text === "string" && parte.text.trim()) {
          items.push({
            kind: "assistant",
            id: typeof parte.id === "string" ? parte.id : nuevoId("text"),
            text: parte.text,
          });
        } else if (parte.type === "tool") {
          const state = parte.state as Record<string, unknown> | undefined;
          items.push({
            kind: "tool",
            id: typeof parte.id === "string" ? parte.id : nuevoId("tool"),
            tool: typeof parte.name === "string" ? parte.name : "herramienta",
            input: state?.input,
            output: salidaHerramienta(state),
            status: typeof state?.status === "string" ? state.status : "",
          });
        }
      }
    }
  }
  return items;
}

function construirContexto(norma: NormaContexto): string {
  const MAX = 24000;
  const texto = norma.texto.length > MAX ? `${norma.texto.slice(0, MAX)}\n\n[Texto truncado]` : norma.texto;
  return [
    "Documento oficial del BOE para que lo uses como contexto.",
    `Identificador: ${norma.id}`,
    `Título: ${norma.titulo}`,
    `Rango: ${norma.rango}`,
    `Departamento: ${norma.departamento}`,
    `Fecha de publicación: ${norma.fecha}`,
    norma.url ? `URL oficial: ${norma.url}` : "",
    norma.resumen ? `Resumen ya generado: ${norma.resumen}` : "",
    "",
    "Texto:",
    texto,
  ]
    .filter((l) => l !== "")
    .join("\n");
}

export default function OpenCodePanel({ open, onClose, norma }: Props) {
  const [version, setVersion] = useState<string>("");
  const [modelos, setModelos] = useState<string[]>([]);
  const [modelo, setModelo] = useState<string>(() => localStorage.getItem(CLAVE_MODELO) ?? "");
  const [agente, setAgente] = useState<string>(() => localStorage.getItem(CLAVE_AGENTE) ?? "build");
  const [auto, setAuto] = useState<boolean>(() => localStorage.getItem(CLAVE_AUTO) !== "false");
  const [sesiones, setSesiones] = useState<SesionOpenCode[]>([]);
  const [sesionId, setSesionId] = useState<string | null>(null);
  const [items, setItems] = useState<ChatItem[]>([]);
  const [entrada, setEntrada] = useState<string>("");
  const [ocupado, setOcupado] = useState<boolean>(false);
  const [estado, setEstado] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const [mostrarLogs, setMostrarLogs] = useState<boolean>(false);
  const [usarNorma, setUsarNorma] = useState<boolean>(true);
  const [uso, setUso] = useState<Uso | null>(null);

  const scrollRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: "smooth" });
  }, [items, ocupado]);

  useEffect(() => {
    localStorage.setItem(CLAVE_MODELO, modelo);
  }, [modelo]);
  useEffect(() => {
    localStorage.setItem(CLAVE_AGENTE, agente);
  }, [agente]);
  useEffect(() => {
    localStorage.setItem(CLAVE_AUTO, String(auto));
  }, [auto]);

  useEffect(() => {
    if (open && norma) setUsarNorma(true);
    // Al abrir el panel o cambiar de norma, proponemos usarla como contexto.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, norma?.id]);

  const recargarSesiones = useCallback(async () => {
    try {
      const lista = await invoke<SesionOpenCode[]>("opencode_sessions");
      setSesiones(lista);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    let activo = true;
    (async () => {
      try {
        const v = await invoke<string>("opencode_version");
        if (activo) setVersion(v);
      } catch (e) {
        if (activo) setError(String(e));
      }
      try {
        const ms = await invoke<string[]>("opencode_models");
        if (!activo) return;
        setModelos(ms);
        if (!modelo && ms.length > 0) {
          setModelo(ms.find((m) => m.includes("big-pickle")) ?? ms[0]);
        }
      } catch (e) {
        if (activo) setError(String(e));
      }
      await recargarSesiones();
    })();
    return () => {
      activo = false;
    };
    // `modelo` solo se usa para el valor inicial; no queremos recargar al cambiarlo.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, recargarSesiones]);

  useEffect(() => {
    const unlisteners = [
      listen<Record<string, unknown>>("opencode-event", (ev) => {
        aplicarEvento(ev.payload);
      }),
      listen<string>("opencode-log", (ev) => {
        setLogs((prev) => [...prev.slice(-199), ev.payload]);
      }),
      listen<string>("opencode-error", (ev) => {
        setError(ev.payload);
        setOcupado(false);
      }),
      listen<OpencodeDone>("opencode-done", (ev) => {
        const fin = ev.payload;
        setOcupado(false);
        setEstado("");
        if (fin.session_id) setSesionId(fin.session_id);
        if (fin.cancelled) {
          setEstado("Respuesta cancelada.");
        } else if (fin.code != null && fin.code !== 0) {
          setError(`OpenCode terminó con código ${fin.code}. Revisa el registro.`);
        }
        recargarSesiones();
      }),
    ];

    return () => {
      unlisteners.forEach((p) => p.then((fn) => fn()));
    };
    // `aplicarEvento` es estable respecto al estado porque usa actualizaciones funcionales.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [recargarSesiones]);

  function aplicarEvento(payload: Record<string, unknown>) {
    const tipo = payload?.type;
    const parte = (payload?.part ?? {}) as Record<string, unknown>;

    if (tipo === "text") {
      const id = typeof parte.id === "string" ? parte.id : nuevoId("text");
      const texto = typeof parte.text === "string" ? parte.text : "";
      if (!texto) return;
      setItems((prev) => {
        const idx = prev.findIndex((i) => i.kind === "assistant" && i.id === id);
        if (idx === -1) {
          return [...prev, { kind: "assistant", id, text: texto }];
        }
        const actual = prev[idx] as Extract<ChatItem, { kind: "assistant" }>;
        let siguiente = texto;
        if (texto.startsWith(actual.text)) siguiente = texto;
        else if (actual.text.startsWith(texto)) siguiente = actual.text;
        else siguiente = actual.text + texto;
        const copia = prev.slice();
        copia[idx] = { ...actual, text: siguiente };
        return copia;
      });
      return;
    }

    if (tipo === "tool_use") {
      const partID = typeof parte.partID === "string" ? parte.partID : "";
      const fallbackID = typeof parte.id === "string" ? parte.id : "";
      const id = partID || fallbackID || nuevoId("tool");
      const state = (parte.state ?? {}) as Record<string, unknown>;
      const item: ChatItem = {
        kind: "tool",
        id,
        tool: typeof parte.tool === "string" ? parte.tool : "herramienta",
        input: state.input,
        output: salidaHerramienta(state),
        status: typeof state.status === "string" ? state.status : "",
      };
      setItems((prev) => {
        const idx = prev.findIndex((i) => i.kind === "tool" && i.id === id);
        if (idx === -1) return [...prev, item];
        const copia = prev.slice();
        copia[idx] = item;
        return copia;
      });
      return;
    }

    if (tipo === "step_start") {
      setEstado("Pensando…");
      return;
    }

    if (tipo === "step_finish") {
      const tokens = parte.tokens as Record<string, unknown> | undefined;
      if (tokens) {
        setUso({
          input: Number(tokens.input ?? 0),
          output: Number(tokens.output ?? 0),
          cost: Number(parte.cost ?? 0),
        });
      }
      setEstado("");
      return;
    }

    if (tipo === "error") {
      const err = payload?.error as { message?: unknown } | undefined;
      const mensaje =
        typeof err?.message === "string" ? err.message : JSON.stringify(payload?.error ?? payload);
      setItems((prev) => [...prev, { kind: "error", id: nuevoId("error"), text: mensaje }]);
      setOcupado(false);
      setEstado("");
    }
  }

  async function cargarSesion(id: string) {
    if (ocupado) return;
    setError(null);
    setEstado("Cargando sesión…");
    try {
      const datos = await invoke<unknown>("opencode_session_export", { sessionId: id });
      setItems(itemsDeExportacion(datos));
      setSesionId(id);
      setUso(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setEstado("");
    }
  }

  function nuevaSesion() {
    if (ocupado) return;
    setItems([]);
    setSesionId(null);
    setUso(null);
    setEstado("");
    setError(null);
    setEntrada("");
  }

  async function enviar() {
    const prompt = entrada.trim();
    if (ocupado) return;
    if (!prompt && !(usarNorma && norma)) return;

    setError(null);
    setEstado("Enviando…");
    const textoUsuario = prompt || "Analiza la norma seleccionada.";
    setItems((prev) => [...prev, { kind: "user", id: nuevoId("user"), text: textoUsuario }]);
    setEntrada("");
    setOcupado(true);

    try {
      await invoke("opencode_run", {
        prompt,
        sessionId: sesionId,
        model: modelo || null,
        agent: agente || null,
        auto,
        contexto: usarNorma && norma ? construirContexto(norma) : null,
      });
    } catch (e) {
      setError(String(e));
      setOcupado(false);
      setEstado("");
    }
  }

  async function cancelar() {
    setEstado("Cancelando…");
    try {
      await invoke("opencode_cancel");
    } catch (e) {
      setError(String(e));
      setEstado("");
    }
  }

  function alPulsarTecla(ev: KeyboardEvent<HTMLTextAreaElement>) {
    if (ev.key === "Enter" && !ev.shiftKey) {
      ev.preventDefault();
      void enviar();
    }
  }

  return (
    <aside className={`opencode-panel${open ? " open" : ""}`} aria-hidden={!open}>
      <header className="oc-header">
        <div className="oc-title">
          <span className="oc-dot" />
          <div>
            <h2>Agente OpenCode</h2>
            <p>{version ? `OpenCode ${version}` : "Asistente embebido"}</p>
          </div>
        </div>
        <button className="oc-close" onClick={onClose} title="Cerrar el panel">
          ✕
        </button>
      </header>

      <div className="oc-toolbar">
        <label>
          Modelo
          <select value={modelo} onChange={(e) => setModelo(e.target.value)}>
            <option value="">Predeterminado</option>
            {modelos.map((m) => (
              <option key={m} value={m}>
                {m}
              </option>
            ))}
          </select>
        </label>
        <label>
          Agente
          <select value={agente} onChange={(e) => setAgente(e.target.value)}>
            <option value="build">build · ejecuta cambios</option>
            <option value="plan">plan · solo analiza</option>
          </select>
        </label>
        <label className="oc-check" title="Permite que el agente ejecute herramientas sin pedir confirmación">
          <input type="checkbox" checked={auto} onChange={(e) => setAuto(e.target.checked)} />
          Auto
        </label>
      </div>

      <div className="oc-sessions">
        <select
          value={sesionId ?? ""}
          disabled={ocupado}
          onChange={(e) => {
            const id = e.target.value;
            if (id) void cargarSesion(id);
            else nuevaSesion();
          }}
        >
          <option value="">Nueva conversación</option>
          {sesiones.map((s) => (
            <option key={s.id} value={s.id}>
              {s.title || "Sin título"}
            </option>
          ))}
        </select>
        <button className="oc-btn-mini" onClick={nuevaSesion} disabled={ocupado} title="Empezar una conversación nueva">
          + Nueva
        </button>
        <button
          className="oc-btn-mini"
          onClick={() => void recargarSesiones()}
          disabled={ocupado}
          title="Recargar la lista de sesiones"
        >
          ⟳
        </button>
      </div>

      {norma && (
        <label className="oc-context">
          <input
            type="checkbox"
            checked={usarNorma}
            onChange={(e) => setUsarNorma(e.target.checked)}
          />
          <span>
            Usar como contexto: <strong>{norma.id}</strong> · {norma.rango}
          </span>
        </label>
      )}

      <div className="oc-messages" ref={scrollRef}>
        {items.length === 0 && (
          <div className="oc-empty">
            <p>
              Pregunta lo que quieras sobre el BOE. Puedes adjuntar la norma seleccionada como
              contexto y el agente podrá leerla, buscar relaciones y ayudarte a entenderla.
            </p>
            <div className="oc-sugerencias">
              {[
                "Explícame esta norma en lenguaje llano.",
                "¿Qué obligaciones crea y para quién?",
                "Resume los plazos y la entrada en vigor.",
              ].map((s) => (
                <button key={s} className="oc-sugerencia" onClick={() => setEntrada(s)}>
                  {s}
                </button>
              ))}
            </div>
          </div>
        )}

        {items.map((item) => {
          if (item.kind === "user") {
            return (
              <div key={item.id} className="oc-msg oc-msg-user">
                <div className="oc-burbuja">{item.text}</div>
              </div>
            );
          }
          if (item.kind === "assistant") {
            return (
              <div key={item.id} className="oc-msg oc-msg-assistant">
                <div className="oc-burbuja oc-texto">{item.text}</div>
              </div>
            );
          }
          if (item.kind === "error") {
            return (
              <div key={item.id} className="oc-msg oc-msg-error">
                <div className="oc-burbuja">⚠ {item.text}</div>
              </div>
            );
          }
          return (
            <details key={item.id} className="oc-tool">
              <summary>
                <span className="oc-tool-name">🔧 {item.tool}</span>
                <span className={`oc-tool-status ${item.status}`}>{item.status || "hecho"}</span>
              </summary>
              {textoDeEntrada(item.input) && (
                <>
                  <div className="oc-tool-label">Entrada</div>
                  <pre className="oc-tool-pre">{textoDeEntrada(item.input)}</pre>
                </>
              )}
              {item.output && (
                <>
                  <div className="oc-tool-label">Salida</div>
                  <pre className="oc-tool-pre">{item.output}</pre>
                </>
              )}
            </details>
          );
        })}

        {ocupado && (
          <div className="oc-msg oc-msg-assistant">
            <div className="oc-burbuja oc-escribiendo">
              <span />
              <span />
              <span />
            </div>
          </div>
        )}
      </div>

      {error && (
        <div className="oc-error">
          <span>{error}</span>
          <button onClick={() => setError(null)}>✕</button>
        </div>
      )}

      {estado && <div className="oc-estado">{estado}</div>}

      <div className="oc-composer">
        <textarea
          value={entrada}
          onChange={(e) => setEntrada(e.target.value)}
          onKeyDown={alPulsarTecla}
          placeholder={
            norma && usarNorma
              ? "Pregunta sobre la norma seleccionada… (Enter para enviar)"
              : "Escribe tu mensaje… (Enter para enviar, Mayús+Enter para salto de línea)"
          }
          rows={3}
        />
        <div className="oc-acciones">
          <button
            className="oc-logs-toggle"
            onClick={() => setMostrarLogs((v) => !v)}
            title="Ver mensajes internos de OpenCode"
          >
            {mostrarLogs ? "Ocultar registro" : "Registro"}
          </button>
          {ocupado ? (
            <button className="oc-cancelar" onClick={() => void cancelar()}>
              Detener
            </button>
          ) : (
            <button className="oc-enviar" onClick={() => void enviar()} disabled={!entrada.trim() && !(usarNorma && norma)}>
              Enviar ⏎
            </button>
          )}
        </div>
        {uso && (
          <div className="oc-uso">
            {uso.input.toLocaleString("es-ES")} entrada · {uso.output.toLocaleString("es-ES")} salida
            {uso.cost > 0 ? ` · $${uso.cost.toFixed(4)}` : " · gratis"}
          </div>
        )}
        {mostrarLogs && (
          <pre className="oc-log">{logs.length ? logs.join("\n") : "Sin mensajes de registro."}</pre>
        )}
      </div>
    </aside>
  );
}
