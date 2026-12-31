//! Tener lo mismo en el PC y en el iPhone. La red va en otro hilo; juntar los
//! datos se hace aquí, sin diálogos abiertos, porque juntar puede cambiar los
//! números internos de lo que se está editando.

use std::sync::mpsc::{Receiver, channel};

use egui::{RichText, Ui, pos2, vec2};
use egui_phosphor::light as ic;
use finanzillo_motor::nube as sealed;
use finanzillo_motor::sync::{Link, pack_base};

use super::forms::{Confirm, Modal};
use super::theme::{self, p};
use super::widgets::{self as w, Kind};
use super::workspace::{View, Workspace, poll};
use crate::nube::{self, Device, Fail, Reply};
use crate::{store, util};

/// Cómo se crea la nube y se instala en el iPhone.
const GUIDE: &str = "https://github.com/adrmoralf/FinanZillo/blob/main/movil/README.md";
/// Segundos entre un cambio y su subida (agrupa los que van seguidos).
const AFTER_CHANGE: f64 = 2.5;
/// Segundos entre dos miradas a la nube.
const EVERY: f64 = 120.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Working,
    UpToDate,
    Offline,
    /// En otro aparato se ha cambiado la contraseña.
    Password,
    /// Se quitó este aparato desde otro.
    Unlinked,
    Failed(String),
}

/// Lo que se le pide a la red.
enum Job {
    Get { known: Option<i64> },
    Put { over: i64, data: Vec<u8> },
}

enum Step {
    Got(Result<Reply, Fail>),
    Sent { data: Vec<u8>, r: Result<Option<i64>, Fail> },
}

impl Job {
    fn run(self, l: &Link, quick: bool) -> Step {
        match self {
            Job::Get { known } => Step::Got(nube::get(l, known, if quick { 4 } else { 30 })),
            Job::Put { over, data } => {
                let r = nube::put(l, over, &data, if quick { 6 } else { 60 });
                Step::Sent { data, r }
            }
        }
    }
}

/// Respuestas a lo que se pide desde Ajustes.
enum Answer {
    Free(String, Result<bool, Fail>),
    Joined(String, Result<String, Fail>),
    Adopted(Result<Reply, Fail>, String),
    Wiped(Result<(), Fail>),
    Removed(Result<(), Fail>),
}

#[derive(Default)]
pub struct Cloud {
    pub state: State,
    /// Hora de la última vez que todo quedó igual.
    at: Option<String>,
    link: Option<Link>,
    rx: Option<Receiver<Step>>,
    ask: Option<Receiver<Answer>>,
    /// Cuándo toca mirar otra vez.
    due: f64,
    tries: u32,
    /// Versión de los datos ya vista, y la que está igual que en la nube.
    seen: u64,
    equal: u64,
    /// La de los datos que se están subiendo.
    sent: u64,
    focused: bool,
    // Formulario de Ajustes.
    url: String,
    code: String,
    need_code: bool,
    password: String,
    error: String,
}

/// «Enlazar otro aparato»: el código llega de la nube.
pub struct CodeDialog {
    rx: Option<Receiver<Result<(String, i64), Fail>>>,
    code: Option<(String, i64)>,
    error: String,
}

pub struct DevicesDialog {
    rx: Option<Receiver<Result<Vec<Device>, Fail>>>,
    list: Option<Vec<Device>>,
    error: String,
}

#[cfg(debug_assertions)]
impl CodeDialog {
    pub fn shown(&self) -> Option<String> {
        self.code.as_ref().map(|c| c.0.clone())
    }
}

#[cfg(debug_assertions)]
impl DevicesDialog {
    pub fn shown(&self) -> bool {
        self.list.is_some()
    }
}

fn in_thread<T: Send + 'static>(ctx: &egui::Context, f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(f());
        ctx.request_repaint();
    });
    rx
}

fn lost() -> Fail {
    Fail::Other("La consulta a la nube se ha interrumpido. Vuelve a intentarlo.".into())
}

impl Workspace {
    // ---------- sincronizar ----------

    /// Cada fotograma: recoge respuestas y mira si toca sincronizar.
    pub(super) fn cloud_tick(&mut self) {
        if self.core.version != self.cloud.seen {
            self.cloud.seen = self.core.version;
            self.cloud.link = self.core.cloud_link();
            self.cloud.due = self.now + AFTER_CHANGE;
        }
        if let Some(a) = poll(&mut self.cloud.ask) {
            self.cloud_answer(a);
        }
        let Some(link) = self.cloud.link.clone() else { return };
        if let Some(step) = poll(&mut self.cloud.rx) {
            let next = match step {
                Some(s) => self.cloud_step(s, false),
                None => {
                    self.cloud_rest(State::Failed(lost().to_string()));
                    None
                }
            };
            if let Some(job) = next {
                self.cloud_spawn(link, job);
            }
            return;
        }
        // Al volver a la ventana se mira enseguida si hay algo del iPhone.
        let focused = self.ctx.input(|i| i.focused);
        if focused && !self.cloud.focused {
            self.cloud.due = self.cloud.due.min(self.now + 0.5);
        }
        self.cloud.focused = focused;
        if self.cloud.rx.is_some() || matches!(self.cloud.state, State::Password | State::Unlinked) {
            return;
        }
        let wait = self.cloud.due - self.now;
        if wait > 0.0 {
            self.ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait.min(EVERY)));
            return;
        }
        if self.cloud_quiet() {
            self.cloud.tries = 0;
            let job = self.cloud_first();
            self.cloud_spawn(link, job);
        } else {
            self.cloud.due = self.now + 1.0;
        }
    }

    pub fn sync_now(&mut self) {
        self.cloud.due = 0.0;
        self.cloud.state = State::Working;
    }

    /// Al bloquear o cerrar: lo que falte se sube antes de irse, sin esperar mucho.
    pub fn sync_last(&mut self) {
        let Some(link) = self.core.cloud_link() else { return };
        if self.core.version == self.cloud.equal || !matches!(self.cloud.state, State::UpToDate | State::Working) || !self.save_now() {
            return;
        }
        self.cloud.tries = 0;
        // Si ya había algo en marcha, se termina primero.
        let mut job = match self.cloud.rx.take().map(|rx| rx.recv_timeout(std::time::Duration::from_secs(5))) {
            Some(Ok(step)) => self.cloud_step(step, true),
            Some(Err(_)) => return,
            None => None,
        };
        if job.is_none() && self.core.version != self.cloud.equal && matches!(self.cloud.state, State::UpToDate | State::Working) {
            job = Some(self.cloud_first());
        }
        while let Some(j) = job {
            job = self.cloud_step(j.run(&link, true), true);
            if self.cloud.tries > 1 {
                break;
            }
        }
    }

    /// Todo guardado y nadie editando (los diálogos del enlace no tocan los datos).
    fn cloud_quiet(&self) -> bool {
        matches!(self.modal, Modal::None | Modal::LinkCode(_) | Modal::Devices(_)) && self.core.version == self.saved_version
    }

    fn cloud_first(&self) -> Job {
        let v = self.core.cloud_link().map_or(0, |l| l.version);
        Job::Get { known: (v > 0 && !nube::read_base().is_empty()).then_some(v) }
    }

    fn cloud_spawn(&mut self, link: Link, job: Job) {
        if self.cloud.state != State::UpToDate {
            self.cloud.state = State::Working;
        }
        self.cloud.rx = Some(in_thread(&self.ctx, move || job.run(&link, false)));
    }

    fn cloud_rest(&mut self, state: State) {
        if state == State::UpToDate {
            self.cloud.at = Some(chrono::Local::now().format("%H:%M").to_string());
        }
        self.cloud.state = state;
        self.cloud.due = self.now + EVERY;
    }

    fn cloud_fail(&mut self, e: Fail) {
        self.cloud_rest(match e {
            Fail::Offline => State::Offline,
            Fail::Unlinked => State::Unlinked,
            Fail::Other(e) => State::Failed(e),
        });
    }

    /// Un paso con lo que ha contestado la nube. Devuelve la siguiente petición.
    fn cloud_step(&mut self, step: Step, closing: bool) -> Option<Job> {
        match self.cloud_try(step, closing) {
            Ok(next) => next,
            Err(e) if e == sealed::OTHER_PASSWORD => {
                self.cloud_rest(State::Password);
                None
            }
            Err(e) => {
                self.cloud_rest(State::Failed(e));
                None
            }
        }
    }

    fn cloud_try(&mut self, step: Step, closing: bool) -> Result<Option<Job>, String> {
        let Some(link) = self.core.cloud_link() else { return Ok(None) };
        match step {
            Step::Got(Err(e)) | Step::Sent { r: Err(e), .. } => {
                self.cloud_fail(e);
                Ok(None)
            }
            Step::Got(Ok(r)) => {
                if !closing && !self.cloud_quiet() {
                    self.cloud.due = self.now + 1.0;
                    return Ok(None);
                }
                let mut version = link.version;
                if r.status == 200 {
                    let news = sealed::receive(&mut self.core, &self.sealer, &nube::read_base(), &r.body)?.news;
                    version = r.version;
                    self.cloud_keep(&link, version, &r.body)?;
                    if news {
                        self.after_merge();
                    }
                } else if r.status == 204 && version > 0 {
                    // La nube se ha vaciado: se sube lo de aquí como la primera vez.
                    version = 0;
                    nube::write_base(&[])?;
                } else if r.status == 304 && self.core.version == self.cloud.equal {
                    self.cloud_rest(State::UpToDate);
                    return Ok(None);
                }
                if !sealed::pending(&self.core, &self.sealer, &nube::read_base())? {
                    self.cloud_equal(self.core.version);
                    return Ok(None);
                }
                let data = sealed::outgoing(&mut self.core, &self.sealer)?;
                self.cloud.sent = self.core.version;
                Ok(Some(Job::Put { over: version, data }))
            }
            Step::Sent { r: Ok(None), .. } => {
                self.cloud.tries += 1;
                if self.cloud.tries >= 5 {
                    return Err("Otro aparato está guardando a la vez. Se volverá a intentar en un rato.".into());
                }
                Ok(Some(self.cloud_first()))
            }
            Step::Sent { data, r: Ok(Some(version)) } => {
                // Lo que se haya tocado mientras subía irá en la próxima.
                let touched = self.core.version != self.cloud.sent;
                sealed::sent(&mut self.core)?;
                self.cloud_keep(&link, version, &data)?;
                self.cloud_equal(if touched { self.cloud.sent } else { self.core.version });
                Ok(None)
            }
        }
    }

    /// Primero los datos y después la base: si se corta en medio, la próxima
    /// vez solo se sube de más.
    fn cloud_keep(&mut self, link: &Link, version: i64, sealed: &[u8]) -> Result<(), String> {
        self.core.set_cloud_link(Some(&Link { version, ..link.clone() }))?;
        if !self.save_now() {
            return Err("No se han podido guardar los datos en el PC".into());
        }
        nube::write_base(&pack_base(version, sealed)).map_err(|e| format!("No se ha podido guardar en el PC: {e}"))
    }

    /// `version` es la de los datos que están igual que en la nube.
    fn cloud_equal(&mut self, version: u64) {
        self.cloud_rest(State::UpToDate);
        self.cloud.equal = version;
        if version == self.core.version {
            self.cloud.seen = version;
        } else {
            self.cloud.due = self.now + AFTER_CHANGE;
        }
        self.cloud.link = self.core.cloud_link();
    }

    /// Han entrado datos del otro aparato: lo que apunta a números internos ya no vale.
    fn after_merge(&mut self) {
        self.toasts.retain(|t| t.undo_tx.is_none());
        if let Some(id) = self.views.mov.category {
            let same = self.cache.categories.iter().find(|c| c.id == id).map(|c| (c.name.clone(), c.ty.clone()));
            self.views.mov.category = same.and_then(|(n, ty)| self.core.categories(true).into_iter().find(|c| c.name == n && c.ty == ty)).map(|c| c.id);
        }
    }

    // ---------- enlazar y desenlazar ----------

    fn cloud_answer(&mut self, a: Option<Answer>) {
        let fail = |s: &mut Self, e: Fail| s.cloud.error = e.to_string();
        match a {
            None => fail(self, lost()),
            Some(Answer::Free(url, Ok(true))) => self.ask(move || Answer::Joined(url.clone(), nube::join(&url, None))),
            Some(Answer::Free(url, Ok(false))) => {
                self.cloud.url = url;
                self.cloud.need_code = true;
            }
            Some(Answer::Joined(url, Ok(token))) => {
                if let Err(e) = self.cloud_link(&url, &token) {
                    self.cloud.error = e;
                }
            }
            Some(Answer::Adopted(Ok(r), pass)) if r.status == 200 => {
                let base = nube::read_base();
                match sealed::adopt(&mut self.core, &mut self.sealer, &r.body, &pass, &base) {
                    Ok(base) => {
                        if self.save_now() && nube::write_base(&base).is_ok() {
                            self.drop_hello("la contraseña es la del otro aparato");
                            self.toast("Contraseña cambiada: ahora es la misma que en tus otros aparatos", false);
                        }
                        self.sync_now();
                    }
                    Err(e) if e == sealed::OTHER_PASSWORD => self.cloud.error = "Esa no es la contraseña de los otros aparatos".into(),
                    Err(e) => self.cloud.error = e,
                }
            }
            Some(Answer::Adopted(Ok(_), _)) => self.sync_now(),
            Some(Answer::Wiped(Ok(()))) => {
                self.cloud_forget();
                self.toast("Nube vaciada. Tus datos siguen en este PC.", false);
            }
            Some(Answer::Removed(Ok(()))) => {
                self.toast("Aparato quitado", false);
                if matches!(self.modal, Modal::None) {
                    self.modal = Modal::Devices(self.devices_dialog());
                }
            }
            Some(Answer::Free(_, Err(e)) | Answer::Joined(_, Err(e)) | Answer::Adopted(Err(e), _)) => fail(self, e),
            Some(Answer::Wiped(Err(e)) | Answer::Removed(Err(e))) => self.toast(e.to_string(), true),
        }
    }

    fn ask(&mut self, f: impl FnOnce() -> Answer + Send + 'static) {
        self.cloud.error.clear();
        self.cloud.ask = Some(in_thread(&self.ctx, f));
    }

    fn cloud_ask_url(&mut self) {
        match nube::clean_url(&self.cloud.url) {
            Ok(url) => self.ask(move || Answer::Free(url.clone(), nube::is_free(&url))),
            Err(e) => self.cloud.error = e,
        }
    }

    fn cloud_ask_code(&mut self) {
        let (url, code) = (self.cloud.url.clone(), self.cloud.code.clone());
        self.ask(move || Answer::Joined(url.clone(), nube::join(&url, Some(&code))));
    }

    fn cloud_ask_password(&mut self) {
        if let Some(l) = self.core.cloud_link() {
            let pass = std::mem::take(&mut self.cloud.password);
            self.ask(move || Answer::Adopted(nube::get(&l, None, 30), pass));
        }
    }

    fn cloud_link(&mut self, url: &str, token: &str) -> Result<(), String> {
        if !self.save_now() {
            return Err("No se han podido guardar los datos antes de enlazar".into());
        }
        // Lo de aquí se va a juntar con lo de allí: se guarda aparte como estaba.
        store::safety_copy("enlazar").map_err(|e| format!("No se pudo hacer la copia previa: {e}"))?;
        nube::write_base(&[])?;
        self.core.set_cloud_link(Some(&Link { url: url.into(), token: token.into(), version: 0 }))?;
        self.save_now();
        self.cloud = Cloud::default();
        self.cloud.seen = self.core.version;
        self.cloud.link = self.core.cloud_link();
        self.toast("PC enlazado con tu nube", false);
        Ok(())
    }

    /// Olvida el enlace en este PC.
    fn cloud_forget(&mut self) {
        let _ = self.core.set_cloud_link(None);
        let _ = nube::write_base(&[]);
        self.cloud = Cloud { url: self.cloud.link.take().map(|l| l.url).unwrap_or_default(), ..Default::default() };
    }

    pub(super) fn cloud_unlink(&mut self) -> Result<(), String> {
        if let Some(l) = self.core.cloud_link() {
            // Sin conexión se queda en la lista: se puede quitar desde otro aparato.
            std::thread::spawn(move || nube::leave(&l));
        }
        self.cloud_forget();
        Ok(())
    }

    pub(super) fn cloud_wipe(&mut self) -> Result<(), String> {
        if let Some(l) = self.core.cloud_link() {
            self.ask(move || Answer::Wiped(nube::wipe(&l)));
        }
        Ok(())
    }

    pub(super) fn cloud_remove(&mut self, id: i64) -> Result<(), String> {
        if let Some(l) = self.core.cloud_link() {
            self.ask(move || Answer::Removed(nube::remove_device(&l, id)));
        }
        Ok(())
    }

    fn code_dialog(&self) -> CodeDialog {
        let rx = self.core.cloud_link().map(|l| in_thread(&self.ctx, move || nube::new_code(&l)));
        CodeDialog { rx, code: None, error: String::new() }
    }

    fn devices_dialog(&self) -> DevicesDialog {
        let rx = self.core.cloud_link().map(|l| in_thread(&self.ctx, move || nube::devices(&l)));
        DevicesDialog { rx, list: None, error: String::new() }
    }
}

/// Lo que hacen los formularios de Ajustes, para las pruebas.
#[cfg(any(test, debug_assertions))]
#[cfg_attr(not(test), allow(dead_code))]
impl Workspace {
    pub fn open_code(&mut self) {
        self.modal = Modal::LinkCode(self.code_dialog());
    }
    pub fn open_devices(&mut self) {
        self.modal = Modal::Devices(self.devices_dialog());
    }
    pub fn cloud_text(&self) -> String {
        format!("{:?}", self.cloud.state)
    }
    pub fn cloud_error(&self) -> &str {
        &self.cloud.error
    }
    pub fn cloud_needs_code(&self) -> bool {
        self.cloud.need_code
    }
    pub fn cloud_connect(&mut self, url: &str, code: &str) {
        (self.cloud.url, self.cloud.code) = (url.into(), code.into());
        if code.is_empty() { self.cloud_ask_url() } else { self.cloud_ask_code() }
    }
    pub fn cloud_adopt(&mut self, pass: &str) {
        self.cloud.password = pass.into();
        self.cloud_ask_password();
    }
}

// ---------- Ajustes ----------

fn error_line(ui: &mut Ui, text: &str) {
    if !text.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(ic::WARNING).font(theme::icon(15.0)).color(p().critical));
            ui.label(RichText::new(text).color(p().critical));
        });
    }
}

/// Contenido de «iPhone y nube».
pub fn section(ws: &mut Workspace, ui: &mut Ui) {
    if ws.cloud.link.is_some() { linked(ws, ui) } else { unlinked(ws, ui) }
}

fn unlinked(ws: &mut Workspace, ui: &mut Ui) {
    let pal = p();
    let busy = ws.cloud.ask.is_some();
    let mut go = false;
    ui.horizontal(|ui| {
        ui.label("Dirección de tu nube");
        let r = ui.add_enabled_ui(!busy && !ws.cloud.need_code, |ui| w::text_field(ui, &mut ws.cloud.url, "finanzillo.tu-usuario.workers.dev", 340.0)).inner;
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if busy {
            ui.spinner();
            ui.label(RichText::new("Conectando…").color(pal.ink2));
        } else if !ws.cloud.need_code {
            let ready = !ws.cloud.url.trim().is_empty();
            go = w::button_ex(ui, Some(ic::CLOUD_ARROW_UP), "Conectar", Kind::Primary, false, ready).clicked() || enter && ready;
        } else if w::button(ui, None, "Cambiar", Kind::Ghost).clicked() {
            ws.cloud.need_code = false;
            ws.cloud.error.clear();
        }
    });
    if go {
        ws.cloud_ask_url();
    }
    if ws.cloud.need_code {
        ui.label(RichText::new("Esta nube ya tiene un aparato enlazado. Pide un código en él: en el iPhone, Más → Ajustes → Nube → Enlazar otro aparato. Lo que hay en este PC se juntará con lo de allí.").color(pal.ink2));
        ui.horizontal(|ui| {
            ui.label("Código");
            let r = w::text_field(ui, &mut ws.cloud.code, "ABCD 2345", 130.0);
            let ready = !busy && ws.cloud.code.chars().filter(char::is_ascii_alphanumeric).count() == 8;
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (w::button_ex(ui, Some(ic::LINK), "Enlazar", Kind::Primary, false, ready).clicked() || enter) && ready {
                ws.cloud_ask_code();
            }
        });
    }
    error_line(ui, &ws.cloud.error);
    if w::button(ui, Some(ic::BOOK_OPEN), "Cómo crear tu nube, paso a paso", Kind::Ghost).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(GUIDE));
    }
}

fn linked(ws: &mut Workspace, ui: &mut Ui) {
    let pal = p();
    let (icon, text, col) = match &ws.cloud.state {
        State::UpToDate => (ic::CLOUD_CHECK, format!("Todo al día{}", ws.cloud.at.as_ref().map(|t| format!(" · {t}")).unwrap_or_default()), pal.positive),
        State::Working => (ic::CLOUD_ARROW_UP, "Sincronizando…".into(), pal.ink2),
        State::Offline => (ic::CLOUD_SLASH, "Sin conexión con tu nube: se pondrá al día cuando vuelva".into(), pal.ink2),
        State::Password => (ic::KEY, "En otro aparato se ha cambiado la contraseña. Escríbela para seguir sincronizando.".into(), pal.critical),
        State::Unlinked => (ic::LINK_BREAK, "Este PC se quitó desde otro aparato, o la nube se vació. Tus datos siguen aquí.".into(), pal.critical),
        State::Failed(e) => (ic::CLOUD_WARNING, e.clone(), pal.critical),
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(icon).font(theme::icon(17.0)).color(col));
        ui.label(RichText::new(text).color(col));
    });
    if let Some(l) = &ws.cloud.link {
        ui.label(RichText::new(&l.url).font(theme::mono(12.0)).color(pal.ink2));
    }
    if ws.cloud.state == State::Password {
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut ws.cloud.password).password(true).hint_text("Contraseña nueva").desired_width(220.0).margin(egui::Margin::symmetric(10, 7)));
            let ready = !ws.cloud.password.is_empty() && ws.cloud.ask.is_none();
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (w::button_ex(ui, Some(ic::KEY), "Usar esta contraseña", Kind::Primary, false, ready).clicked() || enter) && ready {
                ws.cloud_ask_password();
            }
            if ws.cloud.ask.is_some() {
                ui.spinner();
            }
        });
        ui.label(RichText::new("A partir de ahora será también la de este PC.").color(pal.muted));
    }
    error_line(ui, &ws.cloud.error);
    ui.horizontal(|ui| {
        if ws.cloud.state == State::Unlinked {
            if w::button(ui, Some(ic::LINK), "Volver a enlazar", Kind::Secondary).clicked() {
                ws.cloud_forget();
            }
            return;
        }
        let busy = ws.cloud.rx.is_some();
        if w::button_ex(ui, Some(ic::ARROWS_CLOCKWISE), "Sincronizar ahora", Kind::Secondary, false, !busy).clicked() && !busy {
            ws.sync_now();
        }
        if w::button(ui, Some(ic::DEVICE_MOBILE), "Enlazar otro aparato…", Kind::Secondary).clicked() {
            ws.modal = Modal::LinkCode(ws.code_dialog());
        }
        if w::button(ui, Some(ic::DEVICES), "Aparatos…", Kind::Secondary).clicked() {
            ws.modal = Modal::Devices(ws.devices_dialog());
        }
        if w::button(ui, None, "Desenlazar", Kind::Ghost).clicked() {
            ws.modal = Modal::Confirm {
                title: "¿Desenlazar este PC?".into(),
                body: "Deja de sincronizarse con el iPhone. Los datos se quedan como están en los dos.".into(),
                button: "Desenlazar".into(),
                action: Confirm::CloudUnlink,
            };
        }
    });
}

/// Aviso en la barra lateral, solo cuando hace falta hacer algo.
pub fn sidebar_note(ws: &mut Workspace, ui: &mut Ui) {
    let text = match ws.cloud.state {
        _ if ws.cloud.link.is_none() => return,
        State::Password => "Nube: falta la contraseña",
        State::Unlinked => "Nube: PC desenlazado",
        State::Failed(_) => "Nube: no se sincroniza",
        _ => return,
    };
    let r = ui.add(egui::Label::new(RichText::new(text).font(theme::mono(10.5)).color(p().critical)).sense(egui::Sense::click()));
    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Abrir Ajustes").clicked() {
        ws.view = View::Ajustes;
    }
}

// ---------- diálogos ----------

/// Código QR sobre blanco: los lectores no siempre leen los invertidos.
fn qr(ui: &mut Ui, text: &str, side: f32) {
    let Ok(code) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return };
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), egui::Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, format!("Código QR de {text}")));
    let n = code.size();
    let px = side / (n + 8) as f32;
    ui.painter().rect_filled(rect, w::R2, egui::Color32::WHITE);
    for y in 0..n {
        for x in 0..n {
            if code.get_module(x, y) {
                let a = rect.min + vec2((x + 4) as f32 * px, (y + 4) as f32 * px);
                // Un pelo más grandes: sin rayas entre cuadros.
                ui.painter().rect_filled(egui::Rect::from_min_max(a, pos2(a.x + px + 0.3, a.y + px + 0.3)), egui::CornerRadius::ZERO, egui::Color32::BLACK);
            }
        }
    }
}

fn clock(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

fn day(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| util::date_label(&t.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())).unwrap_or_default()
}

/// Devuelve false cuando hay que cerrarlo.
fn close_row(ui: &mut Ui) -> bool {
    ui.add_space(14.0);
    let right = egui::Layout::right_to_left(egui::Align::Center);
    !ui.horizontal(|ui| ui.with_layout(right, |ui| w::button(ui, None, "Cerrar", Kind::Secondary).on_hover_text("Esc").clicked()).inner).inner
}

pub fn code_body(ws: &mut Workspace, ui: &mut Ui, d: &mut CodeDialog) -> bool {
    let pal = p();
    if let Some(r) = poll(&mut d.rx) {
        match r.unwrap_or_else(|| Err(lost())) {
            Ok(c) => d.code = Some(c),
            Err(e) => d.error = e.to_string(),
        }
    }
    let url = ws.cloud.link.as_ref().map(|l| l.url.clone()).unwrap_or_default();
    ui.label(RichText::new("Enlazar otro aparato").font(theme::wide(17.0)).color(pal.ink));
    ui.add_space(8.0);
    ui.horizontal_top(|ui| {
        qr(ui, &url, 172.0);
        ui.add_space(12.0);
        ui.vertical(|ui| {
            let step = |ui: &mut Ui, n: &str, text: &str| {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(n).font(theme::mono_bold(14.0)).color(pal.signal));
                    ui.add(egui::Label::new(RichText::new(text).color(pal.ink)).wrap());
                });
                ui.add_space(6.0);
            };
            step(ui, "1", "En el iPhone, abre con la cámara este código QR. Se abre en Safari.");
            step(ui, "2", "Toca Compartir y «Añadir a pantalla de inicio». Abre FinanZillo desde su icono.");
            step(ui, "3", "Toca «Traer mis datos del PC» y escribe el código de aquí abajo y tu contraseña.");
            ui.label(RichText::new(&url).font(theme::mono(11.0)).color(pal.muted));
        });
    });
    ui.add_space(14.0);
    ui.vertical_centered(|ui| match &d.code {
        Some((c, until)) => {
            let (a, b) = c.split_at(c.len() / 2);
            ui.add(egui::Label::new(RichText::new(format!("{a} {b}")).font(theme::display(34.0)).color(pal.ink)).selectable(true));
            ui.label(RichText::new(format!("Sirve una sola vez, hasta las {}.", clock(*until))).color(pal.muted));
        }
        None if d.error.is_empty() => {
            ui.spinner();
        }
        None => {
            ui.label(RichText::new(&d.error).color(pal.critical));
        }
    });
    close_row(ui)
}

pub fn devices_body(ws: &mut Workspace, ui: &mut Ui, d: &mut DevicesDialog) -> bool {
    let pal = p();
    if let Some(r) = poll(&mut d.rx) {
        match r.unwrap_or_else(|| Err(lost())) {
            Ok(l) => d.list = Some(l),
            Err(e) => d.error = e.to_string(),
        }
    }
    ui.label(RichText::new("Aparatos enlazados").font(theme::wide(17.0)).color(pal.ink));
    ui.add_space(6.0);
    for a in d.list.iter().flatten() {
        ui.push_id(a.id, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(if a.nombre == "PC" { ic::DESKTOP } else { ic::DEVICE_MOBILE }).font(theme::icon(18.0)).color(pal.ink2));
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("{}{}", a.nombre, if a.yo { " (este)" } else { "" })).color(pal.ink));
                    ui.label(RichText::new(format!("Enlazado el {} · visto el {}", day(a.alta), day(a.visto))).font(theme::ui_font(12.0)).color(pal.muted));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if w::button(ui, None, "Quitar", Kind::Ghost).clicked() {
                        ws.modal = Modal::Confirm {
                            title: format!("¿Quitar «{}»?", a.nombre),
                            body: if a.yo { "Este PC deja de sincronizarse. Los datos se quedan como están." } else { "Dejará de sincronizarse. Lo que ya tiene guardado allí no se borra." }.into(),
                            button: "Quitar".into(),
                            action: if a.yo { Confirm::CloudUnlink } else { Confirm::CloudRemove(a.id) },
                        };
                    }
                });
            });
        });
        w::hline(ui);
    }
    if d.rx.is_some() {
        ui.spinner();
    }
    if !d.error.is_empty() {
        ui.label(RichText::new(&d.error).color(pal.critical));
    }
    ui.add_space(12.0);
    if d.list.is_some() && w::button(ui, Some(ic::TRASH), "Vaciar la nube…", Kind::Danger).clicked() {
        ws.modal = Modal::Confirm {
            title: "¿Vaciar la nube?".into(),
            body: "Se borra el archivo cifrado de la nube y todos los aparatos dejan de sincronizarse. Cada uno conserva sus datos.".into(),
            button: "Vaciar".into(),
            action: Confirm::CloudWipe,
        };
    }
    close_row(ui)
}
