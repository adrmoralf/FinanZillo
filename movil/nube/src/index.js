// La nube de FinanZillo. Guarda un único archivo, cifrado con la contraseña de
// quien usa la app: aquí no hay forma de abrirlo. También trae las cotizaciones,
// porque Yahoo no deja pedirlas desde el navegador.
import { DurableObject } from 'cloudflare:workers';

const TOPE = 16 * 1024 * 1024;
const TROZO = 1024 * 1024;
const CODIGO_DURA = 10 * 60 * 1000;
const INTENTOS = 5;
// Sin letras ni números que se confundan al copiarlos a mano.
const LETRAS = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
const PRECIOS = /^https:\/\/(query1\.finance\.yahoo\.com\/(v8\/finance\/chart\/|v1\/finance\/search\?)|api\.coingecko\.com\/api\/v3\/(simple\/price|search)\?)/;

const CABECERAS = { 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff' };
const json = (dato, status = 200) => Response.json(dato, { status, headers: CABECERAS });
const error = (status, texto) => json({ error: texto }, status);
const nada = (status, cabeceras) => new Response(null, { status, headers: { ...CABECERAS, ...cabeceras } });

const hex = (b) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, '0')).join('');
const huella = async (t) => hex(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(t)));
const permiso = (req) => /^Bearer ([0-9a-f]{64})$/.exec(req.headers.get('Authorization') || '')?.[1];
const version = (v) => Number(/^(?:W\/)?"(\d+)"$/.exec(v || '')?.[1] ?? -1);

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    if (!url.pathname.startsWith('/api/')) return error(404, 'No existe');
    const caja = env.CAJA.get(env.CAJA.idFromName('datos'));
    if (url.pathname !== '/api/red') return caja.fetch(req);

    if (req.method !== 'GET') return error(405, 'Método no permitido');
    if (!(await caja.vale(permiso(req)))) return error(401, 'Este aparato no está enlazado');
    const u = url.searchParams.get('u') || '';
    if (!PRECIOS.test(u)) return error(400, 'Dirección no permitida');
    const r = await fetch(u, { headers: { 'User-Agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)', Accept: 'application/json' }, redirect: 'manual', signal: AbortSignal.timeout(12000), cf: { cacheTtl: 60, cacheEverything: true } }).catch(() => null);
    if (!r) return error(502, 'El servidor de precios no responde');
    // 401 y 403 son de los precios, no de este aparato.
    const status = r.ok || r.status === 404 || r.status === 429 ? r.status : 502;
    return new Response(r.body, { status, headers: { ...CABECERAS, 'Content-Type': 'application/json' } });
  },
};

export class Caja extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.prepara();
  }

  prepara() {
    this.sql.exec(`
      CREATE TABLE IF NOT EXISTS aparatos (id INTEGER PRIMARY KEY AUTOINCREMENT, nombre TEXT NOT NULL, huella TEXT NOT NULL UNIQUE, alta INTEGER NOT NULL, visto INTEGER NOT NULL);
      CREATE TABLE IF NOT EXISTS trozos (n INTEGER PRIMARY KEY, bytes BLOB NOT NULL);
      CREATE TABLE IF NOT EXISTS meta (clave TEXT PRIMARY KEY, valor TEXT NOT NULL);`);
  }

  meta(clave) { return this.sql.exec('SELECT valor FROM meta WHERE clave = ?', clave).toArray()[0]?.valor; }
  pon(clave, valor) {
    if (valor === null) this.sql.exec('DELETE FROM meta WHERE clave = ?', clave);
    else this.sql.exec('INSERT INTO meta (clave, valor) VALUES (?, ?) ON CONFLICT (clave) DO UPDATE SET valor = excluded.valor', clave, String(valor));
  }
  version() { return Number(this.meta('version') || 0); }
  libre() { return this.sql.exec('SELECT count(*) AS n FROM aparatos').one().n === 0; }

  /** El aparato de ese permiso, si lo hay. */
  async quien(token) {
    if (!token) return null;
    const a = this.sql.exec('SELECT id, visto FROM aparatos WHERE huella = ?', await huella(token)).toArray()[0];
    if (!a) return null;
    if (Date.now() - a.visto > 3600000) this.sql.exec('UPDATE aparatos SET visto = ? WHERE id = ?', Date.now(), a.id);
    return a;
  }
  async vale(token) { return !!(await this.quien(token)); }

  async nuevo(nombre) {
    const token = hex(crypto.getRandomValues(new Uint8Array(32)));
    const h = await huella(token);
    return () => {
      this.sql.exec('INSERT INTO aparatos (nombre, huella, alta, visto) VALUES (?, ?, ?, ?)', String(nombre || 'Aparato').trim().slice(0, 40) || 'Aparato', h, Date.now(), Date.now());
      return json({ token });
    };
  }

  async fetch(req) {
    const { pathname: ruta } = new URL(req.url);
    const que = `${req.method} ${ruta}`;
    if (que === 'GET /api/estado') return json({ app: 'finanzillo', libre: this.libre() });

    if (que === 'POST /api/alta' || que === 'POST /api/enlazar') {
      const cuerpo = await req.json().catch(() => null);
      if (!cuerpo) return error(400, 'Petición no válida');
      const alta = await this.nuevo(cuerpo.nombre);
      // Desde aquí no se espera a nada: dos peticiones a la vez no se cuelan.
      if (ruta === '/api/alta') return this.libre() ? alta() : error(403, 'Esta nube ya tiene dueño: enlaza este aparato con un código');
      const guardado = JSON.parse(this.meta('codigo') || 'null');
      if (!guardado || guardado.hasta < Date.now()) return error(403, 'El código ha caducado: pide otro en un aparato ya enlazado');
      const dado = String(cuerpo.codigo || '').toUpperCase().replace(/[^A-Z0-9]/g, '');
      if (dado !== guardado.codigo) {
        guardado.fallos += 1;
        this.pon('codigo', guardado.fallos >= INTENTOS ? null : JSON.stringify(guardado));
        return error(403, guardado.fallos >= INTENTOS ? 'Demasiados intentos: pide un código nuevo' : 'El código no es correcto');
      }
      this.pon('codigo', null);
      return alta();
    }

    const yo = await this.quien(permiso(req));
    if (!yo) return error(401, 'Este aparato no está enlazado');
    switch (que) {
      case 'GET /api/datos': {
        const v = this.version();
        if (!v) return nada(204);
        const marca = { ETag: `"${v}"`, 'X-Version': String(v) };
        if (version(req.headers.get('If-None-Match')) === v) return nada(304, marca);
        const trozos = this.sql.exec('SELECT bytes FROM trozos ORDER BY n').toArray().map((t) => t.bytes);
        return new Response(new Blob(trozos), { headers: { ...CABECERAS, ...marca, 'Content-Type': 'application/octet-stream' } });
      }
      case 'PUT /api/datos': {
        const bytes = await req.arrayBuffer();
        if (!bytes.byteLength || bytes.byteLength > TOPE) return error(413, 'Los datos ocupan demasiado');
        // El formato propio: que nadie suba por error algo sin cifrar.
        if (new TextDecoder().decode(bytes.slice(0, 4)) !== 'FZL1') return error(400, 'Eso no es un archivo cifrado de FinanZillo');
        return this.ctx.storage.transactionSync(() => {
          const v = this.version();
          if (version(req.headers.get('If-Match')) !== v) return nada(412, { 'X-Version': String(v) });
          this.sql.exec('DELETE FROM trozos');
          for (let i = 0; i < bytes.byteLength; i += TROZO) this.sql.exec('INSERT INTO trozos (n, bytes) VALUES (?, ?)', i / TROZO, bytes.slice(i, i + TROZO));
          this.pon('version', v + 1);
          return json({ version: v + 1 });
        });
      }
      case 'POST /api/codigo': {
        // 256 no es múltiplo de 31: se descartan los que sobran para no favorecer a ninguna letra.
        let codigo = '';
        while (codigo.length < 8) for (const x of crypto.getRandomValues(new Uint8Array(16))) if (x < 248 && codigo.length < 8) codigo += LETRAS[x % LETRAS.length];
        const hasta = Date.now() + CODIGO_DURA;
        this.pon('codigo', JSON.stringify({ codigo, hasta, fallos: 0 }));
        return json({ codigo, hasta });
      }
      case 'GET /api/aparatos':
        return json(this.sql.exec('SELECT id, nombre, alta, visto FROM aparatos ORDER BY id').toArray().map((a) => ({ ...a, yo: a.id === yo.id })));
      case 'DELETE /api/yo':
        this.sql.exec('DELETE FROM aparatos WHERE id = ?', yo.id);
        return nada(204);
      case 'DELETE /api/todo':
        await this.ctx.storage.deleteAll();
        this.prepara();
        return nada(204);
      default: {
        const id = /^DELETE \/api\/aparatos\/(\d+)$/.exec(que)?.[1];
        if (!id) return error(404, 'No existe');
        this.sql.exec('DELETE FROM aparatos WHERE id = ?', Number(id));
        return nada(204);
      }
    }
  }
}
