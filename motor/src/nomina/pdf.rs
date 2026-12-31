//! Texto de un PDF con su posición: filas de celdas, de arriba abajo y de
//! izquierda a derecha. Una celda es un trozo de texto separado del siguiente
//! por un hueco grande (una columna de tabla). Todo en memoria: el PDF no se
//! copia ni se guarda.

use std::path::Path;

use pdf_extract::{MediaBox, OutputDev, OutputError, Transform};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Cell {
    pub text: String,
    pub x0: f32,
    pub x1: f32,
}

impl Cell {
    pub fn center(&self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }
    /// Solapan en horizontal (con un margen), como celdas de una misma columna.
    pub fn overlaps(&self, o: &Cell, margin: f32) -> bool {
        self.x0 - margin < o.x1 && o.x0 - margin < self.x1
    }
}

/// Páginas concatenadas: cada fila es una línea de texto de la página.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Page {
    pub rows: Vec<Vec<Cell>>,
}

struct Glyph {
    page: u32,
    x: f32,
    y: f32,
    adv: f32,
    size: f32,
    ch: String,
}

#[derive(Default)]
struct Collector {
    page: u32,
    glyphs: Vec<Glyph>,
}

impl OutputDev for Collector {
    fn begin_page(&mut self, page: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        self.page = page;
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, trm: &Transform, width: f64, _spacing: f64, font_size: f64, ch: &str) -> Result<(), OutputError> {
        let scale = trm.m11.abs().max(trm.m12.abs()) as f32;
        self.glyphs.push(Glyph {
            page: self.page,
            x: trm.m31 as f32,
            y: trm.m32 as f32,
            adv: (width * font_size) as f32 * scale,
            size: font_size as f32 * scale,
            ch: ch.to_string(),
        });
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

/// Lee un PDF del disco y devuelve su texto por filas y celdas.
pub fn read(path: &Path) -> Result<Page, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("No se pudo leer el PDF: {e}"))?;
    read_bytes(&bytes)
}

pub fn read_bytes(bytes: &[u8]) -> Result<Page, String> {
    // La librería de PDF puede entrar en pánico con archivos raros: no debe
    // tirar la app.
    let glyphs = std::panic::catch_unwind(|| -> Result<Vec<Glyph>, String> {
        let doc = pdf_extract::Document::load_mem(bytes).map_err(|_| "No es un PDF válido o está dañado".to_string())?;
        if doc.is_encrypted() {
            return Err("El PDF está protegido con contraseña".into());
        }
        let mut c = Collector::default();
        pdf_extract::output_doc(&doc, &mut c).map_err(|_| "No se ha podido leer el texto del PDF".to_string())?;
        Ok(c.glyphs)
    })
    .map_err(|_| "El PDF tiene un formato que no se puede leer".to_string())??;
    if glyphs.iter().all(|g| g.ch.trim().is_empty()) {
        return Err("El PDF no tiene texto (¿es una imagen escaneada?)".into());
    }
    Ok(group(glyphs))
}

/// Agrupa letras en filas (misma altura) y celdas (huecos grandes).
fn group(mut glyphs: Vec<Glyph>) -> Page {
    // Página por página, de arriba abajo (en PDF la y crece hacia arriba).
    glyphs.sort_by(|a, b| a.page.cmp(&b.page).then(b.y.total_cmp(&a.y)).then(a.x.total_cmp(&b.x)));
    let mut rows: Vec<Vec<Glyph>> = Vec::new();
    for g in glyphs {
        match rows.last_mut() {
            Some(r) if r[0].page == g.page && (r[0].y - g.y).abs() <= (g.size * 0.35).max(1.5) => r.push(g),
            _ => rows.push(vec![g]),
        }
    }
    let mut page = Page::default();
    for mut r in rows {
        r.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut cells: Vec<Cell> = Vec::new();
        let mut last_end = f32::NEG_INFINITY;
        for g in r {
            let gap = g.x - last_end;
            let size = g.size.max(1.0);
            let new_cell = cells.is_empty() || gap > size * 1.1;
            if new_cell {
                if g.ch.trim().is_empty() {
                    continue;
                }
                cells.push(Cell { text: g.ch.clone(), x0: g.x, x1: g.x + g.adv });
            } else {
                let c = cells.last_mut().unwrap();
                if gap > size * 0.17 && !c.text.ends_with(' ') {
                    c.text.push(' ');
                }
                c.text.push_str(&g.ch);
                c.x1 = g.x + g.adv;
            }
            last_end = last_end.max(g.x + g.adv);
        }
        for c in &mut cells {
            c.text = c.text.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        cells.retain(|c| !c.text.is_empty());
        if !cells.is_empty() {
            page.rows.push(cells);
        }
    }
    page
}
