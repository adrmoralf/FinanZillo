//! Espacio de trabajo abierto: estado, caché de cálculos, guardado
//! automático, barra lateral, atajos y diálogos.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Align2, CornerRadius, Key, Modifiers, RichText, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::light as ic;

use super::forms::Modal;
use super::theme::{self, p};
use super::views;
use super::widgets::{self as w, Kind, Toast};
use crate::ledger::accounts::{Account, NetPoint};
use crate::ledger::analysis::{MonthTotals, PulseLine, Summary};
use crate::ledger::investments::{Portfolio, PriceResult, SymbolHit};
use crate::ledger::{Category, Core, Template};
use crate::store::{self, Sealer};
use crate::{db, util};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Mes,
    Movimientos,
    Cuentas,
    Presupuestos,
    Recurrentes,
    Nominas,
    Renta,
    Inversiones,
    Objetivos,
    Anual,
    Gasolina,
    Informe,
    Ajustes,
}

pub const NAV: [(View, &str, &str); 13] = [
    (View::Mes, "Mes", ic::CALENDAR_BLANK),
    (View::Movimientos, "Movimientos", ic::LIST_BULLETS),
    (View::Cuentas, "Cuentas", ic::BANK),
    (View::Presupuestos, "Presupuestos", ic::CHART_PIE_SLICE),
    (View::Recurrentes, "Recurrentes", ic::REPEAT),
    (View::Nominas, "Nóminas", ic::MONEY),
    (View::Renta, "Renta", ic::SCALES),
    (View::Inversiones, "Inversiones", ic::CHART_LINE_UP),
    (View::Objetivos, "Objetivos", ic::TARGET),
    (View::Anual, "Año", ic::CALENDAR),
    (View::Gasolina, "Gasolina", ic::GAS_PUMP),
    (View::Informe, "Informe", ic::FILE_TEXT),
    (View::Ajustes, "Ajustes", ic::GEAR_SIX),
];

/// Cálculos que solo se rehacen cuando cambian los datos o el mes.
#[derive(Default)]
pub struct Cache {
    /// Versión de los datos, mes y día de hoy (los saldos cambian al pasar de día).
    pub key: (u64, String, String),
    pub summary: Summary,
    pub pulse: Vec<PulseLine>,
    pub series: Vec<MonthTotals>,
    pub accounts: Vec<Account>,
    pub portfolio: Portfolio,
    pub categories: Vec<Category>,
    pub templates: Vec<Template>,
    pub networth: Option<((u64, String), Vec<NetPoint>)>,
}

pub struct Workspace {
    pub core: Core,
    pub(super) sealer: Sealer,
    pub(super) saved_version: u64,
    seen_version: u64,
    last_change: f64,
    pub last_saved: Option<String>,
    pub save_error: Option<String>,
    /// Tras un fallo, no se reintenta solo hasta este momento.
    retry_at: f64,
    /// Fallo de la última copia de seguridad.
    pub backup_error: Option<String>,
    backup_version: u64,
    backup_at: f64,
    pub view: View,
    pub month: String,
    pub privacy: bool,
    pub dark: bool,
    pub cache: Cache,
    pub modal: Modal,
    pub toasts: Vec<Toast>,
    pub now: f64,
    pub views: views::ViewStates,
    pub prices_rx: Option<Receiver<Vec<PriceResult>>>,
    pub prices_busy: bool,
    prices_at: f64,
    /// La descarga en curso la pidió el usuario (sus fallos se avisan siempre).
    prices_forced: bool,
    prices_errors: String,
    /// PDF del informe generándose en otro hilo.
    pub pdf_rx: Option<Receiver<Result<PathBuf, String>>>,
    pub(super) ctx: egui::Context,
    /// Enlace con el iPhone.
    pub(super) cloud: super::sincro::Cloud,
    pub search_rx: Option<Receiver<Vec<SymbolHit>>>,
    /// Activación del PIN de Windows en curso (pide el PIN en otro hilo).
    pub hello_rx: Option<Receiver<Result<(), String>>>,
    lock_requested: bool,
    last_input: f64,
    last_pending: f64,
    show_help: bool,
}

/// Cifra la base entera y la escribe en el archivo de datos.
fn write_file(core: &mut Core, sealer: &Sealer) -> Result<(), String> {
    let plain = db::to_bytes(&mut core.conn).map_err(|e| e.to_string())?;
    let sealed = sealer.seal(&plain).map_err(|e| e.to_string());
    store::wipe(plain);
    store::write_atomic(&store::data_file(), &sealed?).map_err(|e| e.to_string())
}

impl Workspace {
    pub fn new(mut core: Core, sealer: Sealer, dark: bool) -> Self {
        // Primera vez con esta versión: se guarda aparte el archivo como estaba.
        let version = env!("CARGO_PKG_VERSION");
        let mut backup_error = None;
        if core.setting("app_version").as_deref() != Some(version) {
            backup_error = store::safety_copy(version).err().map(|e| e.to_string());
            let _ = core.set_setting("app_version", version);
        }
        let posted = core.apply_pending();
        let v = core.version;
        let mut ws = Workspace {
            core,
            sealer,
            saved_version: 0,
            seen_version: v,
            last_change: 0.0,
            last_saved: None,
            save_error: None,
            retry_at: 0.0,
            backup_error,
            backup_version: 0,
            backup_at: 0.0,
            view: View::Mes,
            month: util::current_month(),
            privacy: false,
            dark,
            cache: Cache::default(),
            modal: Modal::None,
            toasts: Vec::new(),
            now: 0.0,
            views: views::ViewStates::default(),
            prices_rx: None,
            prices_busy: false,
            prices_at: f64::NEG_INFINITY,
            prices_forced: false,
            prices_errors: String::new(),
            pdf_rx: None,
            ctx: egui::Context::default(),
            cloud: Default::default(),
            search_rx: None,
            hello_rx: None,
            lock_requested: false,
            last_input: 0.0,
            last_pending: f64::NEG_INFINITY,
            show_help: false,
        };
        ws.dark = ws.core.setting("tema").map(|t| t != "claro").unwrap_or(dark);
        // Guardado inicial (puede haber recurrentes o intereses recién apuntados).
        ws.save_now();
        if posted > 0 {
            ws.toast(posted_text(posted), false);
        }
        ws
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toasts.push(Toast { text: text.into(), error, secs: if error { 7.0 } else { 3.5 }, until: None, undo_tx: None });
    }

    pub fn toast_undo(&mut self, text: impl Into<String>, tx_id: i64) {
        self.toasts.push(Toast { text: text.into(), error: false, secs: 6.0, until: None, undo_tx: Some(tx_id) });
    }

    /// Resultado de una operación: muestra el error si lo hay.
    pub fn report<T>(&mut self, r: Result<T, String>, ok_msg: Option<&str>) -> Option<T> {
        match r {
            Ok(v) => {
                if let Some(m) = ok_msg {
                    self.toast(m, false);
                }
                Some(v)
            }
            Err(e) => {
                self.toast(e, true);
                None
            }
        }
    }

    // ---------- guardado ----------

    fn mark_saved(&mut self) {
        self.saved_version = self.core.version;
        self.save_error = None;
        self.last_saved = Some(chrono::Local::now().format("%H:%M").to_string());
    }

    /// Guarda si hay cambios. Devuelve si todo ha quedado guardado.
    pub fn save_now(&mut self) -> bool {
        if self.core.version == self.saved_version {
            return true;
        }
        match write_file(&mut self.core, &self.sealer) {
            Ok(()) => {
                self.mark_saved();
                // La copia del día se pone al día cada 10 minutos (y al cerrar).
                if self.now >= self.backup_at {
                    self.backup();
                }
                true
            }
            Err(e) => {
                if self.save_error.as_deref() != Some(e.as_str()) {
                    self.toast(format!("No se pudo guardar: {e}"), true);
                }
                self.save_error = Some(e);
                self.retry_at = self.now + 5.0;
                false
            }
        }
    }

    /// Al bloquear o cerrar: guarda y deja la copia del día con lo último.
    pub fn save_all(&mut self) -> bool {
        let ok = self.save_now();
        if ok && self.backup_version != self.saved_version {
            self.backup();
        }
        ok
    }

    /// Copia el archivo ya guardado a las carpetas de copias.
    fn backup(&mut self) {
        self.backup_at = self.now + 600.0;
        self.backup_version = self.saved_version;
        let ext = self.core.setting("backup_dir").filter(|s| !s.trim().is_empty()).map(PathBuf::from);
        let r = std::fs::read(store::data_file()).map_err(|e| e.to_string()).and_then(|b| store::daily_backup(&b, ext.as_deref(), 30));
        let e = r.err();
        if let Some(e) = e.as_ref().filter(|e| self.backup_error.as_ref() != Some(e)) {
            self.toast(format!("La copia de seguridad ha fallado en {e}"), true);
        }
        self.backup_error = e;
    }

    /// No se bloquea con cambios sin guardar (se perderían): se tapan los
    /// importes y se avisa.
    pub fn lock_refused(&mut self) {
        self.privacy = true;
        self.last_input = self.now;
        let why = self.save_error.clone().unwrap_or_default();
        self.toast(format!("No se ha bloqueado: hay cambios que no se pueden guardar ({why}). Los importes quedan ocultos."), true);
    }

    /// Sustituye todos los datos por los de otra base, guardando antes una
    /// copia de los actuales.
    pub fn import_database(&mut self, path: &std::path::Path) -> Result<(), String> {
        let conn = db::import_sqlite_file(path)?;
        if !self.save_now() {
            return Err("No se pudieron guardar los datos actuales antes de sustituirlos: no se ha cambiado nada".into());
        }
        let name = format!("importar-{}", chrono::Local::now().format("%Y-%m-%d-%H%M%S"));
        store::safety_copy(&name).map_err(|e| format!("No se pudo hacer la copia previa: {e}"))?;
        // Estos datos son otros: si siguiera enlazado se juntarían con los de antes.
        if self.core.cloud_link().is_some() {
            self.cloud_unlink()?;
        }
        self.core.replace_all(conn);
        self.core.set_cloud_link(None)?;
        let _ = self.core.set_setting("app_version", env!("CARGO_PKG_VERSION"));
        self.core.apply_pending();
        self.views = views::ViewStates::default();
        Ok(())
    }

    pub fn change_password(&mut self, new: &str) -> Result<(), String> {
        // Primero se guarda con la clave nueva; si falla, todo sigue como estaba.
        let old = self.sealer.clone();
        let base = finanzillo_motor::nube::change_password(&mut self.core, &mut self.sealer, new, &crate::nube::read_base())?;
        if let Err(e) = write_file(&mut self.core, &self.sealer) {
            self.sealer = old;
            return Err(format!("No se pudo guardar con la contraseña nueva: sigue valiendo la de antes ({e})"));
        }
        // Si falla, la base vieja aún se puede leer hasta que se suba lo nuevo.
        let _ = crate::nube::write_base(&base);
        self.mark_saved();
        self.backup();
        self.drop_hello("la contraseña ha cambiado");
        Ok(())
    }

    /// La clave cambió: el PIN guardaba la anterior y ya no sirve.
    pub(super) fn drop_hello(&mut self, why: &str) {
        if crate::hello::enabled() {
            crate::hello::disable();
            self.toast(format!("El desbloqueo con PIN se ha desactivado porque {why}: vuelve a activarlo en Ajustes"), false);
        }
    }

    pub fn verify_password(&self, pw: &str) -> bool {
        std::fs::read(store::data_file()).map(|b| Sealer::open(&b, pw).is_ok()).unwrap_or(false)
    }

    // ---------- caché ----------

    pub fn refresh_cache(&mut self) {
        let key = (self.core.version, self.month.clone(), util::today_str());
        if self.cache.key == key {
            return;
        }
        let c = &self.core;
        self.cache.summary = c.summary(&self.month);
        self.cache.pulse = c.pulse(&self.month);
        self.cache.series = c.monthly_series(&self.month);
        self.cache.accounts = c.accounts();
        self.cache.portfolio = c.portfolio();
        self.cache.categories = c.categories(true);
        theme::assign_category_slots(&self.cache.categories);
        self.cache.templates = c.templates();
        self.cache.key = key;
    }

    pub fn networth(&mut self) -> &[NetPoint] {
        let v = (self.core.version, util::today_str());
        if self.cache.networth.as_ref().is_none_or(|(ver, _)| *ver != v) {
            self.cache.networth = Some((v, self.core.networth()));
        }
        &self.cache.networth.as_ref().unwrap().1
    }

    pub fn account_names(&self) -> Vec<String> {
        self.cache.accounts.iter().map(|a| a.name.clone()).collect()
    }

    pub fn active_categories(&self, ty: &str) -> Vec<(Option<i64>, String)> {
        self.cache.categories.iter().filter(|c| c.ty == ty && !c.archived).map(|c| (Some(c.id), c.name.clone())).collect()
    }

    // ---------- precios en segundo plano ----------

    /// Pide los precios. Sin `force`, solo si tienen más de 15 minutos y sin
    /// insistir antes de ese tiempo aunque fallen.
    pub fn refresh_prices(&mut self, force: bool) {
        if self.prices_busy {
            return;
        }
        let req = self.core.price_requests();
        if req.is_empty() {
            // Solo hay inversiones manuales (o ninguna): basta la foto del día.
            self.core.store_prices(&[]);
            return;
        }
        if !force && (self.now - self.prices_at < 900.0 || !self.core.prices_stale()) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::ledger::investments::fetch_prices(req));
            ctx.request_repaint();
        });
        self.prices_rx = Some(rx);
        self.prices_busy = true;
        self.prices_at = self.now;
        self.prices_forced = force;
    }

    /// Genera el PDF en otro hilo: el navegador tarda unos segundos.
    pub fn export_pdf(&mut self, html: String, path: PathBuf) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(views::informe::html_to_pdf(&html, &path).map(|()| path));
            ctx.request_repaint();
        });
        self.pdf_rx = Some(rx);
    }

    /// Activa el desbloqueo con el PIN de Windows (pide el PIN).
    pub fn enable_hello(&mut self) {
        if self.hello_rx.is_some() {
            return;
        }
        let material = self.sealer.key_material();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::hello::enable(material));
        });
        self.hello_rx = Some(rx);
    }

    fn poll_background(&mut self) {
        if let Some(r) = poll(&mut self.hello_rx) {
            match r.unwrap_or_else(|| Err("No se pudo activar el PIN de Windows".into())) {
                Ok(()) => self.toast("Listo: la próxima vez podrás entrar con el PIN de Windows", false),
                Err(e) => self.toast(e, true),
            }
        }
        if let Some(r) = poll(&mut self.pdf_rx) {
            match r.unwrap_or_else(|| Err("No se pudo generar el PDF".into())) {
                Ok(path) => {
                    self.toast("PDF guardado", false);
                    let _ = std::process::Command::new("explorer").arg(path).spawn();
                }
                Err(e) => self.toast(e, true),
            }
        }
        if let Some(r) = poll(&mut self.prices_rx) {
            self.prices_busy = false;
            let errors = self.core.store_prices(&r.unwrap_or_default()).join(" · ");
            // Los fallos de las actualizaciones automáticas se avisan una vez.
            if !errors.is_empty() && (self.prices_forced || errors != self.prices_errors) {
                self.toast(format!("Precios sin actualizar: {errors}"), true);
            }
            self.prices_errors = errors;
        }
    }

    // ---------- interfaz ----------

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.memory(|m| m.focused().is_some());
        let modal_open = !matches!(self.modal, Modal::None);
        let mut go: Option<View> = None;
        ctx.input_mut(|i| {
            if (i.consume_key(Modifiers::COMMAND, Key::N) || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N)) && !modal_open {
                self.modal = Modal::new_tx(&self.core);
            }
            if i.consume_key(Modifiers::COMMAND, Key::T) && !modal_open {
                self.modal = Modal::new_transfer();
            }
            if i.consume_key(Modifiers::COMMAND, Key::S) {
                self.saved_version = 0;
                self.save_error = None;
                // Si falla, `save_now` ya lo dice.
                if self.save_now() {
                    self.toast("Guardado", false);
                }
            }
            if i.consume_key(Modifiers::COMMAND, Key::H) {
                self.privacy = !self.privacy;
            }
            if i.consume_key(Modifiers::COMMAND, Key::L) {
                self.lock_requested = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::F) && !modal_open {
                go = Some(View::Movimientos);
                self.views.mov.focus_search = true;
            }
            if i.consume_key(Modifiers::NONE, Key::F1) {
                self.show_help = !self.show_help;
            }
            let nums = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9, Key::Num0];
            for (k, (v, _, _)) in nums.iter().zip(NAV.iter()) {
                if i.consume_key(Modifiers::COMMAND, *k) && !modal_open {
                    go = Some(*v);
                }
            }
            if !typing && !modal_open {
                if i.consume_key(Modifiers::ALT, Key::ArrowLeft) || i.consume_key(Modifiers::COMMAND, Key::PageUp) {
                    self.move_month(-1);
                }
                if i.consume_key(Modifiers::ALT, Key::ArrowRight) || i.consume_key(Modifiers::COMMAND, Key::PageDown) {
                    self.move_month(1);
                }
            }
        });
        if let Some(v) = go {
            self.view = v;
        }
    }

    /// Cambia el mes que se está viendo (Movimientos tiene el suyo).
    fn move_month(&mut self, by: i32) {
        if self.view == View::Movimientos {
            self.views.mov.move_month(by);
        } else {
            self.month = util::add_months(&self.month, by);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let pal = p();
        egui::Panel::left("nav")
            .exact_size(212.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(pal.bg).inner_margin(egui::Margin { left: 14, right: 12, top: 20, bottom: 14 }).stroke(Stroke::NONE))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                ui.painter().vline(rect.right() + 12.0, rect.y_range().expand(40.0), Stroke::new(1.0, pal.line));
                ui.label(RichText::new("FinanZillo").font(theme::display(19.0)).color(pal.ink));
                ui.add_space(2.0);
                let (y, m) = util::month_parts(&self.month);
                ui.label(RichText::new(format!("FZ {y}·{m:02}")).font(theme::mono(11.0)).color(pal.muted).extra_letter_spacing(1.5));
                ui.add_space(22.0);
                for (i, (v, label, icon)) in NAV.iter().enumerate() {
                    let sel = self.view == *v;
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                    let hov = resp.hovered();
                    if sel || hov {
                        ui.painter().rect_filled(rect, w::R2, if sel { pal.surface2 } else { pal.surface });
                    }
                    if sel {
                        let b = egui::Rect::from_min_max(pos2(rect.right() - 5.0, rect.top()), rect.right_bottom());
                        ui.painter().rect_filled(b, CornerRadius::ZERO, pal.signal);
                    }
                    let col = if sel { pal.ink } else if hov { pal.ink } else { pal.ink2 };
                    ui.painter().text(pos2(rect.left() + 18.0, rect.center().y), Align2::CENTER_CENTER, *icon, theme::icon(18.0), col);
                    ui.painter().text(pos2(rect.left() + 36.0, rect.center().y), Align2::LEFT_CENTER, *label, theme::medium(14.0), col);
                    let num = if i == 9 { "0".to_string() } else { (i + 1).to_string() };
                    if hov && i < 10 {
                        ui.painter().text(pos2(rect.right() - 14.0, rect.center().y), Align2::RIGHT_CENTER, format!("Ctrl+{num}"), theme::mono(10.0), pal.muted);
                    }
                    if resp.clicked() {
                        self.view = *v;
                    }
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let state = match (&self.save_error, &self.last_saved) {
                        (Some(_), _) => RichText::new("Sin guardar · reintentando").color(pal.critical),
                        (None, Some(t)) if self.core.version == self.saved_version => RichText::new(format!("Cifrado · guardado {t}")).color(pal.muted),
                        _ => RichText::new("Cifrado · guardando…").color(pal.muted),
                    };
                    ui.label(state.font(theme::mono(10.5)));
                    super::sincro::sidebar_note(self, ui);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let eye = if self.privacy { ic::EYE_SLASH } else { ic::EYE };
                        if w::icon_button(ui, eye, "Ocultar importes (Ctrl+H)").clicked() {
                            self.privacy = !self.privacy;
                        }
                        let th = if self.dark { ic::SUN } else { ic::MOON };
                        if w::icon_button(ui, th, "Cambiar tema claro/oscuro").clicked() {
                            self.dark = !self.dark;
                            let v = if self.dark { "oscuro" } else { "claro" };
                            let _ = self.core.set_setting("tema", v);
                        }
                        if w::icon_button(ui, ic::LOCK_SIMPLE, "Bloquear (Ctrl+L)").clicked() {
                            self.lock_requested = true;
                        }
                        if w::icon_button(ui, ic::KEYBOARD, "Atajos de teclado (F1)").clicked() {
                            self.show_help = !self.show_help;
                        }
                    });
                });
            });
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        if !self.show_help {
            return;
        }
        let pal = p();
        let mut open = true;
        egui::Window::new(RichText::new("Atajos de teclado").font(theme::wide(15.0)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                egui::Grid::new("atajos").num_columns(2).spacing([28.0, 8.0]).show(ui, |ui| {
                    for (k, d) in [
                        ("Ctrl+N", "Nuevo movimiento (Ctrl+Enter guarda)"),
                        ("Ctrl+T", "Transferencia entre cuentas"),
                        ("Ctrl+F", "Buscar movimientos"),
                        ("Alt+← / Alt+→", "Mes anterior / siguiente"),
                        ("Ctrl+1 … Ctrl+0", "Ir a cada sección"),
                        ("Ctrl+H", "Ocultar o mostrar importes"),
                        ("Ctrl+S", "Guardar ahora (también se guarda solo)"),
                        ("Ctrl+L", "Bloquear con contraseña"),
                        ("Esc", "Cerrar el diálogo"),
                        ("F1", "Esta ayuda"),
                    ] {
                        ui.label(RichText::new(k).font(theme::mono(13.0)).color(pal.ink));
                        ui.label(RichText::new(d).color(pal.ink2));
                        ui.end_row();
                    }
                });
            });
        if !open || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_help = false;
        }
    }

    /// Dibuja todo. Devuelve true si hay que bloquear.
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        let ctx = ui.ctx().clone();
        self.ctx = ctx.clone();
        self.now = ctx.input(|i| i.time);
        if ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving()) {
            self.last_input = self.now;
        }
        self.poll_background();
        if self.hello_rx.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        self.shortcuts(&ctx);

        // Cambios de datos → programar guardado (pequeña espera para agrupar).
        if self.core.version != self.seen_version {
            self.seen_version = self.core.version;
            self.last_change = self.now;
        }
        if self.core.version != self.saved_version && self.now - self.last_change > 0.8 && self.now >= self.retry_at {
            self.save_now();
        }
        if self.core.version != self.saved_version {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        // Al cambiar de día (app abierta de un día para otro) entran recurrentes e intereses.
        if self.now - self.last_pending > 60.0 {
            self.last_pending = self.now;
            let posted = self.core.apply_pending();
            if posted > 0 {
                self.toast(posted_text(posted), false);
            }
            self.refresh_prices(false);
        }
        // Autobloqueo por inactividad.
        let mins: f64 = self.core.setting("autolock_min").and_then(|v| v.parse().ok()).unwrap_or(15.0);
        if mins > 0.0 && self.last_input > 0.0 && self.now - self.last_input > mins * 60.0 {
            self.lock_requested = true;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(30));

        self.cloud_tick();

        self.refresh_cache();
        self.sidebar(ui);
        let pal = p();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.bg).inner_margin(egui::Margin { left: 30, right: 28, top: 20, bottom: 0 })).show(ui, |ui| {
            views::show(self, ui);
        });

        super::forms::show(self, &ctx);
        self.help_window(&ctx);
        if let Some(id) = w::show_toasts(&ctx, &mut self.toasts, self.now) {
            if self.core.delete_tx(id).is_ok() {
                self.toast("Apunte deshecho", false);
            }
        }
        let lock = self.lock_requested;
        self.lock_requested = false;
        lock
    }
}

/// Respuesta de un hilo, si ha llegado: `Some(None)` si se cayó sin responder.
pub fn poll<T>(rx: &mut Option<Receiver<T>>) -> Option<Option<T>> {
    let r = match rx.as_ref()?.try_recv() {
        Ok(v) => Some(v),
        Err(TryRecvError::Disconnected) => None,
        Err(TryRecvError::Empty) => return None,
    };
    *rx = None;
    Some(r)
}

fn posted_text(n: usize) -> String {
    if n == 1 { "Se ha apuntado 1 movimiento automático".into() } else { format!("Se han apuntado {n} movimientos automáticos (recurrentes e intereses)") }
}

/// Encabezado de sección: título + navegación de mes opcional.
pub fn header(ui: &mut Ui, title: &str, month: Option<&mut String>) -> bool {
    let pal = p();
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::wide(22.0)).color(pal.ink));
        if let Some(m) = month {
            ui.add_space(12.0);
            if w::icon_button(ui, ic::CARET_LEFT, "Mes anterior (Alt+←)").clicked() {
                *m = util::add_months(m, -1);
                changed = true;
            }
            ui.label(RichText::new(util::cap(&util::month_label(m))).font(theme::medium(15.0)).color(pal.ink2));
            if w::icon_button(ui, ic::CARET_RIGHT, "Mes siguiente (Alt+→)").clicked() {
                *m = util::add_months(m, 1);
                changed = true;
            }
            if *m != util::current_month() && w::button(ui, None, "Hoy", Kind::Ghost).clicked() {
                *m = util::current_month();
                changed = true;
            }
        }
    });
    ui.add_space(6.0);
    changed
}

/// Título del mes con flechas (cabecera de la vista Mes).
pub fn header_inline(ui: &mut Ui, m: &mut String) -> bool {
    let pal = p();
    let mut changed = false;
    ui.label(RichText::new(util::cap(&util::month_label(m))).font(theme::wide(24.0)).color(pal.ink));
    ui.add_space(6.0);
    if w::icon_button(ui, ic::CARET_LEFT, "Mes anterior (Alt+←)").clicked() {
        *m = util::add_months(m, -1);
        changed = true;
    }
    if w::icon_button(ui, ic::CARET_RIGHT, "Mes siguiente (Alt+→)").clicked() {
        *m = util::add_months(m, 1);
        changed = true;
    }
    if *m != util::current_month() && w::button(ui, None, "Volver a hoy", Kind::Ghost).clicked() {
        *m = util::current_month();
        changed = true;
    }
    changed
}
