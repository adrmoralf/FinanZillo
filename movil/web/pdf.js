// Hilo que lee las nóminas en PDF con su propia copia del motor.
import init, { leer_pdf } from './motor/finanzillo_movil.js';

onmessage = async ({ data }) => {
  try {
    await init({ module_or_path: new URL('./motor/finanzillo_movil_bg.wasm', import.meta.url) });
    postMessage({ nominas: leer_pdf(data.bytes, data.formatos) });
  } catch (e) {
    postMessage({ error: typeof e === 'string' ? e : 'El PDF tiene un formato que no se puede leer' });
  }
};
