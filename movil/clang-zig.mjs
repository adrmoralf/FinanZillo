// Hace pasar a zig por clang al compilar SQLite para WebAssembly
// (lo usa construir.mjs cuando no hay clang).
import { spawnSync } from 'node:child_process';

const [zig, que, ...resto] = process.argv.slice(2);
const args = que === 'cc' ? ['-target', 'wasm32-freestanding', ...resto.filter((a) => !a.startsWith('--target='))] : resto;
const r = spawnSync(zig, [que, ...args], { stdio: 'inherit' });
if (r.error) console.error(String(r.error));
process.exit(r.status ?? 1);
