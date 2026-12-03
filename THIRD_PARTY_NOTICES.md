# Avisos de terceros

BOE Inspector se distribuye bajo la licencia **GNU General Public License v2.0
únicamente** (`GPL-2.0-only`). El texto completo está en [`LICENSE`](LICENSE).

Este proyecto incorpora o enlaza los componentes de terceros que se enumeran a
continuación. Cada componente sigue estando sujeto a su propia licencia y a los
derechos de autor de sus respectivos titulares. Los textos completos de las
licencias habituales están en la carpeta [`LICENSES/`](LICENSES).

## Componentes incluidos en la aplicación

| Componente | Versión | Licencia | Titular / origen |
| --- | --- | --- | --- |
| OpenCode CLI (`@opencode/cli-linux-x64`, binario *sidecar*) | 2.4.4 | MIT | Copyright (c) 2025 opencode · <https://github.com/anomalyco/opencode> |
| Tauri (`tauri`) | 2.13.x | MIT OR Apache-2.0 | Copyright (c) 2017 - Present Tauri Apps Contributors · <https://tauri.app> |
| `tauri-build` | 2.8.x | MIT OR Apache-2.0 | Tauri Apps Contributors |
| `@tauri-apps/api` | 2.13.x | MIT OR Apache-2.0 | Tauri Apps Contributors |
| Tauri plugins (`tauri-plugin-opener`, `tauri-plugin-shell`, `@tauri-apps/plugin-opener`) | 2.x | MIT OR Apache-2.0 | Tauri Apps Contributors |
| React y React DOM | 19.x | MIT | Copyright (c) Meta Platforms, Inc. and affiliates · <https://react.dev> |
| SQLite (a través de `sqlx` / `libsqlite3-sys`) | 3.x | Dominio público | Hwaci / SQLite authors · <https://www.sqlite.org> |
| `serde` y `serde_json` | 1.x | MIT OR Apache-2.0 | Serde contributors |
| Tokio | 1.x | MIT | Copyright (c) Tokio Contributors |
| Reqwest | 0.12.x | MIT OR Apache-2.0 | Sean McArthur y colaboradores |
| roxmltree | 0.20.x | MIT OR Apache-2.0 | RazrFalcon y colaboradores |
| Chrono | 0.4.x | MIT OR Apache-2.0 | Chrono contributors |
| SQLx | 0.8.x | MIT OR Apache-2.0 | LaunchBadge y colaboradores |

### Herramientas de desarrollo

Estas herramientas no forman parte del binario final, pero se usan para
compilarlo:

| Componente | Versión | Licencia | Titular / origen |
| --- | --- | --- | --- |
| `@tauri-apps/cli` | 2.13.x | MIT OR Apache-2.0 | Tauri Apps Contributors |
| Vite | 6.x | MIT | Copyright (c) 2019-present, Yuxi (Evan) You and Vite contributors · <https://vite.dev> |
| `@vitejs/plugin-react` | 4.x | MIT | Copyright (c) 2019-present, Yuxi (Evan) You |
| TypeScript | 5.x | Apache-2.0 | Copyright (c) Microsoft Corporation · <https://www.typescriptlang.org> |
| `@types/react`, `@types/react-dom` | 19.x | MIT | DefinitelyTyped contributors |

Las dependencias transitivas de Rust y de npm conservan sus propias licencias.
La mayoría de los *crates* de Rust usados por Tauri y por este proyecto se
distribuyen bajo licencia dual **MIT OR Apache-2.0**.

## Binario de OpenCode

La aplicación empaqueta el binario oficial de OpenCode para Linux x86-64 como
*sidecar* de Tauri. OpenCode se distribuye bajo licencia MIT (ver
[`LICENSES/OpenCode-MIT.txt`](LICENSES/OpenCode-MIT.txt)). El binario incorpora
a su vez dependencias de terceros y un entorno de ejecución JavaScript; los
avisos correspondientes se pueden consultar en el repositorio oficial de
OpenCode:

- <https://github.com/anomalyco/opencode>
- <https://github.com/anomalyco/opencode/blob/dev/LICENSE>

El binario solo se incluye para `x86_64-unknown-linux-gnu`. Otras plataformas
requieren su propio binario y sus propios avisos.

## Datos del BOE

Los textos, metadatos y URLs enlazadas proceden del Boletín Oficial del Estado
(<https://www.boe.es>), cuyos contenidos oficiales son de acceso público. BOE
Inspector no es una publicación oficial del BOE ni del Gobierno de España.
Consulta siempre el texto publicado en el BOE para la validez jurídica.

## Textos de licencia

- [`LICENSES/MIT.txt`](LICENSES/MIT.txt) — licencia MIT genérica.
- [`LICENSES/OpenCode-MIT.txt`](LICENSES/OpenCode-MIT.txt) — licencia MIT de OpenCode.
- [`LICENSES/Apache-2.0.txt`](LICENSES/Apache-2.0.txt) — licencia Apache 2.0.
- [`LICENSES/SQLite-Public-Domain.txt`](LICENSES/SQLite-Public-Domain.txt) — dedicación al dominio público de SQLite.

## Mantenimiento

Al añadir o actualizar dependencias, revisa su licencia y actualiza esta tabla y,
si procede, los textos de `LICENSES/`. Para las dependencias de npm puedes
consultar `package.json` y los ficheros `LICENSE` de cada paquete en
`node_modules`; para las de Rust, `cargo metadata` o los ficheros `LICENSE-*` de
cada *crate* en el registro de Cargo.
