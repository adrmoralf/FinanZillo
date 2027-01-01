// Arranque, navegación, bloqueo y sincronización.
import { aviso, boton, botonIcono, cabeza, estado, h, hayHoja, ic, nav, quitaDeshacer } from './base.js';
import { ajustes, ponTema } from './ajustes.js';
import { bienvenida, desbloquea } from './entrada.js';
import { hojaMovimiento } from './formularios.js';
import { abierto, alDia, arranca, bloquea, guarda, lee, pide } from './motor.js';
import { ficha, nominas } from './nominas.js';
import { nube, para, precios, preciosAlDia, pronto, sincroniza } from './nube.js';
import * as sec from './secciones.js';

const VISTAS = { mes: sec.mes, movimientos: sec.movimientos, cuentas: sec.cuentas, mas: sec.mas, presupuestos: sec.presupuestos, recurrentes: sec.recurrentes, nominas, renta: sec.renta, inversiones: sec.inversiones, objetivos: sec.objetivos, anio: sec.anio, gasolina: sec.gasolina, informe: sec.informe, ajustes };
const PESTANAS = [['mes', 'calendar-blank', 'Mes'], ['movimientos', 'list-bullets', 'Movimientos'], null, ['cuentas', 'bank', 'Cuentas'], ['mas', 'squares-four', 'Más']];
const raiz = document.getElementById('app');
let zona; let barra; let toque = Date.now(); let fuera = 0;

// ---------- navegación ----------

const pestana = () => (PESTANAS.some((p) => p?.[0] === estado.vista) ? estado.vista : 'mas');

nav.pinta = () => {
  if (!abierto || !zona) return;
  const y = scrollY;
  let hijos;
  try { hijos = VISTAS[estado.vista](); } catch (e) { console.error(e); hijos = [cabeza('No se puede mostrar'), h('p', { class: 'pista' }, String(e.message))]; }
  zona.replaceChildren(...[hijos].flat(6).filter((x) => x || x === 0));
  scrollTo(0, y);
  barra.replaceChildren(...PESTANAS.map((p) => (p
    ? h('button', { type: 'button', 'aria-current': pestana() === p[0] ? 'page' : null, onclick: () => (estado.vista === p[0] ? scrollTo({ top: 0, behavior: 'smooth' }) : nav.ir(p[0])) }, ic(p[1]), p[2])
    : h('button', { type: 'button', class: 'mas', 'aria-label': 'Nuevo movimiento', onclick: () => hojaMovimiento({}) }, ic('plus')))));
};
nav.ir = (vista) => {
  // Las secciones de «Más» se apilan: el gesto de volver las cierra.
  const dentro = !PESTANAS.some((p) => p?.[0] === vista);
  if (dentro) history.pushState({ vista }, ''); else history.replaceState({ vista }, '');
  estado.vista = vista;
  scrollTo(0, 0);
  nav.pinta();
};
nav.vuelta = (titulo, ...acciones) => {
  const c = cabeza(titulo, ...acciones);
  c.classList.add('con-vuelta');
  c.prepend(botonIcono('caret-left', 'Volver', () => { if (history.state?.vista === estado.vista && history.length > 1) history.back(); else nav.ir('mas'); }));
  return c;
};
nav.movimientos = (f) => { sec.reiniciaFiltro(f); nav.ir('movimientos'); };
nav.nomina = ficha;
nav.nube = () => {
  if (estado.vista === 'ajustes' || estado.vista === 'inversiones') { if (!hayHoja()) nav.pinta(); } else document.getElementById('nube')?.replaceWith(sec.botonNube());
};
addEventListener('popstate', (e) => { if (abierto) { estado.vista = e.state?.vista || 'mes'; nav.pinta(); } });

// ---------- datos ----------

function recarga() {
  const d = pide('inicio');
  Object.assign(estado, { hoy: d.hoy, categorias: d.categorias, cuentas: d.cuentas, cuenta: d.cuenta, colores: d.colores, tiposNomina: d.tipos_nomina, bloqueo: d.bloqueo });
  if (d.tema) ponTema(d.tema);
}
let pendiente = false;
/** Tras un cambio: repinta una sola vez y lo sube a la nube. */
function cambio() {
  pronto();
  if (pendiente) return;
  pendiente = true;
  queueMicrotask(() => { pendiente = false; if (abierto && zona) { recarga(); nav.pinta(); } });
}
/** Han llegado cosas del otro aparato (o de una copia). */
nav.datos = () => {
  recarga();
  const f = document.activeElement;
  if (zona?.contains(f) && f.matches('input, select')) f.addEventListener('blur', nav.pinta, { once: true }); else nav.pinta();
};

function entra() {
  zona = h('main'); barra = h('nav', { class: 'pestanas', 'aria-label': 'Secciones' });
  raiz.replaceChildren(zona, barra);
  toque = Date.now();
  pide('poner_al_dia');
  recarga();
  estado.mes = estado.hoy.slice(0, 7);
  sec.reiniciaFiltro();
  estado.vista = 'mes';
  history.replaceState({ vista: 'mes' }, '');
  scrollTo(0, 0);
  nav.pinta();
  sincroniza().then(() => preciosAlDia());
}

// ---------- bloqueo ----------

async function cierra() {
  if (!abierto) return;
  para();
  if (!(await bloquea())) { aviso('No se bloquea: los últimos cambios aún no se han podido guardar', { error: true }); return; }
  document.querySelectorAll('dialog[open]').forEach((d) => d.close());
  document.querySelectorAll('.aviso').forEach((a) => a.remove());
  quitaDeshacer();
  Object.assign(estado, { categorias: [], cuentas: [], cuenta: '' });
  nube.estado = 'sin';
  zona = null;
  if (esperando) actualiza(); else desbloquea(entra, false);
}
nav.bloquea = cierra;
const plazo = () => (estado.bloqueo > 0 ? estado.bloqueo * 60000 : Infinity);
for (const t of ['pointerdown', 'keydown', 'scroll']) addEventListener(t, () => { toque = Date.now(); }, { passive: true, capture: true });

document.addEventListener('visibilitychange', async () => {
  document.body.classList.toggle('tapado', document.hidden && abierto);
  if (!abierto) return;
  if (document.hidden) { fuera = Date.now(); guarda(); return; }
  if (fuera && Date.now() - fuera > plazo()) { await cierra(); return; }
  toque = Date.now();
  despierta();
});
/** Al volver a la app y cada minuto: cambio de día, nube y precios. */
function despierta() {
  const antes = estado.hoy;
  pide('poner_al_dia');
  recarga();
  if (antes !== estado.hoy && !hayHoja()) { if (estado.mes === antes.slice(0, 7)) estado.mes = estado.hoy.slice(0, 7); nav.pinta(); }
  if (nube.estado !== 'clave' && nube.estado !== 'fuera') sincroniza();
  if (!precios.ocupado && !hayHoja()) preciosAlDia();
}
setInterval(() => {
  if (!abierto || document.hidden) return;
  if (Date.now() - toque > plazo()) cierra(); else despierta();
}, 60000);
addEventListener('online', () => { if (abierto) sincroniza(); });

// ---------- teclado del iPhone ----------

const vv = window.visualViewport;
const teclado = () => document.documentElement.style.setProperty('--teclado', `${Math.max(0, Math.round(innerHeight - vv.height - vv.offsetTop))}px`);
vv?.addEventListener('resize', teclado);
vv?.addEventListener('scroll', teclado);

// ---------- versión nueva ----------

let esperando = null;
const actualiza = () => esperando?.postMessage('ya');
function versionNueva(sw) {
  esperando = sw;
  if (abierto) aviso('Hay una versión nueva', { segundos: 12, accion: { texto: 'Actualizar', hacer: async () => { await alDia(); actualiza(); } } }); else actualiza();
}
async function sinConexion() {
  if (!('serviceWorker' in navigator)) return;
  const habia = !!navigator.serviceWorker.controller;
  let recargada = false;
  navigator.serviceWorker.addEventListener('controllerchange', () => { if (habia && !recargada) { recargada = true; location.reload(); } });
  const r = await navigator.serviceWorker.register('sw.js', { updateViaCache: 'none' });
  const mira = (sw) => sw?.addEventListener('statechange', () => { if (sw.state === 'installed' && navigator.serviceWorker.controller) versionNueva(sw); });
  if (r.waiting && habia) versionNueva(r.waiting);
  r.addEventListener('updatefound', () => mira(r.installing));
  document.addEventListener('visibilitychange', () => { if (!document.hidden) r.update().catch(() => {}); });
}

// ---------- arranque ----------

const pantalla = (titulo, t, b) => { zona = null; raiz.replaceChildren(h('main', { class: 'entrada' }, h('h1', null, titulo), h('p', null, t), b)); };
const caida = (e) => { console.error(e); para(); pantalla('Algo ha fallado', 'Lo último que apuntaste ya estaba guardado. Vuelve a abrir la app.', boton('Volver a abrir', () => location.reload(), { clase: 'principal' })); };

/** Una sola copia abierta a la vez: dos se pisarían los datos. */
function turno(quitar) {
  return new Promise((listo) => {
    if (!navigator.locks) { listo(true); return; }
    navigator.locks.request('finanzillo', quitar ? { steal: true } : { ifAvailable: true }, (l) => { listo(!!l); return l ? new Promise(() => {}) : undefined; })
      .catch(() => { para(); zona = null; bloquea(); pantalla('Abierta en otra ventana', 'FinanZillo se está usando en otra pestaña.', boton('Usarla aquí', () => location.reload(), { clase: 'principal' })); });
  });
}

try { ponTema(localStorage.getItem('tema')); } catch { /* sin almacén */ }
try {
  sinConexion().catch(() => {});
  const listo = await arranca({ fallo: caida, cambio }).then(() => true, (e) => {
    // Lo normal es que se haya cortado la descarga: se puede volver a pedir.
    console.error(e);
    pantalla('No ha terminado de cargar', 'Comprueba la conexión y vuelve a intentarlo.', boton('Reintentar', () => location.reload(), { clase: 'principal' }));
    return false;
  });
  estado.version = '/*APP*/';
  const sigue = async () => { if (await lee('datos')) desbloquea(entra, true); else bienvenida(entra); };
  if (listo && await turno(false)) await sigue();
  else if (listo) pantalla('Abierta en otra ventana', 'FinanZillo ya está abierta en otra pestaña.', boton('Usarla aquí', async () => { await turno(true); await sigue(); }, { clase: 'principal' }));
} catch (e) {
  console.error(e);
  pantalla('No se puede abrir', `Este navegador no deja guardar los datos o es demasiado antiguo (${e.message}). Hace falta iOS 17 o posterior, fuera del modo privado.`);
}
