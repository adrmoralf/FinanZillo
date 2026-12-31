//! Nóminas en PDF: lectura y aprendizaje de formatos.
//!
//! De la nómina solo se sacan datos económicos y de contexto laboral
//! (empresa, puesto, categoría, periodo, conceptos, bases, cotizaciones y
//! líquido). Los datos de identidad (DNI, nº de afiliación, cuenta) no se
//! leen nunca: no hay ningún campo para ellos.
//!
//! Tres vías, por orden:
//! 1. Formato de tabla con cabeceras («DEVENGOS», «DEDUCCIONES»,
//!    «T. DEVENGADO», «Líquido a percibir»…), el habitual de los programas de
//!    nóminas españoles.
//! 2. Formatos aprendidos: cuando un PDF no se reconoce, el usuario rellena el
//!    formulario y se guarda, para cada campo, junto a qué rótulo estaba su
//!    valor (debajo o a la derecha). Solo se guardan rótulos, nunca valores.
//! 3. Lo que se pueda deducir por palabras clave, para rellenar el formulario.

pub mod pdf;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::util;
use pdf::{Cell, Page};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Devengo,
    Deduccion,
    Empresa,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Devengo => "devengo",
            Side::Deduccion => "deduccion",
            Side::Empresa => "empresa",
        }
    }
    pub fn parse(s: &str) -> Side {
        match s {
            "deduccion" => Side::Deduccion,
            "empresa" => Side::Empresa,
            _ => Side::Devengo,
        }
    }
}

/// Tipo de nómina.
pub const KINDS: [(&str, &str); 4] = [("mensual", "Mensual"), ("extra", "Paga extra"), ("atrasos", "Atrasos"), ("finiquito", "Finiquito")];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub side: Side,
    pub code: String,
    pub concept: String,
    pub qty: f64,
    pub price_cents: i64,
    pub base_cents: i64,
    /// Porcentaje (4,70 → 4.7).
    pub rate: f64,
    pub amount_cents: i64,
    /// Percepción salarial (cotiza). Las no salariales van marcadas con «-».
    pub salarial: bool,
}

impl Default for Line {
    fn default() -> Self {
        Line { side: Side::Devengo, code: String::new(), concept: String::new(), qty: 0.0, price_cents: 0, base_cents: 0, rate: 0.0, amount_cents: 0, salarial: true }
    }
}

/// Nómina leída (o escrita a mano), antes de guardarla.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub employer: String,
    pub job_title: String,
    pub category: String,
    pub kind: String,
    pub period_from: String,
    pub period_to: String,
    pub days: i64,
    pub pay_date: String,
    pub gross_cents: i64,
    pub deductions_cents: i64,
    pub net_cents: i64,
    pub base_cc_cents: i64,
    pub base_cp_cents: i64,
    pub base_irpf_cents: i64,
    pub irpf_pct: f64,
    pub irpf_cents: i64,
    pub ss_cents: i64,
    pub employer_ss_cents: i64,
    pub lines: Vec<Line>,
}

impl Draft {
    pub fn sum(&self, side: Side) -> i64 {
        self.lines.iter().filter(|l| l.side == side).map(|l| l.amount_cents).sum()
    }

    /// Rellena lo que se puede calcular a partir de las líneas y los totales.
    pub fn complete(&mut self) {
        if self.gross_cents == 0 {
            self.gross_cents = self.sum(Side::Devengo);
        }
        if self.deductions_cents == 0 {
            self.deductions_cents = self.sum(Side::Deduccion);
        }
        if self.net_cents == 0 && self.gross_cents > 0 {
            self.net_cents = self.gross_cents - self.deductions_cents;
        }
        let ded: Vec<&Line> = self.lines.iter().filter(|l| l.side == Side::Deduccion).collect();
        if self.irpf_cents == 0 {
            self.irpf_cents = ded.iter().filter(|l| is_irpf(&l.concept)).map(|l| l.amount_cents).sum();
        }
        if self.irpf_pct == 0.0 {
            self.irpf_pct = ded.iter().find(|l| is_irpf(&l.concept) && l.rate > 0.0).map(|l| l.rate).unwrap_or_else(|| {
                if self.irpf_cents > 0 && self.base_irpf_cents > 0 { round2(self.irpf_cents as f64 * 100.0 / self.base_irpf_cents as f64) } else { 0.0 }
            });
        }
        if self.ss_cents == 0 {
            self.ss_cents = ded.iter().filter(|l| is_ss(&l.concept)).map(|l| l.amount_cents).sum();
        }
        if self.employer_ss_cents == 0 {
            self.employer_ss_cents = self.sum(Side::Empresa);
        }
        if self.pay_date.is_empty() {
            self.pay_date = self.period_to.clone();
        }
        if self.kind.is_empty() {
            self.kind = "mensual".into();
        }
    }

    /// Avisos de cuadre (no impiden guardar).
    pub fn checks(&self) -> Vec<String> {
        let mut v = Vec::new();
        let dev = self.sum(Side::Devengo);
        let ded = self.sum(Side::Deduccion);
        if !self.lines.is_empty() && dev != 0 && (dev - self.gross_cents).abs() > 1 {
            v.push(format!("Los devengos suman {} y el total devengado es {}", util::eur(dev), util::eur(self.gross_cents)));
        }
        if ded != 0 && (ded - self.deductions_cents).abs() > 1 {
            v.push(format!("Las deducciones suman {} y el total a deducir es {}", util::eur(ded), util::eur(self.deductions_cents)));
        }
        if self.gross_cents > 0 && (self.gross_cents - self.deductions_cents - self.net_cents).abs() > 1 {
            v.push("Devengado − deducciones no coincide con el líquido".into());
        }
        v
    }

    /// Faltan datos imprescindibles para guardarla.
    pub fn missing(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if util::parse_date(&self.period_from).is_none() {
            v.push("inicio del periodo");
        }
        if util::parse_date(&self.period_to).is_none() {
            v.push("fin del periodo");
        }
        if self.net_cents <= 0 {
            v.push("líquido a percibir");
        }
        v
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Sin tildes y en minúsculas, para comparar rótulos.
pub fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'Á' => 'a',
            'é' | 'É' => 'e',
            'í' | 'Í' => 'i',
            'ó' | 'Ó' => 'o',
            'ú' | 'Ú' | 'ü' | 'Ü' => 'u',
            'ñ' | 'Ñ' => 'n',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// Rótulo comparable: sin tildes, minúsculas, solo letras y dígitos.
fn key(s: &str) -> String {
    fold(s).chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn is_irpf(concept: &str) -> bool {
    let k = key(concept);
    k.contains("irpf") || k.contains("retencion")
}

fn is_ss(concept: &str) -> bool {
    let k = key(concept);
    ["cotizacion", "contingencias", "desempleo", "formacion", "equidad", "solidaridad", "mei"].iter().any(|w| k.contains(w))
}

/// Importe con coma decimal («1.234,56», «12,34», «-3,10»).
pub fn money(s: &str) -> Option<i64> {
    let t = s.trim().trim_end_matches('€').trim();
    let ok = !t.is_empty() && t.contains(',') && t.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '-' | '+'));
    if !ok || t.chars().filter(|c| *c == ',').count() != 1 {
        return None;
    }
    let dec = t.rsplit(',').next().unwrap_or("");
    if dec.len() != 2 {
        return None;
    }
    util::parse_amount_cents(t)
}

/// Porcentaje «23,60%» o «(4,70%)» → 23.6
pub fn percent(s: &str) -> Option<f64> {
    let i = s.find('%')?;
    let head = s[..i].trim_end();
    let start = head.rfind(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.')).map(|p| p + 1).unwrap_or(0);
    let n = &head[start..];
    if n.is_empty() {
        return None;
    }
    n.replace('.', "").replace(',', ".").parse().ok()
}

/// Tipo entre paréntesis sin «%»: «Cotización Contingencias Comunes(4.70)».
fn paren_rate(s: &str) -> Option<f64> {
    let a = s.rfind('(')?;
    let b = s[a..].find(')')? + a;
    let n: f64 = s[a + 1..b].trim().replace(',', ".").parse().ok()?;
    (n > 0.0 && n < 60.0).then_some(n)
}

fn number(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '.') {
        return None;
    }
    t.replace('.', "").replace(',', ".").parse().ok()
}

fn is_numeric(s: &str) -> bool {
    money(s).is_some() || number(s).is_some() || percent(s).is_some_and(|_| s.trim().ends_with('%'))
}

/// Fechas en castellano dentro de un texto: «31 de Marzo de 2027»,
/// «1 Marzo 2027», «31/03/2027».
pub fn dates_in(s: &str) -> Vec<NaiveDate> {
    let mut out = Vec::new();
    let words: Vec<String> = fold(s).replace([',', '.'], " ").split_whitespace().map(String::from).filter(|w| w != "de" && w != "del").collect();
    let mut i = 0;
    while i < words.len() {
        let w = &words[i];
        // dd/mm/aaaa
        let parts: Vec<&str> = w.split(['/', '-']).collect();
        if parts.len() == 3 {
            if let (Ok(d), Ok(m), Ok(y)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>(), parts[2].parse::<i32>()) {
                let y = if y < 100 { 2000 + y } else { y };
                if let Some(dt) = NaiveDate::from_ymd_opt(y, m, d) {
                    out.push(dt);
                }
            }
            i += 1;
            continue;
        }
        if let Ok(d) = w.parse::<u32>() {
            if i + 2 < words.len() {
                if let Some(m) = util::MESES.iter().position(|n| *n == words[i + 1]) {
                    if let Ok(y) = words[i + 2].parse::<i32>() {
                        if let Some(dt) = NaiveDate::from_ymd_opt(y, m as u32 + 1, d) {
                            out.push(dt);
                            i += 3;
                            continue;
                        }
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// Tipo de nómina por el texto del periodo o de los conceptos.
fn kind_from(text: &str) -> Option<&'static str> {
    let k = fold(text);
    if k.contains("finiquito") || k.contains("liquidacion") {
        Some("finiquito")
    } else if k.contains("atraso") {
        Some("atrasos")
    } else if k.contains("extra") && !k.contains("prorrat") {
        Some("extra")
    } else if k.contains("mensual") {
        Some("mensual")
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Búsqueda por rótulos
// ---------------------------------------------------------------------------

/// Posición de la primera celda cuyo rótulo coincide (sin tildes ni signos).
fn find_label(page: &Page, label: &str) -> Option<(usize, usize)> {
    let want = key(label);
    if want.is_empty() {
        return None;
    }
    for (r, row) in page.rows.iter().enumerate() {
        for (i, c) in row.iter().enumerate() {
            if key(&c.text) == want {
                return Some((r, i));
            }
        }
    }
    // Si no hay coincidencia exacta, una celda que empiece por el rótulo.
    for (r, row) in page.rows.iter().enumerate() {
        for (i, c) in row.iter().enumerate() {
            if key(&c.text).starts_with(&want) {
                return Some((r, i));
            }
        }
    }
    None
}

/// Celda debajo de un rótulo (en las 3 filas siguientes, misma columna).
fn below<'a>(page: &'a Page, at: (usize, usize)) -> Option<&'a Cell> {
    let label = &page.rows[at.0][at.1];
    for row in page.rows.iter().skip(at.0 + 1).take(3) {
        // La celda que más solapa con el rótulo.
        let best = row
            .iter()
            .filter(|c| c.overlaps(label, 6.0))
            .min_by(|a, b| (a.center() - label.center()).abs().total_cmp(&(b.center() - label.center()).abs()));
        if let Some(c) = best {
            return Some(c);
        }
    }
    None
}

/// Celda a la derecha de un rótulo, en la misma fila.
fn right_of<'a>(page: &'a Page, at: (usize, usize)) -> Option<&'a Cell> {
    page.rows[at.0].get(at.1 + 1)
}

fn below_text(page: &Page, label: &str) -> Option<String> {
    find_label(page, label).and_then(|at| below(page, at)).map(|c| c.text.clone())
}

fn below_money(page: &Page, label: &str) -> Option<i64> {
    find_label(page, label).and_then(|at| below(page, at)).and_then(|c| money(&c.text))
}

/// Importe junto a un rótulo: a la derecha o debajo, el más cercano.
fn near_money(page: &Page, label: &str) -> Option<i64> {
    let at = find_label(page, label)?;
    if let Some(v) = page.rows[at.0][at.1 + 1..].iter().find_map(|c| money(&c.text)) {
        return Some(v);
    }
    let l = &page.rows[at.0][at.1];
    for row in page.rows.iter().skip(at.0 + 1).take(4) {
        if let Some(v) = row.iter().filter(|c| c.overlaps(l, 60.0)).find_map(|c| money(&c.text)) {
            return Some(v);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 1. Formato de tabla
// ---------------------------------------------------------------------------

/// Lee una nómina con el formato de tabla habitual. `None` si no lo es.
pub fn parse_table(page: &Page) -> Option<Draft> {
    let gross = below_money(page, "T. DEVENGADO").or_else(|| below_money(page, "TOTAL DEVENGADO"))?;
    let net = near_money(page, "Líquido a Percibir").or_else(|| near_money(page, "Líquido total a percibir"))?;
    let mut d = Draft { gross_cents: gross, net_cents: net, ..Default::default() };
    d.deductions_cents = below_money(page, "T. A DEDUCIR").or_else(|| below_money(page, "TOTAL A DEDUCIR")).unwrap_or(0);
    d.employer = below_text(page, "EMPRESA").unwrap_or_default();
    d.job_title = below_text(page, "PUESTO DE TRABAJO").unwrap_or_default();
    d.category = below_text(page, "CATEGORIA").unwrap_or_default();
    d.base_cc_cents = below_money(page, "BASE C.C.").unwrap_or(0);
    d.base_cp_cents = below_money(page, "BASE A.T. Y DES").unwrap_or(0);
    d.base_irpf_cents = below_money(page, "BASE I.R.P.F.").unwrap_or(0);
    d.days = below_text(page, "TOT.DÍAS").and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    if let Some(p) = below_text(page, "PERIODO") {
        let ds = dates_in(&p);
        if ds.len() >= 2 {
            d.period_from = util::fmt_date(ds[0]);
            d.period_to = util::fmt_date(ds[1]);
        } else if let Some(one) = ds.first() {
            // Finiquito: una sola fecha (la de la baja).
            d.period_from = util::fmt_date(*one);
            d.period_to = util::fmt_date(*one);
        }
        d.kind = kind_from(&p).unwrap_or("").to_string();
    }
    if let Some(f) = below_text(page, "FECHA") {
        if let Some(dt) = dates_in(&f).first() {
            d.pay_date = util::fmt_date(*dt);
        }
    }
    d.lines = table_lines(page);
    d.lines.extend(employer_lines(page));
    if d.kind.is_empty() || d.kind == "mensual" {
        // Una nómina que solo trae una paga extra, atrasos o finiquito.
        let dev: Vec<&Line> = d.lines.iter().filter(|l| l.side == Side::Devengo).collect();
        if !dev.is_empty() {
            let kinds: Vec<Option<&str>> = dev.iter().map(|l| kind_from(&l.concept)).collect();
            if let Some(Some(k)) = kinds.first() {
                if kinds.iter().all(|x| x == &Some(*k)) && *k != "mensual" {
                    d.kind = k.to_string();
                }
            }
        }
    }
    d.complete();
    Some(d)
}

/// Líneas de devengos y deducciones: entre la cabecera de la tabla y la fila
/// de totales. La columna del importe decide si es devengo o deducción.
fn table_lines(page: &Page) -> Vec<Line> {
    let Some(head) = page.rows.iter().position(|r| {
        let ks: Vec<String> = r.iter().map(|c| key(&c.text)).collect();
        ks.iter().any(|k| k.starts_with("devengo")) && ks.iter().any(|k| k.starts_with("deduccion"))
    }) else {
        return Vec::new();
    };
    let col = |w: &str| page.rows[head].iter().find(|c| key(&c.text).starts_with(w)).cloned();
    let (Some(dev_col), Some(ded_col)) = (col("devengo"), col("deduccion")) else { return Vec::new() };
    let mut out = Vec::new();
    for row in page.rows.iter().skip(head + 1) {
        let first = key(&row[0].text);
        if first.starts_with("remtotal") || first.starts_with("totaldevengado") || row.iter().any(|c| key(&c.text).starts_with("tdevengado")) {
            break;
        }
        // Importe: la última celda con formato de dinero.
        let Some(amt_i) = row.iter().rposition(|c| money(&c.text).is_some()) else { continue };
        let amt = &row[amt_i];
        let Some(concept_i) = row[..amt_i].iter().rposition(|c| !is_numeric(&c.text)) else { continue };
        let raw = row[concept_i].text.trim().to_string();
        let side = if (amt.center() - ded_col.center()).abs() < (amt.center() - dev_col.center()).abs() { Side::Deduccion } else { Side::Devengo };
        let salarial = !raw.starts_with('-');
        let concept = raw.trim_start_matches(['*', '-']).trim().to_string();
        let nums: Vec<&Cell> = row[..concept_i].iter().filter(|c| is_numeric(&c.text)).collect();
        // Antes del concepto: cuantía, precio y código (el código es un entero).
        let mut code = String::new();
        let mut qp: Vec<&Cell> = nums.clone();
        if let Some(last) = nums.last() {
            if last.text.chars().all(|c| c.is_ascii_digit()) {
                code = last.text.clone();
                qp.pop();
            }
        }
        out.push(Line {
            side,
            code,
            rate: percent(&concept).or_else(|| paren_rate(&concept)).unwrap_or(0.0),
            concept,
            qty: qp.first().and_then(|c| number(&c.text)).unwrap_or(0.0),
            price_cents: qp.get(1).and_then(|c| money(&c.text)).unwrap_or(0),
            base_cents: 0,
            amount_cents: money(&amt.text).unwrap_or(0),
            salarial,
        });
    }
    out
}

/// Aportación de la empresa: filas con base, tipo e importe tras la cabecera
/// «APORTACIÓN EMPRESA». Las filas «Total» toman el nombre de su apartado.
fn employer_lines(page: &Page) -> Vec<Line> {
    let Some(head) = page.rows.iter().position(|r| r.iter().any(|c| key(&c.text).starts_with("aportacionempresa"))) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut section = String::new();
    // Los apartados («Contingencias comunes») empiezan más a la izquierda que
    // sus filas de detalle.
    let margin = page.rows.iter().skip(head + 1).map(|r| r[0].x0).fold(f32::INFINITY, f32::min);
    for row in page.rows.iter().skip(head + 1) {
        let texts: Vec<&Cell> = row.iter().filter(|c| !is_numeric(&c.text)).collect();
        let pct_i = row.iter().position(|c| c.text.trim().ends_with('%') && percent(&c.text).is_some());
        let moneys: Vec<i64> = row.iter().filter_map(|c| money(&c.text)).collect();
        let (base, rate, amount) = match pct_i {
            Some(pi) => {
                let Some(amount) = row[pi + 1..].iter().find_map(|c| money(&c.text)) else { continue };
                (row[..pi].iter().rev().find_map(|c| money(&c.text)).unwrap_or(0), percent(&row[pi].text).unwrap_or(0.0), amount)
            }
            // Sin tipo: base e importe.
            None if moneys.len() >= 2 => (moneys[0], 0.0, *moneys.last().unwrap()),
            None => {
                if row.len() == 1 && texts.len() == 1 && row[0].x0 <= margin + 4.0 {
                    section = texts[0].text.clone();
                }
                continue;
            }
        };
        // «Total» puede venir en su celda o pegado al final del texto.
        let has_total = texts.iter().any(|c| key(&c.text) == "total" || fold(&c.text).trim_end().ends_with(" total"));
        let names: Vec<&str> = texts.iter().map(|c| c.text.as_str()).filter(|t| key(t) != "total").collect();
        let concept = if has_total && !section.is_empty() { section.clone() } else { names.join(" ") };
        out.push(Line { side: Side::Empresa, concept, base_cents: base, rate, amount_cents: amount, ..Default::default() });
    }
    out
}

// ---------------------------------------------------------------------------
// 2. Formatos aprendidos
// ---------------------------------------------------------------------------

/// Campo del resumen que se puede aprender.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    Employer,
    JobTitle,
    Category,
    PeriodFrom,
    PeriodTo,
    PayDate,
    Gross,
    Deductions,
    Net,
    BaseIrpf,
    Irpf,
    Ss,
}

pub const FIELDS: [Field; 12] = [
    Field::Employer,
    Field::JobTitle,
    Field::Category,
    Field::PeriodFrom,
    Field::PeriodTo,
    Field::PayDate,
    Field::Gross,
    Field::Deductions,
    Field::Net,
    Field::BaseIrpf,
    Field::Irpf,
    Field::Ss,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir {
    Below,
    Right,
}

/// Dónde está un campo: junto a qué rótulo y, si la celda trae varias fechas,
/// cuál de ellas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub field: Field,
    pub label: String,
    pub dir: Dir,
    #[serde(default)]
    pub nth: usize,
}

/// Formato aprendido. Solo rótulos: ningún valor de la nómina.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    pub rules: Vec<Rule>,
}

impl Template {
    /// Proporción de rótulos del formato presentes en la página.
    pub fn score(&self, page: &Page) -> f32 {
        if self.rules.is_empty() {
            return 0.0;
        }
        let found = self.rules.iter().filter(|r| find_label(page, &r.label).is_some()).count();
        found as f32 / self.rules.len() as f32
    }

    pub fn apply(&self, page: &Page) -> Draft {
        let mut d = guess(page);
        for r in &self.rules {
            let Some(at) = find_label(page, &r.label) else { continue };
            let cell = match r.dir {
                Dir::Below => below(page, at),
                Dir::Right => right_of(page, at),
            };
            let Some(c) = cell else { continue };
            set_field(&mut d, r.field, &c.text, r.nth);
        }
        d.complete();
        d
    }
}

fn set_field(d: &mut Draft, f: Field, text: &str, nth: usize) {
    let date = || dates_in(text).get(nth).map(|x| util::fmt_date(*x)).unwrap_or_default();
    let m = || money(text).unwrap_or(0);
    match f {
        Field::Employer => d.employer = text.to_string(),
        Field::JobTitle => d.job_title = text.to_string(),
        Field::Category => d.category = text.to_string(),
        Field::PeriodFrom => d.period_from = date(),
        Field::PeriodTo => d.period_to = date(),
        Field::PayDate => d.pay_date = date(),
        Field::Gross => d.gross_cents = m(),
        Field::Deductions => d.deductions_cents = m(),
        Field::Net => d.net_cents = m(),
        Field::BaseIrpf => d.base_irpf_cents = m(),
        Field::Irpf => d.irpf_cents = m(),
        Field::Ss => d.ss_cents = m(),
    }
}

/// ¿Esta celda contiene el valor del campo? Devuelve el índice de fecha.
fn cell_matches(d: &Draft, f: Field, text: &str) -> Option<usize> {
    let date_idx = |want: &str| dates_in(text).iter().position(|x| util::fmt_date(*x) == want);
    let money_eq = |want: i64| (want != 0 && money(text) == Some(want)).then_some(0);
    let text_eq = |want: &str| (!want.trim().is_empty() && key(text) == key(want)).then_some(0);
    match f {
        Field::Employer => text_eq(&d.employer),
        Field::JobTitle => text_eq(&d.job_title),
        Field::Category => text_eq(&d.category),
        Field::PeriodFrom => date_idx(&d.period_from),
        Field::PeriodTo => date_idx(&d.period_to),
        Field::PayDate => date_idx(&d.pay_date),
        Field::Gross => money_eq(d.gross_cents),
        Field::Deductions => money_eq(d.deductions_cents),
        Field::Net => money_eq(d.net_cents),
        Field::BaseIrpf => money_eq(d.base_irpf_cents),
        Field::Irpf => money_eq(d.irpf_cents),
        Field::Ss => money_eq(d.ss_cents),
    }
}

/// Un rótulo útil: texto sin cifras de importe, corto.
fn label_like(c: &Cell) -> bool {
    let t = c.text.trim();
    !t.is_empty() && t.chars().count() <= 48 && !is_numeric(t) && money(t).is_none() && dates_in(t).is_empty() && t.chars().any(|ch| ch.is_alphabetic())
}

/// Aprende un formato a partir de la página y de lo que el usuario escribió.
/// Para cada campo busca la celda con ese valor y el rótulo más cercano
/// encima (misma columna) o a su izquierda (misma fila).
pub fn learn(page: &Page, d: &Draft, name: &str) -> Template {
    // Un rótulo nunca puede ser el valor de otro campo (p. ej. el nombre de
    // la empresa encima de una fecha).
    let is_value = |c: &Cell| FIELDS.iter().any(|f| cell_matches(d, *f, &c.text).is_some());
    let label_ok = |c: &Cell| label_like(c) && !is_value(c);
    let mut rules = Vec::new();
    for f in FIELDS {
        'found: for (r, row) in page.rows.iter().enumerate() {
            for (i, c) in row.iter().enumerate() {
                let Some(nth) = cell_matches(d, f, &c.text) else { continue };
                // Rótulo a la izquierda, en la misma fila.
                if i > 0 && label_ok(&row[i - 1]) && find_label(page, &row[i - 1].text) == Some((r, i - 1)) {
                    rules.push(Rule { field: f, label: row[i - 1].text.clone(), dir: Dir::Right, nth });
                    break 'found;
                }
                // Rótulo encima, en la misma columna (hasta 3 filas).
                for up in (r.saturating_sub(3)..r).rev() {
                    let best = page.rows[up]
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.overlaps(c, 6.0) && label_ok(l))
                        .min_by(|(_, a), (_, b)| (a.center() - c.center()).abs().total_cmp(&(b.center() - c.center()).abs()));
                    if let Some((li, l)) = best {
                        // Debe ser justo lo que `below` encontraría desde ese rótulo.
                        let at = (up, li);
                        if below(page, at).is_some_and(|b| b == c) && find_label(page, &l.text) == Some(at) {
                            rules.push(Rule { field: f, label: l.text.clone(), dir: Dir::Below, nth });
                            break 'found;
                        }
                    }
                }
            }
        }
    }
    Template { name: name.to_string(), rules }
}

// ---------------------------------------------------------------------------
// 3. Palabras clave
// ---------------------------------------------------------------------------

/// Lo que se puede deducir sin conocer el formato (para el formulario).
pub fn guess(page: &Page) -> Draft {
    let mut d = Draft::default();
    for l in ["Líquido a percibir", "Líquido total", "Total líquido", "Neto a percibir", "Líquido"] {
        if let Some(v) = near_money(page, l) {
            d.net_cents = v;
            break;
        }
    }
    for l in ["Total devengado", "T. Devengado", "Total devengos", "Devengos"] {
        if let Some(v) = near_money(page, l) {
            d.gross_cents = v;
            break;
        }
    }
    for l in ["Total a deducir", "T. a deducir", "Total deducciones", "Deducciones"] {
        if let Some(v) = near_money(page, l) {
            d.deductions_cents = v;
            break;
        }
    }
    if let Some(v) = near_money(page, "Base sujeta a retención") {
        d.base_irpf_cents = v;
    }
    // Periodo: la primera celda con dos fechas.
    for row in &page.rows {
        for c in row {
            let ds = dates_in(&c.text);
            if ds.len() >= 2 && d.period_from.is_empty() {
                d.period_from = util::fmt_date(ds[0]);
                d.period_to = util::fmt_date(ds[1]);
                if let Some(k) = kind_from(&c.text) {
                    d.kind = k.into();
                }
            }
        }
    }
    d.lines = table_lines(page);
    d.lines.extend(employer_lines(page));
    d
}

/// Resultado de leer un PDF.
#[derive(Serialize, Deserialize)]
pub struct Reading {
    pub draft: Draft,
    /// Cómo se reconoció: «tabla», el nombre del formato aprendido o vacío.
    pub source: String,
    pub page: Page,
}

/// Un PDF puede traer varias nóminas (p. ej. la liquidación: hoja resumen,
/// nómina del mes y nómina del finiquito). Cada una empieza en una fila con
/// la celda «EMPRESA» sola; lo anterior a la primera (hojas resumen) se
/// descarta si hay al menos una nómina con formato de tabla.
pub fn split(page: Page) -> Vec<Page> {
    let starts: Vec<usize> = page.rows.iter().enumerate().filter(|(_, r)| r.iter().any(|c| key(&c.text) == "empresa")).map(|(i, _)| i).collect();
    if starts.len() < 2 {
        return vec![page];
    }
    let mut out = Vec::new();
    for (k, &a) in starts.iter().enumerate() {
        let b = starts.get(k + 1).copied().unwrap_or(page.rows.len());
        out.push(Page { rows: page.rows[a..b].to_vec() });
    }
    // Si alguna parte no es una nómina de tabla, mejor no partir.
    if out.iter().all(|p| parse_table(p).is_some()) { out } else { vec![page] }
}

/// Lee todas las nóminas de un PDF.
pub fn read_all(page: Page, templates: &[Template]) -> Vec<Reading> {
    split(page).into_iter().map(|p| read(p, templates)).collect()
}

/// Lee la página: formato de tabla, si no un formato aprendido (el que más
/// rótulos comparta, con al menos el 80 %), y si no lo que se pueda deducir.
pub fn read(page: Page, templates: &[Template]) -> Reading {
    if let Some(d) = parse_table(&page) {
        if d.missing().is_empty() {
            return Reading { draft: d, source: "tabla".into(), page };
        }
    }
    if let Some(t) = templates.iter().filter(|t| t.score(&page) >= 0.8).max_by(|a, b| a.score(&page).total_cmp(&b.score(&page))) {
        let d = t.apply(&page);
        return Reading { draft: d, source: t.name.clone(), page };
    }
    let mut d = guess(&page);
    d.complete();
    Reading { draft: d, source: String::new(), page }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Página de prueba con datos inventados (sin datos de nadie).
    fn cell(t: &str, x0: f32, x1: f32) -> Cell {
        Cell { text: t.into(), x0, x1 }
    }

    fn ejemplo() -> Page {
        let r = |cells: Vec<Cell>| cells;
        Page {
            rows: vec![
                r(vec![cell("EMPRESA", 100.0, 135.0), cell("DOMICILIO", 280.0, 320.0)]),
                r(vec![cell("EMPRESA EJEMPLO SL", 50.0, 140.0), cell("Calle Falsa 1", 270.0, 330.0)]),
                r(vec![cell("TRABAJADOR", 90.0, 140.0), cell("CATEGORIA", 300.0, 340.0), cell("PUESTO DE TRABAJO", 400.0, 470.0)]),
                r(vec![cell("PERSONA DE PRUEBA", 50.0, 140.0), cell("GRUPO 1", 300.0, 340.0), cell("Analista", 420.0, 450.0)]),
                r(vec![cell("PERIODO", 520.0, 560.0), cell("TOT.DÍAS", 640.0, 680.0)]),
                r(vec![cell("Mensual - 1 Marzo 2026 a 31 Marzo 2026", 480.0, 610.0), cell("31", 655.0, 665.0)]),
                r(vec![cell("CUANTIA", 50.0, 80.0), cell("CONCEPTO", 330.0, 380.0), cell("DEVENGOS", 640.0, 690.0), cell("DEDUCCIONES", 760.0, 820.0)]),
                r(vec![cell("30,00", 60.0, 80.0), cell("1", 230.0, 233.0), cell("*Salario Base", 240.0, 300.0), cell("2.000,00", 650.0, 690.0)]),
                r(vec![cell("30,00", 60.0, 80.0), cell("15", 228.0, 236.0), cell("-Dietas", 240.0, 280.0), cell("100,00", 660.0, 690.0)]),
                r(vec![cell("Cotización Contingencias Comunes (4,70%)", 240.0, 420.0), cell("94,00", 790.0, 820.0)]),
                r(vec![cell("Retención I.R.P.F. (12,00%)", 240.0, 360.0), cell("252,00", 785.0, 820.0)]),
                r(vec![cell("REM. TOTAL", 50.0, 90.0), cell("BASE C.C.", 300.0, 340.0), cell("BASE I.R.P.F.", 500.0, 550.0), cell("T. DEVENGADO", 640.0, 690.0), cell("T. A DEDUCIR", 760.0, 820.0)]),
                r(vec![cell("2.000,00", 55.0, 90.0), cell("2.000,00", 305.0, 340.0), cell("2.100,00", 510.0, 550.0), cell("2.100,00", 650.0, 690.0), cell("346,00", 785.0, 820.0)]),
                r(vec![cell("FECHA", 50.0, 70.0)]),
                r(vec![cell("martes, 31 de Marzo de 2026", 50.0, 150.0), cell("Líquido a Percibir", 450.0, 520.0)]),
                r(vec![cell("1.754,00", 480.0, 520.0)]),
                r(vec![cell("CONCEPTO", 160.0, 200.0), cell("BASE", 520.0, 540.0), cell("TIPO", 620.0, 640.0), cell("APORTACIÓN EMPRESA", 700.0, 790.0)]),
                r(vec![cell("Contingencias Comunes", 50.0, 140.0)]),
                r(vec![cell("Base Incapacidad Temporal", 80.0, 190.0), cell("Total", 300.0, 320.0), cell("2.000,00", 500.0, 540.0), cell("23,60%", 620.0, 645.0), cell("472,00", 760.0, 790.0)]),
                r(vec![cell("Desempleo", 80.0, 120.0), cell("2.000,00", 500.0, 540.0), cell("5,50%", 625.0, 645.0), cell("110,00", 760.0, 790.0)]),
            ],
        }
    }

    #[test]
    fn lee_formato_tabla() {
        let d = parse_table(&ejemplo()).expect("reconocida");
        assert_eq!(d.employer, "EMPRESA EJEMPLO SL");
        assert_eq!(d.job_title, "Analista");
        assert_eq!(d.category, "GRUPO 1");
        assert_eq!((d.period_from.as_str(), d.period_to.as_str(), d.days), ("2026-03-01", "2026-03-31", 31));
        assert_eq!(d.pay_date, "2026-03-31");
        assert_eq!(d.kind, "mensual");
        assert_eq!((d.gross_cents, d.deductions_cents, d.net_cents), (210000, 34600, 175400));
        assert_eq!((d.base_cc_cents, d.base_irpf_cents), (200000, 210000));
        assert_eq!(d.irpf_cents, 25200);
        assert_eq!(d.irpf_pct, 12.0);
        assert_eq!(d.ss_cents, 9400);
        assert_eq!(d.employer_ss_cents, 58200);
        let dev: Vec<&Line> = d.lines.iter().filter(|l| l.side == Side::Devengo).collect();
        assert_eq!(dev.len(), 2);
        assert_eq!((dev[0].code.as_str(), dev[0].concept.as_str(), dev[0].qty, dev[0].salarial), ("1", "Salario Base", 30.0, true));
        assert!(!dev[1].salarial, "«-» marca percepción no salarial");
        assert_eq!(d.lines.iter().filter(|l| l.side == Side::Deduccion).count(), 2);
        let emp: Vec<&Line> = d.lines.iter().filter(|l| l.side == Side::Empresa).collect();
        assert_eq!(emp[0].concept, "Contingencias Comunes");
        assert_eq!((emp[0].base_cents, emp[0].rate, emp[0].amount_cents), (200000, 23.6, 47200));
        assert!(d.checks().is_empty(), "{:?}", d.checks());
    }

    #[test]
    fn aprende_un_formato_y_lo_reconoce() {
        // Formato desconocido: rótulos a la izquierda y fechas sueltas.
        let page = Page {
            rows: vec![
                vec![cell("Compañía", 50.0, 100.0), cell("OTRA EMPRESA SA", 120.0, 220.0)],
                vec![cell("Desde", 50.0, 80.0), cell("01/05/2026", 120.0, 170.0), cell("Hasta", 200.0, 230.0), cell("31/05/2026", 250.0, 300.0)],
                vec![cell("Bruto", 50.0, 80.0), cell("1.500,00", 120.0, 170.0)],
                vec![cell("Neto", 50.0, 80.0), cell("1.200,00", 120.0, 170.0)],
            ],
        };
        assert!(parse_table(&page).is_none());
        let typed = Draft {
            employer: "OTRA EMPRESA SA".into(),
            period_from: "2026-05-01".into(),
            period_to: "2026-05-31".into(),
            gross_cents: 150000,
            net_cents: 120000,
            ..Default::default()
        };
        let t = learn(&page, &typed, "Otra");
        assert_eq!(t.rules.len(), 5, "{:?}", t.rules);
        // El formato no guarda ningún valor, solo rótulos.
        let json = serde_json::to_string(&t).unwrap();
        assert!(!json.contains("1.500") && !json.contains("OTRA EMPRESA") && !json.contains("2026"));
        // Otro mes con el mismo formato.
        let mut next = page.clone();
        next.rows[1][1].text = "01/06/2026".into();
        next.rows[1][3].text = "30/06/2026".into();
        next.rows[3][1].text = "1.250,00".into();
        let r = read(next, &[t]);
        assert_eq!(r.source, "Otra");
        assert_eq!((r.draft.period_from.as_str(), r.draft.net_cents, r.draft.employer.as_str()), ("2026-06-01", 125000, "OTRA EMPRESA SA"));
    }

    #[test]
    fn fechas_e_importes() {
        assert_eq!(money("1.234,56"), Some(123456));
        assert_eq!(money("12,34"), Some(1234));
        assert_eq!(money("30"), None);
        assert_eq!(money("23,60%"), None);
        assert_eq!(percent("Cotización (4,70%)"), Some(4.7));
        let ds = dates_in("Mensual - 1 Marzo 2027 a 31 Marzo 2027");
        assert_eq!(ds.len(), 2);
        assert_eq!(util::fmt_date(ds[1]), "2027-03-31");
        assert_eq!(dates_in("miércoles, 31 de Marzo de 2027").len(), 1);
        assert_eq!(kind_from("Paga extra de verano"), Some("extra"));
        assert_eq!(kind_from("P.E.Prorrateada"), None);
    }
}
