//! Nóminas: importar PDF (sin guardarlos), lista por año, evolución, resumen
//! para la renta, coste para la empresa y avisos.

use egui::{Align, Layout, RichText, Ui, vec2};
use egui_phosphor::light as ic;

use crate::ledger::payroll::{self, LinkTo, Payslip};
use crate::nomina::{self, Draft, KINDS, Line, Side, pdf::Page};
use crate::ui::charts;
use crate::ui::forms::{Confirm, Modal};
use crate::ui::theme::{self, p};
use crate::ui::widgets::{self as w, Kind};
use crate::ui::workspace::Workspace;
use crate::util;

#[derive(Default)]
pub struct NominasState {
    pub year: Option<i32>,
    cache: Option<(u64, Vec<Payslip>)>,
}

fn amount_str(c: i64) -> String {
    if c == 0 { String::new() } else { util::fmt_num(c).replace('.', "") }
}

fn cents(s: &str) -> i64 {
    util::eval_amount_cents(s).unwrap_or(0)
}

const SIDES: [&str; 3] = ["Devengo", "Deducción", "Empresa"];

fn side_idx(s: Side) -> usize {
    match s {
        Side::Devengo => 0,
        Side::Deduccion => 1,
        Side::Empresa => 2,
    }
}

// ---------------------------------------------------------------------------
// Formulario de una nómina (importada o a mano)
// ---------------------------------------------------------------------------

pub struct LineForm {
    side: usize,
    concept: String,
    amount: String,
    orig: Line,
}

pub struct PayForm {
    employer: String,
    job_title: String,
    category: String,
    kind: usize,
    period_from: String,
    period_to: String,
    pay_date: String,
    gross: String,
    deductions: String,
    net: String,
    base_irpf: String,
    irpf: String,
    ss: String,
    employer_ss: String,
    lines: Vec<LineForm>,
    /// Lo leído del PDF que no se edita (bases, días, % IRPF).
    base: Draft,
}

impl PayForm {
    fn from_draft(d: &Draft) -> PayForm {
        PayForm {
            employer: d.employer.clone(),
            job_title: d.job_title.clone(),
            category: d.category.clone(),
            kind: KINDS.iter().position(|(k, _)| *k == d.kind).unwrap_or(0),
            period_from: d.period_from.clone(),
            period_to: d.period_to.clone(),
            pay_date: d.pay_date.clone(),
            gross: amount_str(d.gross_cents),
            deductions: amount_str(d.deductions_cents),
            net: amount_str(d.net_cents),
            base_irpf: amount_str(d.base_irpf_cents),
            irpf: amount_str(d.irpf_cents),
            ss: amount_str(d.ss_cents),
            employer_ss: amount_str(d.employer_ss_cents),
            lines: d.lines.iter().map(|l| LineForm { side: side_idx(l.side), concept: l.concept.clone(), amount: amount_str(l.amount_cents), orig: l.clone() }).collect(),
            base: d.clone(),
        }
    }

    fn to_draft(&self) -> Draft {
        let date = |s: &str| crate::ledger::csv::parse_date(s).unwrap_or_else(|| s.trim().to_string());
        let mut d = Draft {
            employer: self.employer.trim().to_string(),
            job_title: self.job_title.trim().to_string(),
            category: self.category.trim().to_string(),
            kind: KINDS[self.kind].0.to_string(),
            period_from: date(&self.period_from),
            period_to: date(&self.period_to),
            pay_date: date(&self.pay_date),
            gross_cents: cents(&self.gross),
            deductions_cents: cents(&self.deductions),
            net_cents: cents(&self.net),
            base_irpf_cents: cents(&self.base_irpf),
            irpf_cents: cents(&self.irpf),
            ss_cents: cents(&self.ss),
            employer_ss_cents: cents(&self.employer_ss),
            days: self.base.days,
            base_cc_cents: self.base.base_cc_cents,
            base_cp_cents: self.base.base_cp_cents,
            irpf_pct: self.base.irpf_pct,
            lines: self
                .lines
                .iter()
                .filter(|l| !l.concept.trim().is_empty())
                .map(|l| Line {
                    side: [Side::Devengo, Side::Deduccion, Side::Empresa][l.side],
                    concept: l.concept.trim().to_string(),
                    amount_cents: cents(&l.amount),
                    ..l.orig.clone()
                })
                .collect(),
        };
        if d.irpf_pct == 0.0 && d.irpf_cents > 0 && d.base_irpf_cents > 0 {
            d.irpf_pct = (d.irpf_cents as f64 * 10000.0 / d.base_irpf_cents as f64).round() / 100.0;
        }
        if d.pay_date.is_empty() {
            d.pay_date = d.period_to.clone();
        }
        d
    }
}

pub struct ImportItem {
    label: String,
    page: Option<Page>,
    source: String,
    form: PayForm,
    id: Option<i64>,
    /// La misma nómina ya guardada (se recalcula al editar los datos).
    dup: Option<i64>,
    /// Repetida dentro de esta misma tanda.
    repeated: bool,
    include: bool,
    link: LinkTo,
}

impl ImportItem {
    /// Lo que la identifica: empresa, periodo y tipo.
    fn key(&self) -> (String, String, String, usize) {
        let d = self.form.to_draft();
        (d.employer.to_lowercase(), d.period_from, d.period_to, self.form.kind)
    }
}

pub struct ImportState {
    items: Vec<ImportItem>,
    sel: usize,
    account: String,
    error: String,
}

impl ImportState {
    pub fn multi(&self) -> bool {
        self.items.len() > 1
    }
}

/// Lee los PDF elegidos y abre la revisión. Los PDF no se guardan.
pub fn import_files(ws: &mut Workspace, paths: Vec<std::path::PathBuf>) {
    let templates = ws.core.payroll_templates();
    let mut items = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match nomina::pdf::read(&path) {
            Ok(page) => {
                let readings = nomina::read_all(page, &templates);
                let n = readings.len();
                for (k, r) in readings.into_iter().enumerate() {
                    let dup = ws.core.payslip_duplicate(&r.draft);
                    items.push(ImportItem {
                        label: if n > 1 { format!("{name} · {}/{n}", k + 1) } else { name.clone() },
                        include: dup.is_none(),
                        dup,
                        form: PayForm::from_draft(&r.draft),
                        source: r.source,
                        page: Some(r.page),
                        id: None,
                        repeated: false,
                        link: LinkTo::Auto,
                    });
                }
            }
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    // Por fecha, como se van a ver.
    items.sort_by(|a, b| a.form.period_to.cmp(&b.form.period_to).then(a.form.period_from.cmp(&b.form.period_from)));
    // El mismo PDF elegido dos veces: la segunda copia no se guarda.
    let mut seen = Vec::new();
    for it in &mut items {
        let key = it.key();
        it.repeated = !key.1.is_empty() && seen.contains(&key);
        it.include &= !it.repeated;
        seen.push(key);
    }
    if items.is_empty() {
        ws.toast(if errors.is_empty() { "No se encontró ninguna nómina".to_string() } else { errors.join(" · ") }, true);
        return;
    }
    ws.modal = Modal::PayrollImport(Box::new(ImportState { items, sel: 0, account: ws.core.default_account(), error: errors.join(" · ") }));
}

pub fn manual(ws: &mut Workspace) {
    let d = Draft { kind: "mensual".into(), ..Default::default() };
    ws.modal = Modal::PayrollImport(Box::new(ImportState {
        items: vec![ImportItem { label: "Nómina a mano".into(), page: None, source: "manual".into(), form: PayForm::from_draft(&d), id: None, dup: None, repeated: false, include: true, link: LinkTo::Auto }],
        sel: 0,
        account: ws.core.default_account(),
        error: String::new(),
    }));
}

pub fn edit(ws: &mut Workspace, p: &Payslip) {
    ws.modal = Modal::PayrollImport(Box::new(ImportState {
        items: vec![ImportItem { label: "Editar nómina".into(), page: None, source: p.source.clone(), form: PayForm::from_draft(&p.d), id: Some(p.id), dup: None, repeated: false, include: true, link: LinkTo::Auto }],
        sel: 0,
        account: ws.core.default_account(),
        error: String::new(),
    }));
}

fn pick_pdfs(ws: &mut Workspace) {
    if let Some(paths) = rfd::FileDialog::new().set_title("Elige tus nóminas en PDF").add_filter("Nómina (PDF)", &["pdf"]).pick_files() {
        import_files(ws, paths);
    }
}

enum Status {
    Ready,
    New,
    Duplicate,
    Repeated,
    Missing(String),
}

fn status(it: &ImportItem) -> Status {
    let d = it.form.to_draft();
    let miss = d.missing();
    if !miss.is_empty() {
        Status::Missing(miss.join(", "))
    } else if it.repeated {
        Status::Repeated
    } else if it.dup.is_some() && it.id.is_none() {
        Status::Duplicate
    } else if it.source.is_empty() && it.page.is_some() {
        Status::New
    } else {
        Status::Ready
    }
}

/// Diálogo de importación y revisión. Devuelve false para cerrarlo.
pub fn import_body(ws: &mut Workspace, ui: &mut Ui, st: &mut ImportState) -> bool {
    let pal = p();
    let editing = st.items.len() == 1 && st.items[0].id.is_some();
    ui.label(RichText::new(if editing { "Editar nómina" } else if st.items.len() == 1 && st.items[0].page.is_none() { "Nueva nómina" } else { "Importar nóminas" }).font(theme::wide(18.0)));
    ui.label(RichText::new("Revisa lo leído. Los PDF no se guardan: solo estos datos, dentro de tu archivo cifrado.").color(pal.muted));
    if !st.error.is_empty() {
        ui.label(RichText::new(&st.error).color(pal.critical));
    }
    ui.add_space(10.0);
    // Mientras se corrigen empresa o periodo puede pasar a ser una ya guardada.
    for it in st.items.iter_mut().filter(|it| it.id.is_none()) {
        it.dup = ws.core.payslip_duplicate(&it.form.to_draft());
    }
    let multi = st.items.len() > 1;
    ui.horizontal_top(|ui| {
        if multi {
            ui.allocate_ui_with_layout(vec2(250.0, 420.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(250.0);
                egui::ScrollArea::vertical().id_salt("nom_lista").max_height(470.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (i, it) in st.items.iter_mut().enumerate() {
                        let stt = status(it);
                        let (resp, _) = w::row_frame(ui, i == st.sel, |ui| {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut it.include, "");
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    let d = it.form.to_draft();
                                    let title = if d.period_to.len() >= 7 { util::month_label(&d.period_to[..7]) } else { it.label.clone() };
                                    let kind = KINDS[it.form.kind].1;
                                    ui.label(RichText::new(if it.form.kind == 0 { title } else { format!("{title} · {kind}") }).font(theme::medium(13.5)));
                                    let doubt = matches!(stt, Status::Ready) && it.link == LinkTo::Auto && ws.core.payslip_similar(it.id.or(it.dup), &d).is_some();
                                    let (txt, col) = match &stt {
                                        Status::Ready if doubt => (format!("¿Qué ingreso es? · {}", w::hide(util::eur(d.net_cents), ws.privacy)), pal.signal),
                                        Status::Ready => (format!("Lista · {}", w::hide(util::eur(d.net_cents), ws.privacy)), pal.positive),
                                        Status::New => ("Formato nuevo: revisa".to_string(), pal.signal),
                                        Status::Duplicate => ("Ya importada".to_string(), pal.muted),
                                        Status::Repeated => ("Repetida en esta tanda".to_string(), pal.muted),
                                        Status::Missing(m) => (format!("Falta: {m}"), pal.critical),
                                    };
                                    ui.label(RichText::new(txt).font(theme::ui_font(11.5)).color(col));
                                    ui.label(RichText::new(&it.label).font(theme::mono(10.0)).color(pal.muted));
                                });
                            });
                        });
                        if resp.clicked() {
                            st.sel = i;
                        }
                    }
                });
            });
            ui.add_space(16.0);
        }
        ui.vertical(|ui| {
            let Some(it) = st.items.get_mut(st.sel) else { return };
            editor(ui, it);
            link_row(ws, ui, it);
        });
    });
    ui.add_space(10.0);
    w::hline(ui);
    ui.add_space(8.0);
    let mut save = false;
    let mut cancel = false;
    let n_ok = st.items.iter().filter(|it| it.include && !matches!(status(it), Status::Missing(_))).count();
    ui.horizontal(|ui| {
        ui.label("Cuenta si hay que crear el ingreso:");
        let mut opts: Vec<(String, String)> = ws.account_names().into_iter().map(|a| (a.clone(), a)).collect();
        opts.insert(0, (String::new(), "(sin cuenta)".into()));
        w::select(ui, "nom_cuenta", &mut st.account, &opts, 180.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if editing { "Guardar".to_string() } else if n_ok == 1 { "Guardar 1 nómina".to_string() } else { format!("Guardar {n_ok} nóminas") };
            if w::button_ex(ui, Some(ic::CHECK), &label, Kind::Primary, true, n_ok > 0).on_hover_text("Ctrl+Enter").clicked() {
                save = true;
            }
            if w::button(ui, None, "Cancelar", Kind::Secondary).clicked() {
                cancel = true;
            }
        });
    });
    if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) && n_ok > 0 {
        save = true;
    }
    if cancel {
        return false;
    }
    if save {
        let mut saved = 0;
        let mut learned = 0;
        let mut errors = Vec::new();
        let account = st.account.clone();
        // Primero las que casan mejor con un ingreso, para que ninguna se
        // quede con el de otra.
        let mut order: Vec<(i64, usize)> = Vec::new();
        for (i, it) in st.items.iter().enumerate().filter(|(_, it)| it.include) {
            let d = it.form.to_draft();
            if d.missing().is_empty() {
                let diff = match it.link {
                    LinkTo::Auto => ws.core.payslip_match(it.id.or(it.dup), &d).map_or(i64::MAX, |t| (t.amount_cents - d.net_cents).abs()),
                    _ => -1,
                };
                order.push((diff, i));
            }
        }
        order.sort();
        let mut done = Vec::new();
        for (_, i) in order {
            let it = &st.items[i];
            let d = it.form.to_draft();
            let source = if it.source.is_empty() { "aprendido".to_string() } else { it.source.clone() };
            let id = it.id.or_else(|| ws.core.payslip_duplicate(&d).filter(|_| it.dup.is_some() || it.repeated));
            match ws.core.save_payslip(id, &d, &source, &account, it.link) {
                Ok(_) => {
                    saved += 1;
                    done.push(i);
                }
                Err(e) => {
                    errors.push(if multi { format!("{}: {e}", it.label) } else { e });
                    continue;
                }
            }
            // Formato nuevo: aprender de lo que se ha rellenado.
            if it.source.is_empty() {
                if let Some(page) = &it.page {
                    let name = if d.employer.is_empty() { format!("Formato {}", ws.core.payroll_templates().len() + 1) } else { d.employer.clone() };
                    let t = nomina::learn(page, &d, &name);
                    if t.rules.len() >= 3 && ws.core.save_payroll_template(&t).is_ok() {
                        learned += 1;
                    }
                }
            }
        }
        if !errors.is_empty() {
            // Las guardadas salen de la lista: quedan solo las que fallaron.
            done.sort();
            for i in done.into_iter().rev() {
                st.items.remove(i);
            }
            st.sel = 0;
            st.error = if saved > 0 { format!("Guardadas {saved}. Faltan: {}", errors.join(" · ")) } else { errors.join(" · ") };
            return true;
        }
        let mut msg = if saved == 1 { "Nómina guardada".to_string() } else { format!("{saved} nóminas guardadas") };
        if learned > 0 {
            msg.push_str(" · formato aprendido para las próximas");
        }
        ws.toast(msg, false);
        return false;
    }
    true
}

/// Con qué ingreso se vincula la nómina: se ve antes de guardar y se puede cambiar.
fn link_row(ws: &Workspace, ui: &mut Ui, it: &mut ImportItem) {
    let pal = p();
    let d = it.form.to_draft();
    if util::parse_date(&d.pay_date).is_none() || d.net_cents <= 0 {
        return;
    }
    let id = it.id.or(it.dup);
    let money = |c: i64| w::hide(util::eur(c), ws.privacy);
    let name = |t: &crate::ledger::Tx| {
        let what = if t.note.is_empty() { &t.category_name } else { &t.note };
        format!("{what} · {} · {}", util::date_label(&t.date), money(t.amount_cents))
    };
    let auto = ws.core.payslip_match(id, &d);
    let candidates = ws.core.payslip_candidates(id, &d);
    if matches!(it.link, LinkTo::Tx(t) if !candidates.iter().any(|c| c.id == t)) {
        it.link = LinkTo::Auto;
    }
    let mut opts = vec![(LinkTo::Auto, match &auto {
        Some(t) => format!("Automático: {}", name(t)),
        None => "Automático: crear el ingreso".to_string(),
    })];
    if auto.is_some() {
        opts.push((LinkTo::New, "Crear un ingreso nuevo".into()));
    }
    opts.extend(candidates.iter().filter(|c| auto.as_ref().is_none_or(|a| a.id != c.id)).map(|c| (LinkTo::Tx(c.id), name(c))));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Ingreso en Movimientos").font(theme::medium(12.5)));
        w::select(ui, "nom_ingreso", &mut it.link, &opts, 420.0);
    });
    let target = match it.link {
        LinkTo::Auto => auto,
        LinkTo::New => None,
        LinkTo::Tx(t) => candidates.into_iter().find(|c| c.id == t),
    };
    if target.is_none() && it.link == LinkTo::Auto {
        if let Some(t) = ws.core.payslip_similar(id, &d) {
            ui.label(
                RichText::new(format!("Ya hay un ingreso de Nómina de {} el {}. Si es este cobro, elígelo arriba; si no, se creará otro de {}.", money(t.amount_cents), util::date_label(&t.date), money(d.net_cents)))
                    .font(theme::ui_font(11.5))
                    .color(pal.signal),
            );
            return;
        }
    }
    let hint = match target {
        Some(t) if t.amount_cents != d.net_cents => format!("Su importe pasará de {} a {}, el líquido de la nómina.", money(t.amount_cents), money(d.net_cents)),
        Some(_) => "El importe ya coincide: solo se vincula.".into(),
        None => format!("Se creará un ingreso de {} el {}.", money(d.net_cents), util::date_label(&d.pay_date)),
    };
    ui.label(RichText::new(hint).font(theme::ui_font(11.5)).color(pal.muted));
}

fn editor(ui: &mut Ui, it: &mut ImportItem) {
    let pal = p();
    let f = &mut it.form;
    if it.source.is_empty() && it.page.is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(ic::LIGHTBULB).font(theme::icon(15.0)).color(pal.signal));
            ui.label(RichText::new("Formato que aún no conozco: completa lo que falte. Al guardar aprenderé dónde está cada dato para leer solas las próximas nóminas con este formato.").color(pal.ink2));
        });
        ui.add_space(6.0);
    } else if it.dup.is_some() && it.id.is_none() {
        ui.label(RichText::new("Esta nómina ya estaba guardada. Si la guardas, se sustituye por estos datos.").color(pal.signal));
        ui.add_space(6.0);
    }
    egui::ScrollArea::vertical().id_salt("nom_editor").max_height(415.0).show(ui, |ui| {
        // Filas de dos campos con rótulos de ancho fijo: todo alineado.
        let lab = |ui: &mut Ui, t: &str, strong: bool| {
            let rt = RichText::new(t).font(if strong { theme::medium(12.5) } else { theme::ui_font(12.5) }).color(if strong { pal.ink } else { pal.ink2 });
            ui.add_sized(vec2(118.0, 30.0), egui::Label::new(rt).halign(Align::Min));
        };
        let tw = 196.0;
        ui.horizontal(|ui| {
            lab(ui, "Empresa", false);
            w::text_field(ui, &mut f.employer, "Empresa", tw);
            ui.add_space(14.0);
            lab(ui, "Tipo", false);
            let opts: Vec<(usize, String)> = KINDS.iter().enumerate().map(|(i, (_, l))| (i, l.to_string())).collect();
            w::select(ui, "nom_tipo", &mut f.kind, &opts, tw - 8.0);
        });
        let pair = |ui: &mut Ui, l1: &str, v1: &mut String, h1: &str, mono1: bool, l2: &str, v2: &mut String, h2: &str, strong2: bool| {
            ui.horizontal(|ui| {
                lab(ui, l1, false);
                if mono1 { w::mono_field(ui, v1, h1, tw) } else { w::text_field(ui, v1, h1, tw) };
                ui.add_space(14.0);
                lab(ui, l2, strong2);
                if mono1 { w::mono_field(ui, v2, h2, tw) } else { w::text_field(ui, v2, h2, tw) };
            });
        };
        pair(ui, "Puesto", &mut f.job_title, "Puesto", false, "Categoría", &mut f.category, "Grupo, nivel…", false);
        pair(ui, "Periodo desde", &mut f.period_from, "AAAA-MM-DD", true, "hasta", &mut f.period_to, "AAAA-MM-DD", false);
        pair(ui, "Fecha de pago", &mut f.pay_date, "AAAA-MM-DD", true, "Líquido", &mut f.net, "0,00", true);
        pair(ui, "Total devengado", &mut f.gross, "0,00", true, "Total a deducir", &mut f.deductions, "0,00", false);
        pair(ui, "IRPF retenido", &mut f.irpf, "0,00", true, "Base IRPF", &mut f.base_irpf, "0,00", false);
        pair(ui, "Seg. Social (tú)", &mut f.ss, "0,00", true, "Aportación empresa", &mut f.employer_ss, "0,00", false);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(w::caps("Conceptos"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if w::button(ui, Some(ic::PLUS), "Añadir línea", Kind::Ghost).clicked() {
                    f.lines.push(LineForm { side: 0, concept: String::new(), amount: String::new(), orig: Line::default() });
                }
            });
        });
        w::hline(ui);
        let mut remove = None;
        for (i, l) in f.lines.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let opts: Vec<(usize, String)> = SIDES.iter().enumerate().map(|(i, s)| (i, s.to_string())).collect();
                w::select(ui, &format!("nom_side_{i}"), &mut l.side, &opts, 96.0);
                w::text_field(ui, &mut l.concept, "Concepto", 300.0);
                w::mono_field(ui, &mut l.amount, "0,00", 96.0);
                if w::icon_button_sm(ui, ic::TRASH, "Quitar").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            f.lines.remove(i);
        }
        let d = f.to_draft();
        let checks = d.checks();
        if !checks.is_empty() {
            ui.add_space(6.0);
            for c in checks {
                ui.label(RichText::new(format!("⚠ {c}")).font(theme::ui_font(12.0)).color(pal.signal));
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Ficha de una nómina
// ---------------------------------------------------------------------------

pub fn detail_body(ws: &mut Workspace, ui: &mut Ui, id: i64) -> bool {
    let pal = p();
    let privacy = ws.privacy;
    let Some(pay) = ws.core.payslip(id) else { return false };
    let list = ws.core.payslips();
    let d = &pay.d;
    let title = util::month_label(&pay.month());
    ui.horizontal(|ui| {
        w::color_strip(ui, pal.ingreso, vec2(4.0, 20.0));
        ui.label(RichText::new(if d.kind == "mensual" { title.clone() } else { format!("{title} · {}", pay.kind_label()) }).font(theme::wide(18.0)));
    });
    let mut sub = vec![d.employer.clone()];
    if !d.job_title.is_empty() {
        sub.push(d.job_title.clone());
    }
    if !d.category.is_empty() {
        sub.push(d.category.clone());
    }
    ui.label(RichText::new(sub.join(" · ")).color(pal.ink2));
    let mut when = if d.period_from == d.period_to {
        format!("El {}", util::date_label(&d.period_from))
    } else {
        format!("Del {} al {}", util::date_label(&d.period_from), util::date_label(&d.period_to))
    };
    if d.days > 0 {
        when.push_str(&format!(" · {} días", d.days));
    }
    when.push_str(&format!(" · pagada el {}", util::date_label(&d.pay_date)));
    ui.label(RichText::new(when).font(theme::mono(11.5)).color(pal.muted));
    ui.add_space(12.0);
    egui::Grid::new("nom_kpi").num_columns(4).spacing([34.0, 4.0]).show(ui, |ui| {
        for l in ["Bruto", "Deducciones", "Líquido", "Coste empresa"] {
            ui.label(w::caps(l));
        }
        ui.end_row();
        let big = |v: i64, c| RichText::new(w::hide(util::eur(v), privacy)).font(theme::mono_bold(18.0)).color(c);
        ui.label(big(d.gross_cents, pal.ink));
        ui.label(big(d.deductions_cents, pal.gasto));
        ui.label(big(d.net_cents, pal.ingreso));
        ui.label(big(pay.employer_cost(), pal.ink2));
        ui.end_row();
    });
    ui.add_space(12.0);
    egui::ScrollArea::vertical().id_salt("nom_ficha").max_height(380.0).show(ui, |ui| {
        let section = |ui: &mut Ui, title: &str, side: Side, color| {
            let lines: Vec<&Line> = d.lines.iter().filter(|l| l.side == side).collect();
            if lines.is_empty() {
                return;
            }
            ui.label(w::caps(title));
            w::hline(ui);
            for l in lines {
                ui.horizontal(|ui| {
                    let mut name = l.concept.clone();
                    if !l.salarial && side == Side::Devengo {
                        name.push_str("  · no cotiza");
                    }
                    ui.label(RichText::new(name).font(theme::ui_font(13.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(w::hide(util::fmt_num(l.amount_cents), privacy)).font(theme::mono(13.0)).color(color));
                        let mut extra = Vec::new();
                        if l.qty > 0.0 && l.price_cents > 0 {
                            extra.push(format!("{} × {}", util::fmt_num((l.qty * 100.0).round() as i64), util::fmt_num(l.price_cents)));
                        }
                        if l.base_cents > 0 {
                            extra.push(format!("base {}", util::fmt_num(l.base_cents)));
                        }
                        if l.rate > 0.0 && side == Side::Empresa {
                            extra.push(format!("{} %", util::fmt_apy(l.rate)));
                        }
                        if !extra.is_empty() {
                            ui.label(RichText::new(w::hide(extra.join(" · "), privacy)).font(theme::mono(10.5)).color(pal.muted));
                        }
                    });
                });
            }
            ui.add_space(10.0);
        };
        section(ui, "Devengos", Side::Devengo, pal.ink);
        section(ui, "Deducciones", Side::Deduccion, pal.gasto);
        section(ui, "Lo que paga la empresa por ti (no lo ves en tu cuenta)", Side::Empresa, pal.ink2);
        ui.label(w::caps("Bases y retención"));
        w::hline(ui);
        let kv = |ui: &mut Ui, k: &str, v: String| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(k).font(theme::ui_font(13.0)).color(pal.ink2));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(v).font(theme::mono(13.0)));
                });
            });
        };
        kv(ui, "Base de contingencias comunes", w::hide(util::eur(d.base_cc_cents), privacy));
        kv(ui, "Base de contingencias profesionales", w::hide(util::eur(d.base_cp_cents), privacy));
        kv(ui, "Base sujeta a IRPF", w::hide(util::eur(d.base_irpf_cents), privacy));
        kv(ui, "IRPF retenido", format!("{} ({} %)", w::hide(util::eur(d.irpf_cents), privacy), util::fmt_apy(d.irpf_pct)));
        kv(ui, "Seguridad Social que pagas", w::hide(util::eur(d.ss_cents), privacy));
        if let Some(prev) = payroll::previous(&list, &pay).filter(|_| pay.d.kind == "mensual") {
            let ch = payroll::changes(prev, &pay);
            if !ch.is_empty() {
                ui.add_space(10.0);
                ui.label(w::caps(&format!("Cambios respecto a {}", util::month_label(&prev.month()).to_lowercase())));
                w::hline(ui);
                for c in ch {
                    ui.horizontal_wrapped(|ui| {
                        w::color_strip(ui, pal.warning, vec2(6.0, 6.0));
                        ui.label(RichText::new(w::hide(c, privacy)).font(theme::ui_font(12.5)));
                    });
                }
            }
        }
    });
    ui.add_space(8.0);
    // Movimiento vinculado.
    let tx = pay.tx_id.and_then(|t| ws.core.transaction(t));
    match &tx {
        Some(t) => {
            ui.label(RichText::new(format!("Ingreso vinculado: {} · {} · {}", util::date_label(&t.date), t.category_name, if t.account.is_empty() { "sin cuenta" } else { &t.account })).color(pal.muted));
        }
        None => {
            ui.label(RichText::new("Sin ingreso vinculado en movimientos (se vincula o crea al editar y guardar).").color(pal.muted));
        }
    }
    ui.add_space(8.0);
    let mut keep = true;
    ui.horizontal(|ui| {
        if w::button(ui, Some(ic::TRASH), "Borrar", Kind::Danger).clicked() {
            ws.modal = Modal::Confirm {
                title: "¿Borrar esta nómina?".into(),
                body: "Se borran sus datos. El ingreso de movimientos se queda como está.".into(),
                button: "Borrar".into(),
                action: Confirm::DeletePayslip(id),
            };
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if w::button(ui, None, "Cerrar", Kind::Secondary).on_hover_text("Esc").clicked() {
                keep = false;
            }
            if w::button(ui, Some(ic::PENCIL_SIMPLE), "Editar", Kind::Secondary).clicked() {
                edit(ws, &pay);
            }
            if let Some(t) = &tx {
                if w::button(ui, Some(ic::RECEIPT), "Ver movimiento", Kind::Ghost).clicked() {
                    ws.modal = Modal::edit_tx(t);
                }
            }
        });
    });
    keep
}

// ---------------------------------------------------------------------------
// Sección
// ---------------------------------------------------------------------------

pub fn show(ws: &mut Workspace, ui: &mut Ui) {
    let pal = p();
    let privacy = ws.privacy;
    let version = ws.core.version;
    let st = &mut ws.views.nominas;
    if st.cache.as_ref().is_none_or(|(v, _)| *v != version) {
        st.cache = Some((version, ws.core.payslips()));
    }
    let list = st.cache.as_ref().map(|(_, l)| l.clone()).unwrap_or_default();
    let latest = list.last().map(|p| util::month_parts(&p.month()).0).unwrap_or_else(|| util::month_parts(&util::current_month()).0);
    let year = *ws.views.nominas.year.get_or_insert(latest);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Nóminas").font(theme::wide(22.0)));
        ui.add_space(14.0);
        if w::icon_button(ui, ic::CARET_LEFT, "Año anterior").clicked() {
            ws.views.nominas.year = Some(year - 1);
        }
        ui.label(RichText::new(year.to_string()).font(theme::mono_bold(16.0)));
        if w::icon_button(ui, ic::CARET_RIGHT, "Año siguiente").clicked() {
            ws.views.nominas.year = Some(year + 1);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if w::button_ex(ui, Some(ic::FILE_PDF), "Importar PDF…", Kind::Primary, true, true).clicked() {
                pick_pdfs(ws);
            }
            if w::button(ui, Some(ic::PLUS), "Añadir a mano", Kind::Secondary).clicked() {
                manual(ws);
            }
        });
    });
    ui.label(RichText::new("Los PDF no se guardan: solo sus datos económicos, dentro de tu archivo cifrado. Ni el DNI ni el nº de la Seguridad Social se leen.").color(pal.muted));
    ui.add_space(10.0);
    let alerts = ws.core.payroll_alerts(&list, &util::today_str());
    super::scroll(ui, "nominas", |ui| {
        if list.is_empty() {
            w::empty_state(ui, ic::FILE_PDF, "Aún no hay nóminas", "Pulsa «Importar PDF…» y elige una o varias: se leen en tu PC y verás lo leído antes de guardarlo.");
            return;
        }
        let mut mark: Option<(Vec<String>, bool)> = None;
        for a in &alerts {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(ic::WARNING).font(theme::icon(15.0)).color(if a.warning { pal.signal } else { pal.muted }));
                ui.label(RichText::new(w::hide(a.text.clone(), privacy)).font(theme::ui_font(13.0)).color(pal.ink2));
            });
            if !a.months.is_empty() {
                // Si no trabajaste esos meses, se marcan y dejan de avisar.
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(22.0);
                    ui.label(RichText::new("¿No trabajaste?").font(theme::ui_font(12.0)).color(pal.muted));
                    for m in &a.months {
                        if w::button(ui, Some(ic::PROHIBIT), &format!("{}: no trabajé", util::month_label(m)), Kind::Ghost).on_hover_text("No volver a avisar de este mes").clicked() {
                            mark = Some((vec![m.clone()], true));
                        }
                    }
                    if a.months.len() > 1 && w::button(ui, Some(ic::CHECKS), "No trabajé en ninguno", Kind::Secondary).clicked() {
                        mark = Some((a.months.clone(), true));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(22.0);
                    ui.label(RichText::new("Si ese ingreso no era una nómina, cámbialo de categoría o bórralo en Movimientos; si viene de un recurrente, páusalo en Recurrentes.").font(theme::ui_font(11.5)).color(pal.muted));
                });
            }
            ui.add_space(4.0);
        }
        if let Some((months, on)) = mark {
            let r = ws.core.set_payroll_month_ignored(&months, on);
            ws.report(r, Some(if on { "Marcado: esos meses no se avisarán" } else { "Marca quitada" }));
            let _ = on;
        }
        if !alerts.is_empty() {
            ui.add_space(8.0);
        }
        let s = ws.core.payroll_year(&list, year);
        // Cifras del año.
        egui::Grid::new("nom_year").num_columns(5).spacing([36.0, 4.0]).show(ui, |ui| {
            for l in ["Bruto", "IRPF retenido", "Seguridad Social", "Líquido", "Coste para la empresa"] {
                ui.label(w::caps(l));
            }
            ui.end_row();
            let big = |v: i64, c| RichText::new(w::hide(util::eur(v), privacy)).font(theme::mono_bold(20.0)).color(c);
            ui.label(big(s.gross, pal.ink));
            ui.label(big(s.irpf, pal.gasto));
            ui.label(big(s.ss, pal.ink2));
            ui.label(big(s.net, pal.ingreso));
            ui.label(big(s.cost(), pal.ink2));
            ui.end_row();
            let small = |t: String| RichText::new(t).font(theme::mono(11.0)).color(pal.muted);
            ui.label(small(format!("{} nóminas", s.count)));
            ui.label(small(format!("{:.1} % medio", s.irpf_pct()).replace('.', ",")));
            ui.label(small(format!("{} %", util::pct(s.ss, s.gross))));
            ui.label(small(format!("{} % del bruto", util::pct(s.net, s.gross))));
            ui.label(small(format!("+{} de la empresa", w::hide(util::eur(s.employer_ss), privacy))));
            ui.end_row();
        });
        ui.add_space(16.0);
        // Evolución.
        let in_year: Vec<&Payslip> = list.iter().filter(|p| p.d.pay_date.starts_with(&year.to_string())).collect();
        ui.horizontal(|ui| {
            ui.label(w::caps("Mes a mes"));
            ui.add_space(12.0);
            for (c, l) in [(pal.ingreso, "líquido"), (pal.gasto, "IRPF"), (pal.muted, "Seguridad Social"), (pal.line_strong, "otras deducciones")] {
                w::color_strip(ui, c, vec2(10.0, 10.0));
                ui.label(RichText::new(l).font(theme::ui_font(12.0)).color(pal.muted));
                ui.add_space(6.0);
            }
        });
        let labels: Vec<String> = in_year
            .iter()
            .map(|p| {
                let (_, m) = util::month_parts(&p.month());
                let base = util::MESES_CORTOS[(m - 1) as usize].to_string();
                if p.d.kind == "mensual" { base } else { format!("{base}*") }
            })
            .collect();
        let stacks: Vec<Vec<(egui::Color32, i64)>> = in_year
            .iter()
            .map(|p| vec![(pal.ingreso, p.d.net_cents), (pal.gasto, p.d.irpf_cents), (pal.muted, p.d.ss_cents), (pal.line_strong, (p.d.deductions_cents - p.d.irpf_cents - p.d.ss_cents).max(0))])
            .collect();
        let tips: Vec<String> = in_year
            .iter()
            .map(|p| format!("{} · {}\nbruto {} · líquido {}\nIRPF {} · Seg. Social {}", util::month_label(&p.month()), p.kind_label(), util::eur(p.d.gross_cents), util::eur(p.d.net_cents), util::eur(p.d.irpf_cents), util::eur(p.d.ss_cents)))
            .collect();
        if let Some(i) = charts::stacked_bars(ui, &labels, &stacks, &tips, 190.0, privacy) {
            ws.modal = Modal::Payslip { id: in_year[i].id };
        }
        ui.add_space(14.0);
        // Lista.
        ui.label(w::caps(&format!("Nóminas de {year}")));
        w::hline(ui);
        ui.spacing_mut().item_spacing.y = 2.0;
        for pay in in_year.iter().rev() {
            let ch = if pay.d.kind == "mensual" { payroll::previous(&list, pay).map(|prev| payroll::changes(prev, pay)).unwrap_or_default() } else { Vec::new() };
            let (resp, _) = w::row_frame(ui, false, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(util::month_label(&pay.month())).font(theme::medium(14.5)));
                            if pay.d.kind != "mensual" {
                                ui.label(RichText::new(pay.kind_label()).font(theme::mono(10.5)).color(pal.signal));
                            }
                        });
                        let mut sub = vec![pay.d.employer.clone()];
                        if pay.d.days > 0 {
                            sub.push(format!("{} días", pay.d.days));
                        }
                        ui.label(RichText::new(sub.join(" · ")).font(theme::ui_font(12.0)).color(pal.muted));
                        if let Some(first) = ch.first() {
                            let more = if ch.len() > 1 { format!(" y {} cambio{} más", ch.len() - 1, if ch.len() > 2 { "s" } else { "" }) } else { String::new() };
                            ui.label(RichText::new(w::hide(format!("{first}{more}"), privacy)).font(theme::ui_font(11.5)).color(pal.warning));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_sized(vec2(96.0, 20.0), egui::Label::new(RichText::new(w::hide(util::fmt_num(pay.d.net_cents), privacy)).font(theme::mono_bold(14.5)).color(pal.ingreso)));
                        for (v, label) in [(pay.d.ss_cents, "SS"), (pay.d.irpf_cents, "IRPF"), (pay.d.gross_cents, "bruto")] {
                            ui.add_sized(vec2(92.0, 20.0), egui::Label::new(RichText::new(format!("{} {}", label, w::hide(util::fmt_num(v), privacy))).font(theme::mono(11.5)).color(pal.muted)));
                        }
                    });
                });
            });
            if resp.on_hover_text("Ver la nómina completa").clicked() {
                ws.modal = Modal::Payslip { id: pay.id };
            }
        }
        if in_year.is_empty() {
            ui.label(RichText::new(format!("Ninguna nómina pagada en {year}.")).color(pal.muted));
        }
        ui.add_space(18.0);
        // Para la renta y coste para la empresa.
        if s.count > 0 {
            ui.columns(2, |c| {
                let kv = |ui: &mut Ui, k: &str, v: String, strong: bool| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(k).font(theme::ui_font(13.0)).color(pal.ink2));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(v).font(if strong { theme::mono_bold(13.5) } else { theme::mono(13.0) }));
                        });
                    });
                };
                c[0].label(w::caps(&format!("Para la renta de {year}")));
                w::hline(&mut c[0]);
                kv(&mut c[0], "Rendimientos íntegros del trabajo", w::hide(util::eur(s.gross), privacy), true);
                kv(&mut c[0], "Retenciones de IRPF", w::hide(util::eur(s.irpf), privacy), false);
                kv(&mut c[0], "Cotizaciones a la Seguridad Social", w::hide(util::eur(s.ss), privacy), false);
                kv(&mut c[0], "Rendimiento neto aprox. (−2.000 € de gastos)", w::hide(util::eur((s.gross - s.ss - 200000).max(0)), privacy), false);
                let region = ws.core.setting("renta_ccaa").unwrap_or_default();
                let age = ws.core.setting("renta_edad").unwrap_or_default();
                let o = crate::ledger::renta::compute(&ws.core.renta_input(year, &region, &age));
                let res = if o.result > 0.5 { format!("a pagar {}", util::eur((o.result * 100.0).round() as i64)) } else if o.result < -0.5 { format!("a devolver {}", util::eur((-o.result * 100.0).round() as i64)) } else { "0,00 €".into() };
                kv(&mut c[0], "Resultado estimado", w::hide(res, privacy), true);
                c[0].label(RichText::new("Compáralo con el certificado de retenciones de la empresa y los datos fiscales de Hacienda.").font(theme::ui_font(11.5)).color(pal.muted));
                if w::button(&mut c[0], Some(ic::SCALES), "Ver la renta paso a paso", Kind::Ghost).clicked() {
                    ws.views.renta.year = Some(year);
                    ws.view = crate::ui::workspace::View::Renta;
                }

                c[1].label(w::caps("Lo que cuestas a la empresa"));
                w::hline(&mut c[1]);
                kv(&mut c[1], "Te llega a la cuenta", w::hide(util::eur(s.net), privacy), false);
                kv(&mut c[1], "IRPF y Seguridad Social que pagas", w::hide(util::eur(s.gross - s.net), privacy), false);
                kv(&mut c[1], "Cotizaciones que paga la empresa", w::hide(util::eur(s.employer_ss), privacy), false);
                kv(&mut c[1], "Coste total", w::hide(util::eur(s.cost()), privacy), true);
                if s.cost() > 0 {
                    c[1].label(RichText::new(format!("De cada 100 € que cuestas, te llegan {} €.", util::pct(s.net, s.cost()))).font(theme::ui_font(12.5)).color(pal.ink2));
                }
            });
        }
    });
}
