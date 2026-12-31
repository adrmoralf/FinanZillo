// Lo que se ve antes de entrar: instalar, empezar y desbloquear.
import { aviso, boton, campo, elige, h, ic } from './base.js';
import { campoCodigo, clave, pideToken } from './ajustes.js';
import * as cara from './cara.js';
import { guarda, lee, marcaAbierto, pide, protege, wasm } from './motor.js';
import { api } from './nube.js';

const raiz = () => document.getElementById('app');
const logo = () => h('img', { src: 'iconos/icono-192.png', alt: '', width: 84, height: 84 });
const pagina = (...hijos) => { raiz().replaceChildren(h('main', { class: 'entrada' }, ...hijos)); scrollTo(0, 0); };
const esApple = /iPhone|iPad|iPod/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
const instalada = () => navigator.standalone === true || matchMedia('(display-mode: standalone)').matches;

/** Un formulario de entrada: botón que espera y error debajo. */
function formulario(textoBoton, hijos, enviar, extra) {
  const error = h('p', { class: 'error', role: 'alert' });
  const b = h('button', { type: 'submit', class: 'boton principal ancho' }, textoBoton);
  return h('form', { onsubmit: async (e) => {
    e.preventDefault();
    if (b.disabled) return;
    b.disabled = true; b.textContent = 'Un momento…'; error.textContent = '';
    // Deja pintar el botón antes de derivar la clave, que ocupa el hilo.
    await new Promise((r) => { setTimeout(r, 30); });
    try { await enviar(); } catch (x) { error.textContent = x.message; } finally { b.disabled = false; b.textContent = textoBoton; }
  } }, hijos, b, extra, error);
}
const abreCon = (f) => { try { f(); } catch (e) { throw new Error(e === 'clave' ? 'La contraseña no es correcta' : String(e?.message || e)); } };

export function bienvenida(entra, alli = false) {
  if (esApple && !instalada() && !alli) {
    const paso = (icono, ...t) => h('li', null, h('span', { class: 'crece' }, ...t), ic(icono, 'grande'));
    pagina(logo(), h('h1', null, 'Ponla en tu iPhone'), h('p', null, 'Se instala desde aquí, sin App Store. Hazlo en Safari:'),
      h('ol', { class: 'pasos' }, paso('export', 'Toca ', h('b', null, 'Compartir'), '. Si no lo ves, está dentro del botón ···'), paso('plus-square', 'Elige ', h('b', null, 'Añadir a pantalla de inicio')), paso('squares-four', 'Abre FinanZillo desde el icono nuevo y sigue allí')),
      h('p', { class: 'pista', estilo: { 'margin-top': '18px' } }, 'No empieces aquí: lo que apuntes en Safari no pasa a la app instalada.'),
      boton('Seguir en el navegador', () => bienvenida(entra, true), { clase: 'simple' }));
    return;
  }
  const opcion = (icono, t, d, hacer) => h('button', { type: 'button', class: 'opcion', onclick: hacer }, ic(icono), h('span', { class: 'crece' }, h('b', null, t), h('span', null, d)), ic('caret-right', 'apagado'));
  pagina(logo(), h('h1', null, 'FinanZillo'), h('p', null, 'Tus gastos, ingresos y patrimonio, cifrados con tu contraseña.'), h('div', { estilo: { height: '26px' } }),
    opcion('desktop', 'Traer mis datos del PC', 'Con un código. Quedan sincronizados.', () => traer(entra)), opcion('plus', 'Empezar de cero', 'Sin datos y con una contraseña nueva', () => nueva(entra)), opcion('upload-simple', 'Abrir una copia', 'Un archivo .fzl guardado del PC', () => copia(entra)));
}
const atras = (entra) => boton('Atrás', () => bienvenida(entra, true), { clase: 'simple ancho' });

async function dentro(entra, extra) {
  marcaAbierto(true);
  await guarda({ base: null, cara: null, ...extra });
  navigator.storage?.persist?.().catch(() => {});
  entra();
}

function nueva(entra) {
  const f = { una: '', otra: '' };
  pagina(h('h1', null, 'Elige una contraseña'), h('p', null, 'Con ella se cifran tus datos. No hay forma de recuperarla: guárdala bien.'), formulario('Crear', [campo('Contraseña (mínimo 8)', clave((v) => { f.una = v; }, { autocomplete: 'new-password' })), campo('Repítela', clave((v) => { f.otra = v; }, { autocomplete: 'new-password' })), h('div', { estilo: { height: '10px' } })], async () => {
    if (f.una !== f.otra) throw new Error('Las contraseñas no coinciden');
    abreCon(() => wasm.crear(f.una));
    await dentro(entra);
  }), atras(entra));
}

function traer(entra) {
  let codigo = ''; let c = ''; let token = null; let usado = '';
  pagina(h('h1', null, 'Traer mis datos'), h('p', null, 'En el PC: Ajustes → iPhone y nube → Enlazar otro aparato. Te dará un código.'), formulario('Traer', [campoCodigo((v) => { codigo = v; }), campo('La contraseña de FinanZillo', clave((v) => { c = v; })), h('div', { estilo: { height: '10px' } })], async () => {
    // El código vale una sola vez: si falla la contraseña no hay que pedir otro.
    if (!token || codigo !== usado) { token = await pideToken(codigo); usado = codigo; }
    const r = await api('/api/datos', { token, segundos: 60 });
    if (r.status !== 200) throw new Error('El PC aún no ha subido sus datos: ábrelo un momento y vuelve a tocar Traer');
    const datos = new Uint8Array(await r.arrayBuffer()); const version = Number(r.headers.get('X-Version'));
    abreCon(() => wasm.abrir(datos, c));
    protege(() => wasm.llamar('nube_poner', JSON.stringify({ url: location.origin, token, version })));
    await dentro(entra, { base: wasm.hacer_base(version, datos) });
  }), atras(entra));
}

async function copia(entra) {
  const [archivo] = await elige('.fzl,application/octet-stream');
  if (!archivo) return;
  const datos = new Uint8Array(await archivo.arrayBuffer()); let c = '';
  pagina(h('h1', null, 'Abrir una copia'), h('p', { class: 'corta' }, archivo.name), formulario('Abrir', [campo('Su contraseña', clave((v) => { c = v; })), h('div', { estilo: { height: '10px' } })], async () => {
    abreCon(() => wasm.abrir(datos, c));
    if (pide('nube')) pide('nube_quitar');
    await dentro(entra);
  }), atras(entra));
}

/** Pantalla de contraseña. `sola`: intenta Face ID sin esperar al toque. */
export async function desbloquea(entra, sola) {
  let c = '';
  const conCara = await lee('cara');
  const entrada = clave((v) => { c = v; });
  const pasa = () => { marcaAbierto(true); entra(); };
  const mirar = async (callada) => {
    try {
      const llave = await cara.abre();
      const datos = await lee('datos');
      abreCon(() => wasm.abrir_con_llave(datos, llave));
      llave.fill(0);
      pasa();
    } catch (e) { if (!callada && e.name !== 'NotAllowedError') aviso(e.message, { error: true }); }
  };
  pagina(logo(), h('h1', null, 'FinanZillo'), formulario('Entrar', [campo('Contraseña', entrada), h('div', { estilo: { height: '4px' } })], async () => {
    const datos = await lee('datos');
    abreCon(() => wasm.abrir(datos, c));
    pasa();
  }, conCara && boton('Entrar con Face ID', () => mirar(false), { icono: 'scan-smiley', clase: 'ancho' })));
  if (conCara && sola) mirar(true); else if (!conCara && !esApple) entrada.focus();
}
