//! Paleta industrial de la casa para las categorías: los bloques de la funda y
//! tonos derivados. Cada color guardado se pinta con su equivalente.

use std::collections::HashMap;

use crate::ledger::Category;

/// (color guardado, color con el que se pinta)
pub const INDUSTRIAL: [(u32, u32); 17] = [
    (0x2a78d6, 0x5b8cff), // azul
    (0x1baf7a, 0x2fd1a0), // verde agua
    (0xeda100, 0xffd23f), // amarillo
    (0x008300, 0x9be15d), // verde lima (derivado)
    (0x4a3aa7, 0xb98cff), // violeta
    (0xe34948, 0xff5a36), // rojo señal
    (0xe87ba4, 0xff8fb1), // rosa (derivado)
    (0xeb6834, 0xff9a3d), // naranja (derivado)
    (0x1c5cab, 0x9ec0ff), // azul claro (derivado)
    (0xc98500, 0xffe68a), // amarillo claro (derivado)
    (0x898781, 0x8b8b90), // gris industrial
    // Tonos extra (derivados de los bloques) para cuando hay más categorías que
    // huecos: sin color guardado propio, solo se asignan si los anteriores se agotan.
    (0xf4f4f2, 0xe6e6e1), // blanco de la funda
    (0x9a7cff, 0xdcc8ff), // violeta claro
    (0x5fd6b0, 0x9af0d4), // verde agua claro
    (0x2f5cff, 0x3d6bff), // azul intenso
    (0xc8743a, 0xd08a4e), // cobre
    (0xb8c25a, 0xc9d16a), // oliva
];

/// Colores para elegir al crear una categoría.
pub const SWATCHES: [&str; 11] =
    ["#2a78d6", "#1baf7a", "#eda100", "#008300", "#4a3aa7", "#e34948", "#e87ba4", "#eb6834", "#1c5cab", "#c98500", "#898781"];

fn rgb(v: u32) -> (f32, f32, f32) {
    (((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32)
}

fn dist(a: u32, b: u32) -> f32 {
    let ((r1, g1, b1), (r2, g2, b2)) = (rgb(a), rgb(b));
    (r1 - r2).powi(2) + (g1 - g2).powi(2) + (b1 - b2).powi(2)
}

fn parse(hex: &str) -> u32 {
    u32::from_str_radix(hex.trim().trim_start_matches('#'), 16).unwrap_or(0x898781)
}

/// Con qué se pinta un color guardado (el más parecido si es uno propio).
pub fn paint(hex: &str) -> u32 {
    let v = parse(hex);
    INDUSTRIAL.iter().min_by(|a, b| dist(v, a.0).total_cmp(&dist(v, b.0))).map_or(0x8b8b90, |x| x.1)
}

/// Reparte la paleta: cada categoría (la más usada primero) recibe el tono más
/// cercano a su color guardado que siga libre, para que dos categorías no
/// compartan color aunque en los datos tengan el mismo. Gastos e ingresos se
/// reparten por separado (nunca se ven juntos en la misma gráfica).
pub fn assign(cats: &[Category]) -> HashMap<i64, u32> {
    let mut map = HashMap::new();
    for ty in ["gasto", "ingreso"] {
        // Las más usadas eligen primero; las archivadas van al final. «Otros»
        // va delante de todas: el gris es suyo aunque aún no tenga movimientos.
        let uses = |c: &Category| match c.name.as_str() {
            "Otros" | "Otros ingresos" => i64::MAX,
            _ if c.archived => -1,
            _ => c.usage_count,
        };
        let mut list: Vec<&Category> = cats.iter().filter(|c| c.ty == ty).collect();
        list.sort_by(|a, b| uses(b).cmp(&uses(a)).then(a.id.cmp(&b.id)));
        let mut used: Vec<u32> = Vec::new();
        for c in list {
            let v = parse(&c.color);
            let mut order: Vec<&(u32, u32)> = INDUSTRIAL.iter().collect();
            order.sort_by(|a, b| dist(v, a.0).total_cmp(&dist(v, b.0)));
            let pick = order.iter().find(|x| !used.contains(&x.1)).map_or(order[0].1, |x| x.1);
            used.push(pick);
            map.insert(c.id, pick);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dos_categorias_no_comparten_color() {
        let core = crate::demo::build().unwrap();
        let cats = core.categories(true);
        let map = assign(&cats);
        for ty in ["gasto", "ingreso"] {
            let mut v: Vec<u32> = cats.iter().filter(|c| c.ty == ty).map(|c| map[&c.id]).collect();
            let n = v.len();
            v.sort();
            v.dedup();
            assert_eq!(v.len(), n.min(INDUSTRIAL.len()));
        }
        let others = cats.iter().find(|c| c.name == "Otros").unwrap();
        assert_eq!(map[&others.id], 0x8b8b90);
        assert_eq!(paint("#2a78d6"), 0x5b8cff);
        assert_eq!(paint("no es un color"), 0x8b8b90);
    }
}
