# BOE Inspector

Aplicación de escritorio (Tauri v2 + Rust + React + SQLite FTS5) para digerir el Boletín Oficial del Estado (BOE) desde una fecha concreta, filtrar leyes y decretos de la Sección I y generar resúmenes simplificados con sus implicaciones prácticas usando IA (Ollama en local u OpenAI-compatible).

Incluye además un panel de **agente OpenCode embebido** (binario *sidecar*) para conversar con un agente sobre la norma seleccionada, con sesiones, herramientas y streaming, reutilizando los proveedores y modelos configurados en OpenCode.

## Requisitos

- Node.js 20+
- Rust (toolchain estable) y dependencias del sistema de Tauri v2
- (Opcional, para IA local gratuita) [Ollama](https://ollama.com/) ejecutándose en `http://localhost:11434`

### Linux (Ubuntu/Debian)

Tauri v2 necesita un Rust actualizado (no sirve el `rustc` antiguo de los repos de Ubuntu) y WebKitGTK 4.1:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"

sudo apt update
sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

## Puesta en marcha

```bash
npm install
node scripts/gen-icon.mjs
npx tauri icon scripts/icon.png
npm run tauri dev
```

## Panel del agente OpenCode

El botón **Agente OpenCode** de la barra superior abre un panel lateral con un
agente completo:

- Reutiliza los proveedores, credenciales y modelos configurados en tu OpenCode.
- Permite elegir modelo, agente (`build` o `plan`) y modo automático.
- Mantiene sesiones con historial, streaming de respuestas, herramientas y
  cancelación.
- Al seleccionar una norma, puedes adjuntarla como contexto para preguntar
  sobre su contenido sin copiar y pegar el texto.
- Las sesiones se guardan en el espacio de trabajo de la app
  (`opencode-workspace` dentro del directorio de datos de Tauri).

El binario de OpenCode se ejecuta como *sidecar* de Tauri (`boeinspector-opencode`)
y usa el mismo directorio de datos de OpenCode, por lo que los modelos y la
autenticación que ya tengas configurados se reutilizan automáticamente.

## Compilar instalador

```bash
npm run tauri build
```

El binario de OpenCode se empaqueta desde
`src-tauri/binaries/boeinspector-opencode-x86_64-unknown-linux-gnu`. Solo está
incluido para Linux x86-64; para otras plataformas hay que añadir el binario
correspondiente con el nombre `boeinspector-opencode-<target-triple>`.

## Licencia

BOE Inspector se distribuye bajo **GPL-2.0-only** (ver [`LICENSE`](LICENSE)).
Los componentes de terceros y sus licencias se detallan en
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) y en la carpeta
[`LICENSES/`](LICENSES).
