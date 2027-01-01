"""Genera las fuentes y los iconos de la web a partir de los del escritorio.

Solo hace falta si se añade un icono. Uso (necesita fonttools y brotli):
    python movil/fuentes.py <carpeta de egui-phosphor en ~/.cargo/registry/src/…>
"""
import re
import sys
from pathlib import Path

from fontTools import subset

ICONOS = """calendar-blank list-bullets bank chart-pie-slice repeat money scales chart-line-up target calendar
file-text gear-six plus minus x caret-left caret-right caret-down eye eye-slash lock-simple arrows-left-right
pencil-simple copy trash magnifying-glass funnel-simple check checks warning percent cloud-check cloud-slash
cloud-arrow-up cloud arrow-clockwise export download-simple upload-simple key scan-smiley sun moon file-pdf prohibit
arrow-up arrow-down receipt lightbulb notepad device-mobile desktop link play pause squares-four lightning
share-network plus-square text-align-left tag-simple hash floppy-disk info gas-pump road-horizon""".split()

# Latín, puntuación tipográfica, euro, flechas y signos de las cifras.
LETRAS = "U+0020-007E,U+00A0-017F,U+2010-2015,U+2018-201F,U+2022,U+2026,U+2039,U+203A,U+20AC,U+2122,U+2190-2193,U+2212,U+2248,U+2260,U+2264,U+2265"
FUENTES = {
    "Archivo-Regular": "archivo",
    "Archivo-Medium": "archivo-media",
    "ArchivoExpanded-SemiBold": "ancha",
    "ArchivoExpanded-ExtraBold": "enorme",
    "JetBrainsMono-Regular": "mono",
    "JetBrainsMono-Bold": "mono-negra",
}

raiz = Path(__file__).resolve().parent.parent
web = raiz / "movil" / "web"
phosphor = Path(sys.argv[1])


def recorta(origen, destino, unicodes, rasgos="ccmp,locl,mark"):
    subset.main([str(origen), f"--unicodes={unicodes}", "--flavor=woff2", f"--layout-features={rasgos}", f"--output-file={web / 'fuentes' / destino}.woff2"])


for origen, destino in FUENTES.items():
    rasgos = "ccmp,locl,mark" if "Mono" in origen else "kern,tnum,calt,ccmp,locl,mark,mkmk"
    recorta(raiz / "desktop" / "assets" / "fonts" / f"{origen}.ttf", destino, LETRAS, rasgos)

codigo = {}
texto = (phosphor / "src" / "variants" / "codepoints.rs").read_text(encoding="utf-8")
for nombre in ICONOS:
    m = re.search(r"pub const %s: &str = \"(.+?)\";" % nombre.upper().replace("-", "_"), texto)
    if not m:
        sys.exit(f"No existe el icono {nombre}")
    c = m.group(1)
    codigo[nombre] = int(c[3:-1], 16) if c.startswith("\\u{") else ord(c)
recorta(phosphor / "res" / "Phosphor-Light.ttf", "iconos", ",".join(f"U+{c:04X}" for c in codigo.values()), "")
lineas = "".join(f"  '{n}': '\\u{c:04x}',\n" for n, c in codigo.items())
(web / "iconos.js").write_text(
    f"// Generado por movil/fuentes.py: iconos de Phosphor (licencia MIT).\nexport const ICONOS = {{\n{lineas}}};\n", encoding="utf-8", newline="\n"
)
