// Construye la web del iPhone en movil/dist: compila el motor a WebAssembly,
// copia movil/web y deja la lista de archivos con su huella para que la app
// funcione sin conexión y sepa cuándo hay versión nueva.
//
//   node movil/construir.mjs            todo
//   node movil/construir.mjs --web      solo la web (motor ya compilado)
//
// Hace falta Rust con el destino wasm32-unknown-unknown, `wasm-bindgen` de la
// versión de movil/wasm/Cargo.toml y un compilador de C para SQLite: clang en
// el PATH o, si no hay, zig (en el PATH o en la variable FZ_ZIG).
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const movil = dirname(fileURLToPath(import.meta.url));
const escritorio = join(movil, '..', 'desktop');
const dist = join(movil, 'dist');
const objetivo = join(escritorio, 'target');
const motor = join(objetivo, 'web-motor');
const WASM = 'wasm32-unknown-unknown';
const ventanas = process.platform === 'win32';

const hay = (orden, ...args) => !spawnSync(orden, args, { stdio: 'ignore' }).error;
const corre = (orden, args, opciones) => execFileSync(orden, args, { stdio: 'inherit', ...opciones });

/** Variables para que `cc` compile SQLite a WebAssembly. */
function compiladorC() {
  if (process.env.CC_wasm32_unknown_unknown || hay('clang', '--version')) return {};
  const zig = process.env.FZ_ZIG || 'zig';
  if (!hay(zig, 'version')) throw new Error('Falta un compilador de C para WebAssembly: instala LLVM (clang) o zig, o indica dónde está zig en FZ_ZIG.');
  const caja = join(objetivo, 'clang-zig');
  mkdirSync(caja, { recursive: true });
  const envuelve = (nombre, que) => {
    const guion = join(movil, 'clang-zig.mjs');
    const ruta = join(caja, ventanas ? `${nombre}.cmd` : nombre);
    writeFileSync(ruta, ventanas ? `@"${process.execPath}" "${guion}" "${zig}" ${que} %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${guion}" "${zig}" ${que} "$@"\n`, { mode: 0o755 });
    return ruta;
  };
  return { CC_wasm32_unknown_unknown: envuelve('clang', 'cc'), AR_wasm32_unknown_unknown: envuelve('llvm-ar', 'ar') };
}

if (!process.argv.includes('--web')) {
  corre('cargo', ['build', '-p', 'finanzillo-movil', '--lib', '--target', WASM, '--profile', 'web', '--locked'], {
    cwd: escritorio,
    env: { ...process.env, ...compiladorC(), CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS: '--cfg getrandom_backend="wasm_js"' },
  });
  corre('wasm-bindgen', ['--target', 'web', '--no-typescript', '--out-dir', motor, join(objetivo, WASM, 'web', 'finanzillo_movil.wasm')]);
}
if (!existsSync(motor)) throw new Error('El motor no está compilado: ejecuta sin --web.');

rmSync(dist, { recursive: true, force: true });
cpSync(join(movil, 'web'), dist, { recursive: true });
cpSync(motor, join(dist, 'motor'), { recursive: true });

// La misma versión que la app del PC.
const app = /^version = "(.+)"/m.exec(readFileSync(join(escritorio, 'Cargo.toml'), 'utf8'))[1];
const principal = join(dist, 'app.js');
writeFileSync(principal, readFileSync(principal, 'utf8').replace('/*APP*/', app));

const archivos = (d) => readdirSync(d).flatMap((n) => (statSync(join(d, n)).isDirectory() ? archivos(join(d, n)) : [join(d, n)]));
const lista = {};
for (const f of archivos(dist)) {
  const nombre = relative(dist, f).split(sep).join('/');
  if (nombre === 'sw.js' || nombre.startsWith('_')) continue;
  lista[nombre] = createHash('sha256').update(readFileSync(f)).digest('hex').slice(0, 12);
}
const version = createHash('sha256').update(JSON.stringify(lista)).digest('hex').slice(0, 12);
const sw = join(dist, 'sw.js');
if (existsSync(sw)) writeFileSync(sw, readFileSync(sw, 'utf8').replace("'/*VERSION*/'", `'${version}'`).replace('{/*ARCHIVOS*/}', JSON.stringify(lista)));
const peso = Object.keys(lista).reduce((a, n) => a + statSync(join(dist, n)).size, 0);
console.log(`movil/dist lista (${app}): ${Object.keys(lista).length} archivos, ${(peso / 1048576).toFixed(1)} MB, versión ${version}`);
