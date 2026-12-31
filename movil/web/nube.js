// El enlace con los demás aparatos. La nube es el propio Cloudflare de quien
// usa la app y solo guarda el archivo cifrado: aquí se junta y se vuelve a
// cifrar. Va siempre contra la misma dirección que sirve la web.
import { aviso, hayHoja, nav, quitaDeshacer } from './base.js';
import { abierto, alDia, guarda, guardado, lee, pide, protege, wasm } from './motor.js';

/** `estado`: sin | bien | mirando | conexion | clave | fuera | error */
export const nube = { estado: 'sin', texto: '', cuando: null };
const VACIO = new Uint8Array();

export class ErrorNube extends Error {
  constructor(codigo, mensaje) { super(mensaje); this.codigo = codigo; }
}

export async function api(ruta, { token, metodo = 'GET', json, cuerpo, cabeceras = {}, segundos = 30 } = {}) {
  let r;
  try {
    r = await fetch(ruta, {
      method: metodo, cache: 'no-store', redirect: 'error', signal: AbortSignal.timeout(segundos * 1000), body: json ? JSON.stringify(json) : cuerpo,
      headers: { ...(token && { Authorization: `Bearer ${token}` }), ...(json && { 'Content-Type': 'application/json' }), ...cabeceras },
    });
  } catch { throw new ErrorNube(0, 'No hay conexión con tu nube'); }
  if (r.ok || r.status === 304 || r.status === 412) return r;
  const e = await r.json().catch(() => ({}));
  throw new ErrorNube(r.status, e.error || `La nube ha respondido ${r.status}`);
}

const pinta = (e, texto = '') => { nube.estado = e; nube.texto = texto; if (e === 'bien') nube.cuando = new Date(); nav.nube?.(); };
export const enlace = () => (abierto ? pide('nube') : null);

let enMarcha = null;
let otraVez = false;

/** Junta y sube. Con una hoja abierta espera: juntar puede cambiar los números internos de lo que se está editando. */
export function sincroniza() {
  if (enMarcha) { otraVez = true; return enMarcha; }
  enMarcha = vuelta().catch((e) => {
    if (e.codigo === 0) pinta('conexion', 'Sin conexión: se pondrá al día cuando vuelva');
    else if (e.codigo === 401) pinta('fuera', 'Este aparato ya no está enlazado');
    else pinta('error', e.message);
  }).finally(() => { enMarcha = null; if (otraVez) { otraVez = false; pronto(1500); } });
  return enMarcha;
}

async function vuelta() {
  const l = enlace();
  if (!l) return pinta('sin');
  if (hayHoja()) { pronto(4000); return undefined; }
  if (nube.estado !== 'bien') pinta('mirando');
  await alDia();
  if (!guardado.bien) return undefined;
  for (let intento = 0; intento < 5; intento++) {
    if (!abierto) return undefined;
    const { token, version } = pide('nube');
    let base = (await lee('base')) || VACIO;
    const r = await api('/api/datos', { token, cabeceras: version && base.length ? { 'If-None-Match': `"${version}"` } : {} });
    let v = version;
    if (r.status === 200) {
      const remoto = new Uint8Array(await r.arrayBuffer());
      v = Number(r.headers.get('X-Version'));
      if (hayHoja() || !abierto) { pronto(4000); return undefined; }
      let hecho;
      try { hecho = JSON.parse(wasm.recibir(base, remoto)); } catch (e) {
        if (e === 'clave') return pinta('clave', 'La contraseña ha cambiado en otro aparato');
        protege(() => { throw e; });
      }
      base = wasm.hacer_base(v, remoto);
      wasm.llamar('nube_poner', JSON.stringify({ url: l.url, token, version: v }));
      await guarda({ base });
      if (hecho.news) { quitaDeshacer(); nav.datos?.(); }
    } else if (r.status === 204 && version) {
      // La nube se ha vaciado: se sube lo de aquí como si fuera la primera vez.
      v = 0;
      base = VACIO;
    }
    if (!abierto) return undefined;
    if (!protege(() => wasm.pendiente(base))) return pinta('bien');
    const datos = protege(() => wasm.enviar());
    const s = await api('/api/datos', { token, metodo: 'PUT', cuerpo: datos, cabeceras: { 'If-Match': `"${v}"`, 'Content-Type': 'application/octet-stream' }, segundos: 60 });
    if (s.status === 412) continue;
    const nueva = (await s.json()).version;
    if (!abierto) {
      // Se ha bloqueado mientras subía: la próxima vez se verá que ya está allí.
      return undefined;
    }
    wasm.llamar('nube_subido', '{}');
    wasm.llamar('nube_poner', JSON.stringify({ url: l.url, token, version: nueva }));
    await guarda({ base: wasm.hacer_base(nueva, datos) });
    return pinta('bien');
  }
  throw new ErrorNube(409, 'Otro aparato está guardando a la vez; se volverá a intentar');
}

let reloj;
export function pronto(ms = 2500) { clearTimeout(reloj); reloj = setTimeout(sincroniza, ms); }
export const para = () => clearTimeout(reloj);

export function nombreAparato() {
  const u = navigator.userAgent;
  return /iPhone/.test(u) ? 'iPhone' : /iPad/.test(u) || (/Macintosh/.test(u) && navigator.maxTouchPoints > 1) ? 'iPad' : /Android/.test(u) ? 'Android' : 'Navegador';
}

/** Este aparato pasa a usar la nube con ese permiso. */
export async function enlaza(token) {
  pide('nube_poner', { url: location.origin, token, version: 0 });
  await guarda({ base: null });
  pinta('mirando');
}
/** La contraseña de los datos de la nube, cuando no es la de aquí. */
export async function adopta(clave) {
  const { token } = pide('nube');
  const r = await api('/api/datos', { token });
  if (r.status !== 200) return;
  const remoto = new Uint8Array(await r.arrayBuffer());
  let base;
  try { base = wasm.adoptar(remoto, clave, (await lee('base')) || VACIO); } catch (e) {
    throw new Error(e === 'clave' ? 'Esa no es la contraseña de los otros aparatos' : String(e));
  }
  await guarda({ base: base.length ? base : null, cara: null });
  pinta('mirando');
  pronto(100);
}
export async function desenlaza() {
  const l = pide('nube');
  if (l) await api('/api/yo', { token: l.token, metodo: 'DELETE' }).catch(() => {});
  pide('nube_quitar');
  await guarda({ base: null });
  pinta('sin');
}

// ---------- precios ----------

/** Repite una consulta del motor trayéndole las direcciones que va pidiendo. */
export async function conRed(metodo, datos) {
  const l = enlace();
  if (!l) throw new Error('Los precios llegan a través de tu nube: actívala en Ajustes');
  try {
    for (let i = 0; i < 8; i++) {
      const r = pide(metodo, datos);
      if (!r.faltan?.length) return r;
      await Promise.all(r.faltan.map(async (u) => {
        const x = await fetch(`/api/red?u=${encodeURIComponent(u)}`, { headers: { Authorization: `Bearer ${l.token}` }, cache: 'no-store', signal: AbortSignal.timeout(20000) }).catch(() => null);
        if (!x) throw new Error('Sin conexión');
        if (x.status === 401) throw new Error('Este aparato ya no está enlazado a tu nube');
        const cuerpo = await x.text();
        if (abierto) pide('red_respuesta', { url: u, codigo: x.status, cuerpo });
      }));
      if (!abierto) return {};
    }
    throw new Error('El precio no llega');
  } finally { if (abierto) pide('red_olvidar'); }
}

export const precios = { ocupado: false };
export async function preciosAlDia(aMano) {
  if (precios.ocupado || !enlace()) { if (aMano && !enlace()) aviso('Para actualizar los precios activa la nube en Ajustes'); return; }
  if (!aMano && !pide('inversiones').viejos) return;
  precios.ocupado = true;
  nav.nube?.();
  try {
    const r = await conRed('precios');
    if (aMano && r.errores?.length) aviso(r.errores.join(' · '), { error: true });
  } catch (e) { if (aMano) aviso(e.message, { error: true }); } finally { precios.ocupado = false; nav.nube?.(); }
}
