# FinanZillo: notas para agentes

App de escritorio para Windows en Rust (`desktop/`, egui/eframe 0.36) y la misma app para el iPhone (`movil/`, web instalable). Las dos usan `motor/`: datos, cifrado, cálculos y sincronización van ahí, nunca duplicados. Datos en un único archivo cifrado (`%APPDATA%\FinanZillo\finanzillo.fzl`). Diseño en `DESIGN.md`.

## Reglas

- Importes siempre en céntimos enteros; fechas `YYYY-MM-DD` locales. SQL solo con parámetros.
- No renombrar las categorías «Otros» / «Otros ingresos»: son el valor por defecto.
- Interfaz y mensajes en español.
- **Nube** (`movil/nube`, en la cuenta de Cloudflare de cada usuario): solo recibe el archivo ya cifrado. Nada en claro, ni nombres de equipo. No desplegar sin que lo pida el usuario.
- **Sincronización**: juntar puede renumerar filas, así que solo se hace sin diálogos abiertos. Se guardan primero los datos y después la base. Un ajuste propio de cada aparato va en `DEVICE_KEYS` (`motor/src/sync.rs`); una tabla nueva, en `TABLES`; si una versión anterior no podría leer los datos, sube `SCHEMA_LEVEL`.
- **Web del iPhone**: CSP estricta. Nada de `innerHTML` ni `style="…"`: nodos con `h()` y estilos con `estilo: {…}`.
- **Nunca datos reales en el repo**: ni bases (`*.db`, `*.fzl`, `*.fzk`), ni CSV, ni `.env`, ni capturas con datos de nadie. Las capturas se hacen con `finanzillo --demo <ruta.db>` (datos ficticios).
- **Nóminas**: nunca un PDF de nómina ni datos de una nómina real en el repo (ni en pruebas, capturas o comentarios). Las pruebas usan nóminas inventadas (`nomina::tests`, `demo.rs`). Para probar con PDF reales: `finanzillo --nomina <pdf>` (solo depuración, imprime en la terminal) o `FZ_NOMINAS` + `FZ_SHOTS=nominas:importar`, siempre con `FINANZILLO_DATA_DIR` temporal, y borrar después datos y capturas. La app no lee DNI, nº de afiliación ni cuenta.
- Probar siempre con `FINANZILLO_DATA_DIR` apuntando a una carpeta temporal; nunca con el archivo de datos de un usuario.
- Antes de cada commit: skill `secrets-scan` (`.claude/skills`) + `gitleaks git` y buscar datos personales (rutas con nombre de usuario, IPs, nombres de equipo, cuentas o importes reales).

## Probar

```bash
cd desktop
cargo test --workspace
cargo run          # depuración
```

Modo de capturas y guiones de teclado (solo en depuración): ver la cabecera de `src/ui/testdrive.rs` (`FZ_TEST_PASSWORD`, `FZ_SHOTS`, `FZ_SHOT_DIR`, `FZ_SIZE`, `FZ_CLICK`, `FZ_HOVER`, `FZ_NUBE`).

Web y nube del iPhone: `node movil/construir.mjs` y `npx wrangler@4 dev` (ver `movil/README.md`). Al probar el PC contra la nube local, `http://127.0.0.1:…`: con `localhost` Windows pierde 2 s por petición probando IPv6.

## Releases

Etiqueta `vX.Y.Z` → `.github/workflows/release.yml` prueba, compila, genera el instalador (Inno Setup) y el paquete del iPhone, y publica la release con `SHA256SUMS.txt`. La versión se cambia en `desktop/Cargo.toml` (la web la toma de ahí), `motor/Cargo.toml`, `movil/wasm/Cargo.toml` y `desktop/installer/finanzillo.iss`.
