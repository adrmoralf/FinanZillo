// Entrar con Face ID. La clave de los datos se guarda envuelta con un secreto
// que solo da la llave de acceso (passkey) del aparato tras reconocer la cara
// (extensión PRF de WebAuthn). La contraseña sigue sirviendo siempre.
import { escribe, lee, wasm } from './motor.js';

const azar = (n) => crypto.getRandomValues(new Uint8Array(n));
const TEXTO = new TextEncoder().encode('finanzillo/cara/1');

export async function disponible() {
  try { return !!window.PublicKeyCredential && await PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable(); } catch { return false; }
}

async function secreto(id, sal) {
  const c = await navigator.credentials.get({ publicKey: { challenge: azar(32), allowCredentials: [{ type: 'public-key', id, transports: ['internal'] }], userVerification: 'required', timeout: 60000, extensions: { prf: { eval: { first: sal } } } } });
  return c.getClientExtensionResults().prf?.results?.first;
}
async function cifrador(s) {
  const k = await crypto.subtle.importKey('raw', s, 'HKDF', false, ['deriveKey']);
  return crypto.subtle.deriveKey({ name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(), info: TEXTO }, k, { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
}
const NO_SIRVE = 'Este aparato no permite proteger los datos con Face ID (hace falta iOS 18 o posterior)';

/** Primer paso: crea la llave. Devuelve cómo terminar (puede pedir otro toque). */
export async function prepara() {
  const sal = azar(32);
  const c = await navigator.credentials.create({ publicKey: {
    challenge: azar(32), rp: { name: 'FinanZillo' }, user: { id: azar(16), name: 'FinanZillo', displayName: 'FinanZillo' }, pubKeyCredParams: [{ type: 'public-key', alg: -7 }, { type: 'public-key', alg: -257 }],
    authenticatorSelection: { authenticatorAttachment: 'platform', residentKey: 'required', userVerification: 'required' }, timeout: 60000, extensions: { prf: { eval: { first: sal } } },
  } });
  const { prf } = c.getClientExtensionResults();
  if (!prf || (prf.enabled === false && !prf.results)) throw new Error(NO_SIRVE);
  const id = new Uint8Array(c.rawId);
  return async () => {
    const s = prf.results?.first || await secreto(id, sal);
    if (!s) throw new Error(NO_SIRVE);
    const iv = azar(12); const llave = wasm.llave();
    const sellada = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, await cifrador(s), llave));
    llave.fill(0);
    await escribe({ cara: { id, sal, iv, sellada } });
  };
}

/** La clave de los datos, tras reconocer la cara. */
export async function abre() {
  const c = await lee('cara');
  const s = await secreto(c.id, c.sal);
  if (!s) throw new Error(NO_SIRVE);
  return new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: c.iv }, await cifrador(s), c.sellada));
}
