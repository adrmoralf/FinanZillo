// El motor (WebAssembly) y lo que se guarda en el aparato. Todo lo que toca el
// disco va cifrado: aquí solo se ven bytes.
import init, * as wasm from './motor/finanzillo_movil.js';
import { aviso, nav } from './base.js';

export { wasm };
let alFallar = () => {};
let alCambiar = () => {};

export async function arranca({ fallo, cambio }) {
  alFallar = fallo;
  alCambiar = cambio;
  await init({ module_or_path: new URL('./motor/finanzillo_movil_bg.wasm', import.meta.url) });
}

/** Errores del motor → Error normal. Si se ha caído, no se sigue con él. */
export function protege(f) {
  try { return f(); } catch (e) {
    if (typeof e === 'string') throw new Error(e);
    alFallar(e);
    throw e;
  }
}

/** Pregunta o pide un cambio al motor. Los cambios se guardan al momento. */
export function pide(metodo, datos) {
  const r = JSON.parse(protege(() => wasm.llamar(metodo, JSON.stringify(datos ?? {}))));
  if (r?.cambio) {
    guarda();
    alCambiar();
    if ('valor' in r) return r.valor;
  }
  return r;
}

// ---------- almacén del navegador ----------

let bd;
function abreBd() {
  bd ||= new Promise((ok, mal) => {
    const p = indexedDB.open('finanzillo', 1);
    p.onupgradeneeded = () => p.result.createObjectStore('fz');
    p.onsuccess = () => { p.result.onclose = () => { bd = null; }; ok(p.result); };
    p.onerror = () => { bd = null; mal(p.error); };
  });
  return bd;
}
export async function lee(clave) {
  const d = await abreBd();
  return new Promise((ok, mal) => { const p = d.transaction('fz').objectStore('fz').get(clave); p.onsuccess = () => ok(p.result); p.onerror = () => mal(p.error); });
}
/** Escribe varias claves de una vez: o todas o ninguna. `null` borra. */
export async function escribe(pares) {
  const d = await abreBd();
  return new Promise((ok, mal) => {
    const t = d.transaction('fz', 'readwrite', { durability: 'strict' });
    for (const [k, v] of Object.entries(pares)) if (v === null) t.objectStore('fz').delete(k); else t.objectStore('fz').put(v, k);
    t.oncomplete = () => ok();
    t.onabort = t.onerror = () => mal(t.error);
  });
}

// ---------- guardado ----------

let cola = Promise.resolve();
let pedido = false;
export const guardado = { bien: true };

/** Guarda lo que hay en el motor. `extra` se escribe en el mismo paso. */
export function guarda(extra) {
  if (pedido && !extra) return cola;
  pedido = true;
  cola = cola.then(async () => {
    pedido = false;
    try {
      await escribe({ datos: protege(() => wasm.guardar()), ...extra });
      guardado.bien = true;
    } catch (e) {
      if (guardado.bien) aviso(`No se ha podido guardar en el iPhone: ${e.message}. Se volverá a intentar.`, { error: true });
      guardado.bien = false;
      setTimeout(() => { if (!guardado.bien && abierto) guarda(); }, 5000);
      if (extra) throw e;
    }
  });
  return cola;
}
/** Espera a que no quede nada por escribir. */
export const alDia = () => cola.catch(() => {});
nav.alDia = alDia;

export let abierto = false;
export const marcaAbierto = (v) => { abierto = v; };

export async function bloquea() {
  await alDia();
  if (!guardado.bien) return false;
  abierto = false;
  wasm.bloquear();
  return true;
}

// ---------- nóminas en PDF ----------

/** Lee un PDF en un hilo aparte: si el archivo es raro y lo tira, aquí no pasa nada. */
export function leePdf(bytes, formatos) {
  return new Promise((ok, mal) => {
    const w = new Worker(new URL('./pdf.js', import.meta.url), { type: 'module' });
    const fin = (f) => { clearTimeout(reloj); w.terminate(); f(); };
    const reloj = setTimeout(() => fin(() => mal(new Error('El PDF tarda demasiado en leerse'))), 30000);
    w.onmessage = ({ data }) => fin(() => (data.error ? mal(new Error(data.error)) : ok(JSON.parse(data.nominas))));
    w.onerror = () => fin(() => mal(new Error('El PDF tiene un formato que no se puede leer')));
    w.postMessage({ bytes, formatos: JSON.stringify(formatos) }, [bytes.buffer]);
  });
}
