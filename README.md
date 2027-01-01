<p align="center">
  <img src="desktop/assets/icon-256.png" width="96" alt="Icono de FinanZillo: una salamandra morada con barras">
</p>

<h1 align="center">FinanZillo</h1>

<p align="center">
  <b>Tus gastos, ingresos y patrimonio, en el PC y en el iPhone. En un único archivo cifrado que solo abres tú.</b><br>
  App de escritorio nativa para Windows, escrita en Rust, y la misma app en el iPhone. En español y en euros.
</p>

<p align="center">
  <a href="https://github.com/adrmoralf/FinanZillo/releases/latest"><b>⬇ Descargar para Windows</b></a> · <a href="movil/README.md"><b>Ponerla en el iPhone</b></a>
</p>

![Pantalla del mes: saldo del mes en grande, anillos de gastos e ingresos por categoría, el pulso de gasto de 12 meses y, a la derecha, cuentas, patrimonio y presupuestos](docs/capturas/mes.png)

> Las capturas usan **datos ficticios** generados con `finanzillo --demo` (también las nóminas, de una «Empresa Demo SL»). Ningún dato es real.

## Qué es

FinanZillo es una app de finanzas personales hecha para usarse a diario: apuntas un gasto en segundos con el teclado y ves de un vistazo cómo va el mes, en qué se va el dinero y cuánto patrimonio tienes. Todo se guarda en tu PC, en **un único archivo cifrado con tu contraseña**, sin registro ni servidor. Si además la quieres en el iPhone, los dos se sincronizan a través de **tu propia nube**, que solo ve el archivo cifrado.

- **Apuntar en segundos**: `Ctrl+N` abre el movimiento con el importe en grande; escribes el concepto (si ya lo usaste, propone categoría y cuenta), eliges la categoría con un clic o tecleando sus primeras letras y `Ctrl+Enter`. Con «Deshacer» por si acaso. El importe admite cuentas: `12,50+3*2`.
- **El mes de un vistazo**: saldo del mes, proyección al cierre, media diaria, días sin gastar, **anillos de gastos e ingresos por categoría** (pasa el ratón para resaltar, clic para ver la categoría) y el **pulso**: el gasto diario de los últimos 12 meses dibujado como líneas apiladas (clic en una línea para ir a ese mes).
- **Cuentas que cuadran con el banco**: saldo inicial por cuenta, transferencias, ajuste para cuadrar con el saldo real y **cuentas remuneradas con TAE**: el interés se calcula a diario, neto del 19 % que retiene el banco, y el último día de cada mes se apunta como ingreso (editable si el banco pagó otra cifra). Si la TAE cambia, indicas desde qué día.
- **Presupuestos** por categoría y total, con historial por mes y el **ritmo de gasto** frente al mes anterior.
- **Recurrentes**: nómina, alquiler, suscripciones, traspasos y aportaciones a inversiones se apuntan solos cada mes. Detecta pagos repetidos que parecen suscripciones.
- **Inversiones** con precio en vivo (Yahoo Finance o CoinGecko) o manual, compras y ventas con su ganancia realizada, y las posiciones ya vendidas aparte. Muestra la bolsa y la hora de cada cotización, descarta precios de más de una semana (y propone el símbolo de Xetra) y permite **cuadrar con tu bróker** escribiendo sus participaciones o su valor actual. Los fondos se buscan por su ISIN. Al crear una inversión puedes poner tu **aportación mensual**: queda en curso hasta que se publica el precio con el que entra, las participaciones se calculan solas y luego las cuadras con tu bróker.
- **Nóminas**: importas tus nóminas en PDF (una o muchas a la vez) y la app lee periodo, conceptos, cotizaciones, IRPF, líquido y lo que paga la empresa por ti, sin guardar el PDF. Las vincula con el ingreso de nómina de tus movimientos y lo cuadra con el líquido real. Muestra la evolución mes a mes, un resumen anual para la renta, el coste para la empresa y avisos (nómina sin importar, cambios respecto al mes anterior, IRPF retenido bajo). Si un PDF tiene un formato que no conoce, lo completas una vez y aprende dónde está cada dato.
- **Renta**: estimación de tu declaración del IRPF por año, con tus nóminas, los intereses de tus cuentas y tus ventas de inversiones (se venden primero las participaciones más antiguas, como pide Hacienda). Te dice si estás obligado a declarar y si te saldrá a pagar o a devolver, y explica el cálculo paso a paso con la escala estatal, la de tu comunidad autónoma (las 15 de régimen común), la del ahorro, el mínimo personal y la reducción por rendimientos del trabajo. Orientativo: no aplica deducciones autonómicas ni familiares.
- **Gasolina** (opcional): al apuntar un repostaje añades lo que costaba el litro y los km que has hecho, y te dice al momento cuánto gastas a los 100 km en euros y en litros. En su sección, las medias del último año, lo que te cuesta al mes y si el último depósito salió más caro por el precio o por el consumo.
- **Objetivos de ahorro** con fecha límite y cuota mensual sugerida.
- **Vista anual** e **informe mensual** con conclusiones automáticas, exportable a **PDF**, HTML y Markdown.
- **En el iPhone**, con todas las secciones, sin conexión y con Face ID. Lo que apuntas en un aparato aparece en el otro.
- **Gastos rápidos** de un clic, etiquetas, filtros y búsqueda, importación y exportación **CSV**, modo privacidad (`Ctrl+H`) y tema claro u oscuro.

## Capturas

| | |
|---|---|
| ![Movimientos agrupados por día con filtros](docs/capturas/movimientos.png) | ![Presupuestos con el ritmo de gasto frente al mes anterior](docs/capturas/presupuestos.png) |
| **Movimientos**: filtros por mes, tipo, categoría, cuenta, importe y texto o `#etiqueta`. | **Presupuestos**: ritmo de gasto del mes frente al anterior y la línea del presupuesto. |
| ![Cuentas con evolución del patrimonio](docs/capturas/cuentas.png) | ![Ficha de una categoría](docs/capturas/mes-ficha.png) |
| **Cuentas**: patrimonio, evolución diaria y saldos con su TAE. | **Ficha de categoría**: 12 meses, media, presupuesto y sus movimientos. |
| ![Informe mensual](docs/capturas/informe.png) | ![Vista anual](docs/capturas/anual.png) |
| **Informe** del mes con conclusiones, exportable a PDF. | **Año**: mes a mes y en qué se fue el dinero. |
| ![Inversiones](docs/capturas/inversiones.png) | ![Tema claro](docs/capturas/mes-claro.png) |
| **Inversiones** con su línea de 30 días. | **Tema claro**. |
| ![Nuevo movimiento](docs/capturas/mes-nuevo.png) | ![Objetivos de ahorro](docs/capturas/objetivos.png) |
| **Nuevo movimiento** (`Ctrl+N`): importe grande, categorías con su color. | **Objetivos** de ahorro con su cuota mensual. |
| ![Nóminas: cifras del año, gráfica mes a mes y lista](docs/capturas/nominas.png) | ![Renta: resultado estimado y cálculo paso a paso](docs/capturas/renta.png) |
| **Nóminas**: importadas desde PDF, con su evolución y los cambios de un mes a otro. | **Renta**: si estás obligado, cuánto saldría y el cálculo explicado. |
| ![Ficha de una nómina](docs/capturas/nominas-ficha.png) | ![Recurrentes y suscripciones detectadas](docs/capturas/recurrentes.png) |
| **Ficha de una nómina**: devengos, deducciones y lo que paga la empresa. | **Recurrentes** y suscripciones detectadas. |

**En el iPhone**

![La app en el iPhone: el mes, un movimiento nuevo, la lista de movimientos y los presupuestos](docs/capturas/iphone.png)

<p align="center"><img src="docs/capturas/bloqueo.png" width="480" alt="Pantalla de desbloqueo con contraseña"></p>

## Privacidad y seguridad

- **Un único archivo cifrado**: `%APPDATA%\FinanZillo\finanzillo.fzl`. La base de datos (SQLite) vive en memoria; al guardar se cifra entera con **XChaCha20-Poly1305** y una clave derivada de tu contraseña con **Argon2id** (64 MiB, 3 pasadas). En disco nunca hay una copia sin cifrar. Cualquier manipulación del archivo se detecta.
- **Sin la contraseña no hay recuperación.** Guárdala en un gestor de contraseñas.
- Se guarda solo (y de forma atómica) y guarda una **copia cifrada** por día en `%APPDATA%\FinanZillo\copias` (las 30 últimas), que se pone al día mientras usas la app. Puedes añadir una carpeta externa, por ejemplo de OneDrive: las copias siguen cifradas.
- Se bloquea con `Ctrl+L` y tras 15 minutos sin uso (configurable).
- **Entrar con el PIN de Windows** (opcional, en Ajustes): Windows Hello (PIN, huella o cara) firma con una clave guardada en el chip de seguridad del equipo y de esa firma sale la clave que abre el archivo. El PIN no se guarda en ningún sitio y la contraseña sigue valiendo siempre.
- La app solo sale a internet para los **precios de inversiones** que tú añadas (Yahoo Finance o CoinGecko) y, si enlazas el iPhone, para hablar con **tu nube**. Sin ninguna de las dos cosas no sale a la red.
- **Tu nube** es un servidor en tu propia cuenta gratuita de Cloudflare. Recibe el mismo archivo ya cifrado (rechaza cualquier otra cosa), y la contraseña no se envía. Cada aparato entra con su propio permiso, que se da con un código de un solo uso y se puede quitar. Protege esa cuenta con la verificación en dos pasos: [qué protege y qué no](movil/README.md#seguridad-qué-protege-y-qué-no).
- Lo que **exportas** (CSV, HTML, PDF) no va cifrado: guárdalo donde corresponda.
- De las **nóminas** solo se guardan los datos económicos y laborales, dentro del archivo cifrado. El PDF no se copia y el DNI, el número de la Seguridad Social y la cuenta bancaria no se leen.

## Instalar

1. Descarga `FinanZillo-X.Y.Z-instalador.exe` de la [última release](https://github.com/adrmoralf/FinanZillo/releases/latest) y, si quieres, comprueba su suma con `SHA256SUMS.txt`.
2. Ejecútalo. Se instala **solo para tu usuario**, sin permisos de administrador. Como el instalador no está firmado, Windows puede avisar con SmartScreen: «Más información» → «Ejecutar de todas formas».
3. Al abrir FinanZillo por primera vez, crea tu contraseña: se crea un archivo de datos nuevo y vacío, con unas categorías de partida. Puedes importar un CSV de tu banco (Ajustes) o una base de FinanZillo que ya tuvieras.

Desinstalar no borra tus datos. Requisitos: Windows 10 u 11 de 64 bits.

### En el iPhone

Se instala desde Safari, sin App Store ni cuenta de desarrollador, y no caduca. Necesita iOS 18 para Face ID y una cuenta gratuita de Cloudflare. Los pasos están en [movil/README.md](movil/README.md).

### Probar con datos de ejemplo

```powershell
& "$env:LOCALAPPDATA\Programs\FinanZillo\finanzillo.exe" --demo "$env:TEMP\finanzillo-demo.db"
```

Después, en la pantalla de creación, pulsa «Importar una base de datos…» y elige ese archivo. Son los mismos datos ficticios de las capturas.

## Atajos de teclado

| Atajo | Acción |
|---|---|
| `Ctrl+N` · `Ctrl+Enter` | Nuevo movimiento · guardarlo |
| `Ctrl+T` | Transferencia entre cuentas |
| `Ctrl+F` | Buscar movimientos |
| `Alt+←` / `Alt+→` | Mes anterior / siguiente |
| `Ctrl+1` … `Ctrl+0` | Ir a cada sección |
| `Ctrl+H` · `Ctrl+L` · `Ctrl+S` | Ocultar importes · bloquear · guardar ya |
| `Esc` · `F1` | Cerrar diálogo · ayuda |

## Compilar desde el código

Necesitas [Rust](https://rustup.rs) (toolchain MSVC) y, para el instalador, [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```bash
cd desktop
cargo test --workspace     # pruebas: cifrado, cálculos, sincronización, nóminas, CSV, pantallas…
cargo run                  # versión de desarrollo
cargo build --release      # target/release/finanzillo.exe
"%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" installer\finanzillo.iss   # → target/instalador/
```

Las releases se generan solas: al subir una etiqueta `vX.Y.Z`, GitHub Actions prueba, compila, crea el instalador y publica la release ([`.github/workflows/release.yml`](.github/workflows/release.yml)).

| Carpeta | Qué hace |
|---|---|
| `motor/` | Lo que comparten el PC y el iPhone: base de datos (`db.rs`), cifrado (`cifrado.rs`), cálculos (`ledger/`), nóminas en PDF (`nomina/`), sincronización (`sync.rs`, `nube.rs`) y datos ficticios (`demo.rs`) |
| `desktop/` | La app de Windows: interfaz con [egui](https://github.com/emilk/egui) (`ui/`), copias y escritura del archivo (`store.rs`), conexión con la nube (`nube.rs`) y PIN de Windows (`hello.rs`) |
| `movil/` | La app del iPhone y su servidor: ver [movil/README.md](movil/README.md) |

## Diseño

El sistema visual («Catálogo Factory»: negro mate, cifras grandes, filetes de un píxel y color solo con función) está documentado en [DESIGN.md](DESIGN.md). Tipografías [Archivo](https://github.com/Omnibus-Type/Archivo) y [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) (licencia OFL, incluidas en `desktop/assets/fonts`) e iconos [Phosphor](https://phosphoricons.com) (MIT).

## Licencia

[MIT](LICENSE).
