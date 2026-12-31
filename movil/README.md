# FinanZillo en el iPhone

La misma app, con los mismos datos, en el iPhone. Se instala desde Safari, sin App Store, sin pagar la cuenta de desarrollador de Apple (99 € al año) y sin que caduque a los 7 días, que es lo que pasa con las apps instaladas a mano con una cuenta gratuita.

Para eso hace falta **tu propia nube**: un pequeño servidor en una cuenta gratuita de [Cloudflare](https://dash.cloudflare.com/sign-up). Hace tres cosas:

- Sirve la app para que el iPhone la instale.
- Guarda **el archivo ya cifrado** con tu contraseña, para que el PC y el iPhone tengan lo mismo. La contraseña no se envía y ese archivo no se puede abrir sin ella. Lee también [qué protege y qué no](#seguridad-qué-protege-y-qué-no).
- Trae los precios de las inversiones, que un navegador no puede pedir directamente.

## Ponerla en marcha

Se hace una vez, desde el PC. Necesitas [Node.js](https://nodejs.org) 22 o posterior.

1. Descarga `FinanZillo-X.Y.Z-iphone.zip` de la [última release](https://github.com/adrmoralf/FinanZillo/releases/latest) y descomprímelo. (O [constrúyela desde el código](#construirla-desde-el-código)).
2. Abre una terminal en la carpeta `nube` que hay dentro y ejecuta:

   ```bash
   npx wrangler@4 login     # se abre el navegador para entrar en tu cuenta de Cloudflare
   npx wrangler@4 deploy    # la primera vez te pide elegir un nombre para tu dirección
   ```

   Al terminar escribe tu dirección, algo como `https://finanzillo.tu-usuario.workers.dev`.
3. **En el PC**, nada más terminar: Ajustes → iPhone y nube, pega la dirección y pulsa **Conectar**. El primer aparato que se conecta se queda con la nube; después solo se entra con un código.
4. Pulsa **Enlazar otro aparato…**: salen un código QR y un código de 8 letras y números.
5. **En el iPhone**: abre el QR con la cámara. En Safari, toca Compartir → **Añadir a pantalla de inicio**.
6. Abre FinanZillo **desde su icono nuevo** (no desde Safari: cada uno guarda sus datos aparte), toca **Traer mis datos del PC** y escribe el código y tu contraseña.
7. Opcional: en el iPhone, Más → Ajustes → **Entrar con Face ID**.

Si no usas el PC, empieza en el iPhone con una contraseña nueva y toca Más → Ajustes → Nube → **Activar**.

## Cómo funciona

- Lo que apuntas en un aparato llega al otro solo: al abrir la app, unos segundos después de cada cambio y cada dos minutos.
- Sin conexión se puede usar igual. Al volver, se juntan los cambios de los dos: lo añadido en cualquiera se conserva y, si los dos cambian el mismo dato, vale el último que sincroniza.
- Si cambias la contraseña en uno, el otro te la pide la siguiente vez que sincroniza.
- **Aparatos** muestra los que están enlazados. Quitar uno (por ejemplo, un iPhone perdido) le corta el acceso a la nube; lo que ya tenía guardado sigue allí, cifrado con tu contraseña.
- El iPhone no guarda copias por días: esas están en el PC. Desde Ajustes → Copias puedes guardar una en Archivos.
- Borrar la app del iPhone borra sus datos. Si estaba enlazada, los tienes en la nube y en el PC.

## Seguridad: qué protege y qué no

El cifrado se hace en tus aparatos (XChaCha20-Poly1305, con la clave derivada de la contraseña con Argon2id). A la nube solo llega el archivo cifrado, y sin un aparato enlazado no entrega nada. Aun así, conviene saber esto:

- **Protege tu cuenta de Cloudflare con la verificación en dos pasos.** Quien entre en ella no puede abrir el archivo, pero sí cambiar la web que carga el iPhone por otra que robe la contraseña cuando la escribas.
- **Usa una contraseña larga y única.** Quien consiga el archivo puede probar contraseñas sin límite. Si la olvidas, nadie puede recuperar los datos.
- **Cloudflare ve** cuándo sincronizas, desde qué IP, cuánto ocupa el archivo, qué aparatos hay («PC», «iPhone») y qué cotizaciones consulta el iPhone. No ve importes, movimientos ni nóminas.
- Un aparato con virus, o desbloqueado en manos de otro, no lo protege ningún cifrado.
- Nadie de fuera ha auditado el código. Está todo en este repositorio.

Cuando termines de publicar, `npx wrangler@4 logout` cierra la sesión de Cloudflare en el PC. La sincronización no la necesita.

## Actualizar

Descarga el zip de la versión nueva y repite `npx wrangler@4 deploy` en su carpeta `nube`. Los datos y los enlaces se quedan. El iPhone avisa de que hay una versión nueva la próxima vez que lo abras con conexión. Actualiza el PC y el iPhone a la vez: así los dos entienden los mismos datos.

## Quitarla

En Aparatos, **Vaciar la nube** borra el archivo cifrado y todos los enlaces; cada aparato conserva sus datos. Para borrar también el servidor: `npx wrangler@4 delete` en la carpeta `nube`.

## Construirla desde el código

Además de Node hacen falta [Rust](https://rustup.rs), un compilador de C que sepa generar WebAssembly (`clang` de [LLVM](https://llvm.org) o [zig](https://ziglang.org)) y `wasm-bindgen` de la versión que indica `movil/wasm/Cargo.toml`:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
node movil/construir.mjs          # deja la web en movil/dist
cd movil/nube
npx wrangler@4 dev                # probarla en http://localhost:8787
npx wrangler@4 deploy
```

| Carpeta | Qué hay |
|---|---|
| `../motor` | Datos, cifrado, cálculos y sincronización: el mismo código que usa el PC |
| `wasm` | Ese motor para el navegador: recibe y devuelve JSON |
| `web` | La app: HTML, CSS y JavaScript sin librerías |
| `nube` | El servidor (Cloudflare Worker) |
| `construir.mjs` | Lo junta todo en `dist` |
| `fuentes.py` | Regenera las fuentes y los iconos, solo si se añade alguno |

### Para probar la sincronización

```bash
cd movil/nube && npx wrangler@4 dev --ip 127.0.0.1 --port 8787 --persist-to <carpeta temporal>
cd desktop && FZ_NUBE=http://127.0.0.1:8787 cargo test dos_aparatos    # dos PC contra ese servidor, vacío
cargo run -p finanzillo-movil --example demo -- demo.fzl "clave de prueba"   # copia cifrada con datos ficticios
```

En el iPhone simulado hay que usar `localhost`, no la IP de la red: sin https, Safari y Chrome no dejan instalar la app ni usar Face ID.
