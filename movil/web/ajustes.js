// Ajustes: nube, seguridad, apariencia, copias e importar o exportar.
import { accion, aviso, bloque, boton, campo, claro, comparte, confirma, dia, elige, estado, grupo, h, hoja, ic, marca, nav, nota, par, texto } from './base.js';
import * as cara from './cara.js';
import { importaCsv } from './formularios.js';
import { alDia, escribe, guarda, lee, pide, protege, wasm } from './motor.js';
import { adopta, api, desenlaza, enlace, enlaza, nombreAparato, nube, pronto, sincroniza } from './nube.js';

const pista = (t, resto) => h('p', { class: 'pista', ...resto }, t);
const aire = { estilo: { margin: '10px 0' } };
export const clave = (alEscribir, props) => h('input', { type: 'password', autocomplete: 'current-password', oninput: (e) => alEscribir(e.target.value), ...props });
export const ponTema = (t) => {
  if (t === 'claro') document.documentElement.dataset.tema = 'claro'; else delete document.documentElement.dataset.tema;
  try { localStorage.setItem('tema', t || 'oscuro'); } catch { /* sin almacén: solo se nota al abrir */ }
};

export function ajustes() {
  const zonaCara = h('div'); const min = estado.bloqueo;
  pintaCara(zonaCara);
  return [
    nav.vuelta('Ajustes'), bloqueNube(),
    bloque('Seguridad', null, pista('Tus datos están en este aparato, en un archivo cifrado con tu contraseña. Sin ella no se pueden abrir: no hay forma de recuperarla.', aire), zonaCara,
      h('div', { class: 'botones' }, boton('Cambiar contraseña', hojaClave, { icono: 'key', clase: 'bajo' })),
      h('div', { class: 'campo' }, h('span', { class: 'rotulo' }, 'Bloquear sin usar'), grupo([[1, '1 min'], [5, '5 min'], [15, '15 min'], [0, 'Nunca'], ...([0, 1, 5, 15].includes(min) ? [] : [[min, `${min} min`]])], min, (v) => pide('ajuste', { clave: 'autolock_min', valor: String(v) }), 'Bloquear sin usar'))),
    bloque('Apariencia', null, h('div', { estilo: { height: '14px' } }), grupo([['oscuro', 'Oscuro'], ['claro', 'Claro']], claro() ? 'claro' : 'oscuro', (v) => { ponTema(v); pide('ajuste', { clave: 'tema', valor: v }); }, 'Tema'), marca('Ocultar importes', estado.privado, (v) => { estado.privado = v; })),
    bloque('Copias', null, pista('La copia va cifrada con tu contraseña y también se abre en el PC.', aire), h('div', { class: 'botones' }, boton('Guardar copia', async () => { await alDia(); comparte(`finanzillo-${estado.hoy}.fzl`, protege(() => wasm.guardar()), 'application/octet-stream'); }, { icono: 'floppy-disk', clase: 'bajo' }), boton('Abrir una copia', restaura, { icono: 'upload-simple', clase: 'bajo' }))),
    bloque('Importar y exportar', null, h('div', { class: 'botones' }, boton('Importar CSV', importaCsv, { icono: 'download-simple', clase: 'bajo' }), boton('Exportar CSV', () => comparte(`finanzillo-${estado.hoy}.csv`, pide('exportar_csv'), 'text/csv'), { icono: 'export', clase: 'bajo' })), pista('El CSV exportado no va cifrado.', { class: 'pista fina', estilo: { 'margin-top': '10px' } })),
    bloque('Este aparato', null, h('div', { class: 'botones' }, boton('Borrar los datos de aquí', () => confirma('¿Borrar los datos de este aparato?', enlace() ? 'Lo que hay en la nube y en tus otros aparatos no se toca. Aquí se empieza de cero.' : 'No hay nube activada: si no tienes una copia, se pierden para siempre.', 'Borrar', borraAqui), { icono: 'trash', clase: 'bajo peligro' }))),
    pista(`FinanZillo ${estado.version} · iPhone`, { class: 'pista mono fina', estilo: { 'margin-top': '30px' } }),
  ];
}

async function borraAqui() {
  const l = enlace();
  if (l) await api('/api/yo', { token: l.token, metodo: 'DELETE' }).catch(() => {});
  await alDia();
  await escribe({ datos: null, base: null, cara: null });
  location.reload();
}

// ---------- nube ----------

const hora = (d) => d.toLocaleTimeString('es-ES', { hour: '2-digit', minute: '2-digit' });
function bloqueNube() {
  const l = enlace(); const ayuda = 'Mantiene iguales este aparato y tu PC. A la nube solo sube el archivo ya cifrado: ni ella puede leerlo.';
  if (!l) return bloque('Nube', null, pista(ayuda, aire), h('div', { class: 'botones' }, boton('Activar', activa, { icono: 'cloud-arrow-up', clase: 'principal bajo' }), boton('Tengo un código', () => hojaCodigo(), { icono: 'link', clase: 'bajo' })));
  const textos = { bien: `Todo al día${nube.cuando ? ` · ${hora(nube.cuando)}` : ''}`, mirando: 'Sincronizando…', sin: 'Sincronizando…' };
  const clases = { bien: 't-bien', mirando: '', sin: '', conexion: 'apagado' };
  return bloque('Nube', null, h('p', { class: `media ${clases[nube.estado] ?? 't-mal'}`, id: 'nube-estado', estilo: { margin: '12px 0 4px' } }, textos[nube.estado] || nube.texto),
    nube.estado === 'clave' && nota('key', 't-aviso', 'En otro aparato se ha cambiado la contraseña. Escríbela para seguir sincronizando.', h('div', { class: 'botones' }, boton('Escribir la contraseña', hojaAdopta, { clase: 'bajo' }))),
    nube.estado === 'fuera' && nota('link', 't-aviso', 'Se quitó desde otro aparato o la nube se vació. Tus datos siguen aquí.', h('div', { class: 'botones' }, boton('Volver a enlazar', async () => { await desenlaza(); nav.pinta(); }, { clase: 'bajo' }))),
    pista(ayuda), h('div', { class: 'botones' }, boton('Sincronizar', () => { sincroniza(); }, { icono: 'arrow-clockwise', clase: 'bajo' }), boton('Enlazar otro aparato', () => hojaNuevoAparato(l), { icono: 'plus', clase: 'bajo' }), boton('Aparatos', () => hojaAparatos(l), { icono: 'device-mobile', clase: 'bajo' })));
}

async function activa() {
  try {
    const { libre } = await (await api('/api/estado')).json();
    if (!libre) { hojaCodigo('Esta nube ya tiene un aparato enlazado. Pide un código allí: en el PC, Ajustes → iPhone y nube → Enlazar otro aparato.'); return; }
    const { token } = await (await api('/api/alta', { metodo: 'POST', json: { nombre: nombreAparato() } })).json();
    await enlaza(token);
    nav.pinta();
    pronto(100);
    aviso('Nube activada');
  } catch (e) { aviso(e.message, { error: true }); }
}

export async function pideToken(codigo) {
  return (await (await api('/api/enlazar', { metodo: 'POST', json: { codigo, nombre: nombreAparato() } })).json()).token;
}
export const campoCodigo = (alEscribir) => h('div', { class: 'codigo' }, campo('Código', texto('', { placeholder: 'ABCD 2345', autocapitalize: 'characters', autocorrect: 'off', spellcheck: 'false', maxlength: 12, oninput: (e) => alEscribir(e.target.value) })));

function hojaCodigo(motivo) {
  let c = '';
  hoja('Enlazar', () => [pista(motivo || 'Pide el código en un aparato ya enlazado: en el PC, Ajustes → iPhone y nube → Enlazar otro aparato.'), campoCodigo((v) => { c = v; }), pista('Lo que hay aquí se juntará con lo de tus otros aparatos.', { estilo: { 'margin-top': '14px' } })], {
    texto: 'Enlazar', guardar: async () => { await enlaza(await pideToken(c)); nav.pinta(); pronto(400); },
  });
}
function hojaAdopta() {
  let c = '';
  hoja('Contraseña nueva', () => [pista('La que pusiste en el otro aparato. A partir de ahora será también la de este.'), campo('Contraseña', clave((v) => { c = v; }))], { texto: 'Aceptar', guardar: async () => { await adopta(c); nav.pinta(); } });
}
async function hojaNuevoAparato(l) {
  try {
    const { codigo, hasta } = await (await api('/api/codigo', { token: l.token, metodo: 'POST' })).json();
    hoja('Enlazar otro aparato', () => [pista('En el otro aparato abre FinanZillo, elige traer los datos y escribe este código:'), h('div', { class: 'cifra menor', estilo: { 'text-align': 'center', padding: '26px 0', 'letter-spacing': '.06em', 'user-select': 'text' } }, `${codigo.slice(0, 4)} ${codigo.slice(4)}`), pista(`Sirve una sola vez, hasta las ${hora(new Date(hasta))}. Luego te pedirá tu contraseña.`), par('Dirección', location.host)]);
  } catch (e) { aviso(e.message, { error: true }); }
}
async function hojaAparatos(l) {
  try {
    const lista = await (await api('/api/aparatos', { token: l.token })).json();
    const fecha = (t) => dia(new Date(t).toLocaleDateString('sv-SE'));
    hoja('Aparatos', (cerrar) => [lista.map((a) => h('div', { class: 'fila' }, ic(/PC|escritorio/i.test(a.nombre) ? 'desktop' : 'device-mobile'), h('span', { class: 'crece' }, h('span', { class: 'n' }, a.nombre + (a.yo ? ' (este)' : '')), h('span', { class: 'd', estilo: { display: 'block' } }, `enlazado el ${fecha(a.alta)} · visto el ${fecha(a.visto)}`)),
      accion('Quitar', () => { cerrar(); confirma(`¿Quitar «${a.nombre}»?`, a.yo ? 'Deja de sincronizarse. Tus datos se quedan en este aparato.' : 'Dejará de sincronizarse. Lo que ya tiene guardado allí no se borra.', 'Quitar', async () => { if (a.yo) await desenlaza(); else await api(`/api/aparatos/${a.id}`, { token: l.token, metodo: 'DELETE' }); nav.pinta(); }); }))),
    bloque('Vaciar la nube', null, pista('Borra el archivo cifrado y desenlaza todos los aparatos. Cada uno conserva sus datos.', aire), boton('Vaciar la nube', () => { cerrar(); confirma('¿Vaciar la nube?', 'Todos los aparatos dejan de sincronizarse. Sus datos no se borran.', 'Vaciar', async () => { await api('/api/todo', { token: l.token, metodo: 'DELETE' }); await desenlaza(); nav.pinta(); }); }, { icono: 'trash', clase: 'bajo peligro' }))]);
  } catch (e) { aviso(e.message, { error: true }); }
}

// ---------- seguridad ----------

async function pintaCara(zona) {
  const puesta = await lee('cara');
  if (puesta) {
    zona.replaceChildren(h('div', { class: 'fila' }, ic('scan-smiley', 't-bien'), h('span', { class: 'crece' }, 'Entras con Face ID'), accion('Desactivar', async () => { await escribe({ cara: null }); pintaCara(zona); })));
  } else if (await cara.disponible()) {
    zona.replaceChildren(h('div', { class: 'botones' }, boton('Entrar con Face ID', () => activaCara(zona), { icono: 'scan-smiley', clase: 'bajo' })), pista('La contraseña seguirá sirviendo siempre.', { class: 'pista fina', estilo: { 'margin-top': '8px' } }));
  }
}
async function activaCara(zona) {
  try {
    const termina = await cara.prepara();
    const hecho = async () => { await termina(); pintaCara(zona); aviso('Face ID activado'); };
    try { await hecho(); } catch (e) {
      if (e.name !== 'NotAllowedError') throw e;
      // Safari exige un toque por cada vez que se usa la llave.
      hoja('Un paso más', (cerrar, c) => [pista('Confirma otra vez con Face ID para terminar.'), h('div', { class: 'botones' }, boton('Confirmar', async () => { try { await hecho(); cerrar(); } catch (x) { c.fallo(x); } }, { icono: 'scan-smiley', clase: 'principal ancho' }))]);
    }
  } catch (e) { if (e.name !== 'NotAllowedError') aviso(e.message, { error: true }); }
}

function hojaClave() {
  const f = { actual: '', nueva: '', otra: '' };
  hoja('Cambiar contraseña', () => [pista(enlace() ? 'Cambia también para tus otros aparatos: cada uno te pedirá la nueva.' : 'Las copias antiguas siguen con la anterior.'), campo('Contraseña actual', clave((v) => { f.actual = v; })), campo('Nueva (mínimo 8)', clave((v) => { f.nueva = v; }, { autocomplete: 'new-password' })), campo('Repite la nueva', clave((v) => { f.otra = v; }, { autocomplete: 'new-password' }))], {
    texto: 'Cambiar',
    guardar: async () => {
      if (f.nueva !== f.otra) throw new Error('Las contraseñas nuevas no coinciden');
      await alDia();
      const teniaCara = await lee('cara');
      const base = protege(() => wasm.cambiar_clave(f.actual, f.nueva, new Uint8Array()));
      await guarda({ base: base.length ? base : null, cara: null });
      pronto(500);
      aviso(teniaCara ? 'Contraseña cambiada. Vuelve a activar Face ID.' : 'Contraseña cambiada');
      nav.pinta();
    },
  });
}

// ---------- copias ----------

async function restaura() {
  const [archivo] = await elige('.fzl,application/octet-stream');
  if (!archivo) return;
  const datos = new Uint8Array(await archivo.arrayBuffer());
  let c = '';
  const l = enlace();
  hoja('Abrir una copia', () => [pista(`Lo que hay en este aparato se sustituye por «${archivo.name}».${l ? ' Después se juntará con lo que haya en la nube.' : ''}`), campo('Contraseña de la copia', clave((v) => { c = v; }))], {
    texto: 'Sustituir',
    guardar: async () => {
      await alDia();
      try { wasm.abrir(datos, c); } catch (e) { throw new Error(e === 'clave' ? 'La contraseña no es la de esa copia' : String(e)); }
      // El enlace es de este aparato, no de la copia.
      if (l) pide('nube_poner', { url: l.url, token: l.token, version: 0 }); else if (pide('nube')) pide('nube_quitar');
      await guarda({ base: null, cara: null });
      nav.datos();
      pronto(500);
      aviso('Copia abierta');
    },
  });
}
