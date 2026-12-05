//! Fenêtre style explorateur : dossiers à gauche, fichiers au centre, options de sortie à droite.

use crate::config::Config;
use crate::convert::{self, ConvertOptions, OutputKind, PageSize, Theme};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::SystemTime;

const ACCENT: Color32 = Color32::from_rgb(0, 103, 192);
/// Épaisseur des poignées de redimensionnement.
const GRIP: f32 = 8.0;
const LEFT_MIN: f32 = 140.0;
const RIGHT_W: f32 = 300.0;

/// Dessine une poignée : bande grise avec trois points, bleue au survol ; curseur adapté.
/// `vertical` = bande verticale (on la tire à gauche / à droite).
fn paint_grip(ui: &egui::Ui, rect: egui::Rect, resp: &egui::Response, vertical: bool) {
    let active = resp.hovered() || resp.dragged();
    let fill = if resp.dragged() {
        Color32::from_rgb(170, 205, 235)
    } else if active {
        Color32::from_rgb(204, 228, 247)
    } else {
        Color32::from_rgb(232, 234, 238)
    };
    let p = ui.painter();
    p.rect_filled(rect, 0.0, fill);
    let line = egui::Stroke::new(1.0_f32, Color32::from_gray(205));
    if vertical {
        p.vline(rect.left() + 0.5, rect.y_range(), line);
        p.vline(rect.right() - 0.5, rect.y_range(), line);
    } else {
        p.hline(rect.x_range(), rect.top() + 0.5, line);
        p.hline(rect.x_range(), rect.bottom() - 0.5, line);
    }
    let dot = if active { ACCENT } else { Color32::from_gray(130) };
    let c = rect.center();
    for k in -2..=2 {
        let off = k as f32 * 6.0;
        let at = if vertical { egui::pos2(c.x, c.y + off) } else { egui::pos2(c.x + off, c.y) };
        p.circle_filled(at, 1.6, dot);
    }
    if active {
        ui.ctx().set_cursor_icon(if vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
    }
}

struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: u64,
    modified: Option<SystemTime>,
}

#[derive(Clone, Copy, PartialEq)]
enum LogLevel {
    Info,
    Ok,
    Error,
}

enum Msg {
    Log(LogLevel, String),
    Progress(usize, usize),
    Finished { outputs: Vec<(PathBuf, Vec<PathBuf>)>, errors: usize },
}

pub struct App {
    cfg: Config,
    dir: PathBuf,
    path_edit: String,
    entries: Vec<Entry>,
    list_error: Option<String>,
    checked: BTreeSet<PathBuf>,
    highlighted: Option<PathBuf>,
    preview: String,
    browser: Option<PathBuf>,
    log: Vec<(LogLevel, String)>,
    rx: Option<Receiver<Msg>>,
    progress: (usize, usize),
    quick: Vec<(String, PathBuf)>,
    drives: Vec<PathBuf>,
    screenshot: Option<PathBuf>,
    frame: u32,
    screenshot_requested: bool,
    show_help: bool,
    show_about: bool,
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn quick_access() -> Vec<(String, PathBuf)> {
    let h = home();
    let mut v = Vec::new();
    let mut add = |label: &str, names: &[&str]| {
        for n in names {
            let p = h.join(n);
            if p.is_dir() {
                v.push((label.to_string(), p));
                return;
            }
        }
    };
    add("Bureau", &["Desktop", "OneDrive/Desktop", "Bureau", "OneDrive/Bureau"]);
    add("Documents", &["Documents", "OneDrive/Documents"]);
    add("Téléchargements", &["Downloads", "Téléchargements"]);
    v.push(("Dossier personnel".to_string(), h));
    v
}

fn drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        (b'C'..=b'Z')
            .map(|c| PathBuf::from(format!("{}:\\", c as char)))
            .filter(|p| p.exists())
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}

fn human_size(n: u64) -> String {
    if n < 1024 {
        format!("{n} o")
    } else if n < 1024 * 1024 {
        format!("{} Ko", n.div_ceil(1024))
    } else {
        format!("{:.1} Mo", n as f64 / 1024.0 / 1024.0)
    }
}

fn fmt_date(t: Option<SystemTime>) -> String {
    t.map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default()
}

fn display_dir(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>, screenshot: Option<PathBuf>) -> Self {
        install_fonts(&cc.egui_ctx);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::light();
        style.visuals.selection.bg_fill = Color32::from_rgb(204, 228, 247);
        style.visuals.selection.stroke.color = Color32::from_rgb(0, 60, 120);
        style.visuals.panel_fill = Color32::from_rgb(249, 249, 251);
        style.spacing.item_spacing = Vec2::new(8.0, 5.0);
        style.spacing.button_padding = Vec2::new(8.0, 4.0);
        for (ts, size) in [
            (egui::TextStyle::Body, 13.0),
            (egui::TextStyle::Button, 13.0),
            (egui::TextStyle::Monospace, 13.0),
            (egui::TextStyle::Small, 11.0),
        ] {
            if let Some(f) = style.text_styles.get_mut(&ts) {
                f.size = size;
            }
        }
        cc.egui_ctx.set_style(style);

        let cfg = Config::load();
        let mut start = cfg
            .last_dir
            .clone()
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| quick_access().into_iter().find(|(l, _)| l == "Documents").map(|(_, p)| p).unwrap_or_else(home));

        let mut checked = BTreeSet::new();
        let mut highlighted = None;
        for f in files {
            let f = convert::absolute(&f);
            if f.is_dir() {
                start = f;
            } else if f.is_file() {
                if let Some(parent) = f.parent() {
                    start = parent.to_path_buf();
                }
                highlighted = Some(f.clone());
                checked.insert(f);
            }
        }

        let browser = convert::find_browser();
        let mut log = vec![(LogLevel::Info, "Prêt. Cochez des fichiers Markdown puis cliquez sur « Convertir ».".to_string())];
        match &browser {
            Some(b) => log.push((LogLevel::Info, format!("Moteur PDF : {}", convert::browser_name(b)))),
            None => log.push((
                LogLevel::Error,
                "Aucun moteur PDF trouvé : installez Microsoft Edge ou Google Chrome pour la sortie PDF.".to_string(),
            )),
        }

        if crate::fonts::verdana().found() {
            log.push((LogLevel::Info, "Police : Verdana".to_string()));
        } else {
            log.push((LogLevel::Info, "Police : DejaVu Sans (intégrée, Verdana n'est pas installée)".to_string()));
        }
        let mut app = Self {
            cfg,
            dir: PathBuf::new(),
            path_edit: String::new(),
            entries: Vec::new(),
            list_error: None,
            checked,
            highlighted: None,
            preview: String::new(),
            browser,
            log,
            rx: None,
            progress: (0, 0),
            quick: quick_access(),
            drives: drives(),
            screenshot,
            frame: 0,
            screenshot_requested: false,
            show_help: false,
            show_about: false,
        };
        app.navigate(start);
        if let Some(h) = highlighted {
            app.select(h);
        } else if let Some(first) = app.entries.iter().find(|e| !e.is_dir).map(|e| e.path.clone()) {
            app.select(first);
        }
        app
    }

    fn navigate(&mut self, dir: PathBuf) {
        let dir = convert::absolute(&dir);
        self.path_edit = display_dir(&dir);
        self.dir = dir;
        self.refresh();
        self.cfg.last_dir = Some(PathBuf::from(display_dir(&self.dir)));
    }

    fn refresh(&mut self) {
        self.entries.clear();
        self.list_error = None;
        match std::fs::read_dir(&self.dir) {
            Ok(rd) => {
                for e in rd.flatten() {
                    let path = e.path();
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') || name.starts_with('$') {
                        continue;
                    }
                    let Ok(meta) = e.metadata() else { continue };
                    let is_dir = meta.is_dir();
                    if !is_dir && self.cfg.only_markdown && !convert::is_markdown(&path) {
                        continue;
                    }
                    self.entries.push(Entry { name, path, is_dir, size: meta.len(), modified: meta.modified().ok() });
                }
                self.entries.sort_by(|a, b| {
                    b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
            }
            Err(e) => self.list_error = Some(format!("Impossible de lire ce dossier : {e}")),
        }
    }

    fn select(&mut self, file: PathBuf) {
        self.preview = match std::fs::read(&file) {
            Ok(b) => {
                let max = 64 * 1024;
                let mut s = String::from_utf8_lossy(&b[..b.len().min(max)]).to_string();
                if b.len() > max {
                    s.push_str("\n\n[…]");
                }
                s
            }
            Err(e) => format!("(lecture impossible : {e})"),
        };
        self.highlighted = Some(file);
    }

    fn targets(&self) -> Vec<PathBuf> {
        if !self.checked.is_empty() {
            self.checked.iter().cloned().collect()
        } else {
            self.highlighted.iter().filter(|p| convert::is_markdown(p)).cloned().collect()
        }
    }

    fn options(&self) -> ConvertOptions {
        let mut o = self.cfg.options.clone();
        o.out_dir = if self.cfg.use_out_dir { self.cfg.out_dir_custom.clone() } else { None };
        o
    }

    fn busy(&self) -> bool {
        self.rx.is_some()
    }

    fn push_log(&mut self, level: LogLevel, msg: impl Into<String>) {
        self.log.push((level, msg.into()));
        if self.log.len() > 500 {
            self.log.drain(..100);
        }
    }

    fn start_convert(&mut self, ctx: &egui::Context) {
        let files = self.targets();
        if files.is_empty() {
            self.push_log(LogLevel::Error, "Aucun fichier sélectionné.");
            return;
        }
        let opts = self.options();
        if opts.output.wants_pdf() && self.browser.is_none() {
            self.push_log(LogLevel::Error, "Sortie PDF impossible : aucun moteur PDF (Edge ou Chrome) n'a été trouvé.");
            return;
        }
        self.cfg.save();
        let browser = self.browser.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.progress = (0, files.len());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let total = files.len();
            let mut outputs = Vec::new();
            let mut errors = 0;
            for (i, f) in files.iter().enumerate() {
                let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let _ = tx.send(Msg::Log(LogLevel::Info, format!("[{}/{}] {name} …", i + 1, total)));
                ctx.request_repaint();
                match convert::convert_file(f, &opts, browser.as_deref()) {
                    Ok(outs) => {
                        for o in &outs {
                            let _ = tx.send(Msg::Log(LogLevel::Ok, format!("    ✔ {}", display_dir(o))));
                        }
                        outputs.push((f.clone(), outs));
                    }
                    Err(e) => {
                        errors += 1;
                        let _ = tx.send(Msg::Log(LogLevel::Error, format!("    ✖ {name} : {e}")));
                    }
                }
                let _ = tx.send(Msg::Progress(i + 1, total));
                ctx.request_repaint();
            }
            let _ = tx.send(Msg::Finished { outputs, errors });
            ctx.request_repaint();
        });
    }

    fn print_targets(&mut self) {
        let files = self.targets();
        if files.is_empty() {
            self.push_log(LogLevel::Error, "Aucun fichier sélectionné pour l'impression.");
            return;
        }
        let o = self.options();
        for f in files {
            match convert::print_markdown(&f, &o) {
                Ok(()) => self.push_log(LogLevel::Info, format!("Impression : {} (boîte d'impression du navigateur)", f.display())),
                Err(e) => self.push_log(LogLevel::Error, format!("Impression impossible : {e}")),
            }
        }
    }

    fn preview_targets(&mut self) {
        let files = self.targets();
        if files.is_empty() {
            self.push_log(LogLevel::Error, "Aucun fichier sélectionné pour l'aperçu.");
            return;
        }
        let o = self.options();
        for f in files.into_iter().take(5) {
            if let Err(e) = convert::preview_markdown(&f, &o) {
                self.push_log(LogLevel::Error, format!("Aperçu impossible : {e}"));
            }
        }
    }

    fn poll_worker(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut msgs = Vec::new();
        while let Ok(m) = rx.try_recv() {
            msgs.push(m);
        }
        for m in msgs {
            match m {
                Msg::Log(l, s) => self.push_log(l, s),
                Msg::Progress(a, b) => self.progress = (a, b),
                Msg::Finished { outputs, errors } => {
                    self.rx = None;
                    let ok = outputs.len();
                    self.push_log(
                        if errors == 0 { LogLevel::Ok } else { LogLevel::Error },
                        format!("Terminé : {ok} fichier(s) converti(s), {errors} erreur(s)."),
                    );
                    if self.cfg.open_after && ok > 0 {
                        if ok > 3 {
                            if let Some(dir) = outputs[0].1.first().and_then(|p| p.parent()) {
                                let _ = convert::open_path(dir);
                            }
                        } else {
                            for (_, outs) in &outputs {
                                let pick = outs
                                    .iter()
                                    .find(|p| p.extension().is_some_and(|e| e == "pdf"))
                                    .or(outs.first());
                                if let Some(p) = pick {
                                    if let Err(e) = convert::open_path(p) {
                                        self.push_log(LogLevel::Error, e);
                                    }
                                }
                            }
                        }
                    }
                    self.refresh();
                }
            }
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped {
            if p.is_dir() {
                self.navigate(p);
            } else if convert::is_markdown(&p) {
                self.checked.insert(p.clone());
                self.select(p);
            } else {
                self.push_log(LogLevel::Error, format!("Pas un fichier Markdown : {}", p.display()));
            }
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frame += 1;
        ctx.request_repaint();
        if self.frame >= 120 && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            if let Err(e) = save_png(&path, &img) {
                eprintln!("capture : {e}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.frame > 900 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // ------------------------------------------------------------ dessin

    fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Fichier", |ui| {
                    if ui.button("Ouvrir un dossier…").clicked() {
                        ui.close_menu();
                        if let Some(d) = rfd::FileDialog::new().set_directory(&self.dir).pick_folder() {
                            self.navigate(d);
                        }
                    }
                    if ui.button("Ajouter des fichiers…").clicked() {
                        ui.close_menu();
                        self.add_files_dialog();
                    }
                    ui.separator();
                    if ui.button("Quitter").clicked() {
                        ui.close_menu();
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Sélection", |ui| {
                    if ui.button("Tout cocher dans ce dossier").clicked() {
                        ui.close_menu();
                        self.check_all(true);
                    }
                    if ui.button("Tout décocher").clicked() {
                        ui.close_menu();
                        self.checked.clear();
                    }
                });
                ui.menu_button("Aide", |ui| {
                    if ui.button("Utilisation en console…").clicked() {
                        ui.close_menu();
                        self.show_help = true;
                    }
                    if ui.button("À propos").clicked() {
                        ui.close_menu();
                        self.show_about = true;
                    }
                });
            });
        });
    }

    fn add_files_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .set_directory(&self.dir)
            .add_filter("Markdown", &["md", "markdown", "mdown", "mkd"])
            .add_filter("Tous les fichiers", &["*"])
            .pick_files()
        {
            let n = files.len();
            for f in files {
                self.checked.insert(convert::absolute(&f));
            }
            self.push_log(LogLevel::Info, format!("{n} fichier(s) ajouté(s) à la sélection."));
        }
    }

    fn check_all(&mut self, on: bool) {
        for e in self.entries.iter().filter(|e| !e.is_dir && convert::is_markdown(&e.path)) {
            if on {
                self.checked.insert(e.path.clone());
            } else {
                self.checked.remove(&e.path);
            }
        }
    }

    fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let parent = self.dir.parent().map(Path::to_path_buf);
                if ui.add_enabled(parent.is_some(), egui::Button::new("⬆")).on_hover_text("Dossier parent").clicked() {
                    if let Some(p) = parent {
                        self.navigate(p);
                    }
                }
                if ui.button("⟳").on_hover_text("Actualiser").clicked() {
                    self.refresh();
                }
                let w = ui.available_width() - 200.0;
                let resp = ui.add(egui::TextEdit::singleline(&mut self.path_edit).desired_width(w.max(150.0)));
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let p = PathBuf::from(self.path_edit.trim());
                    if p.is_dir() {
                        self.navigate(p);
                    } else {
                        self.push_log(LogLevel::Error, format!("Dossier introuvable : {}", self.path_edit));
                        self.path_edit = display_dir(&self.dir);
                    }
                }
                if ui.button("📂 Parcourir…").clicked() {
                    if let Some(d) = rfd::FileDialog::new().set_directory(&self.dir).pick_folder() {
                        self.navigate(d);
                    }
                }
            });
            ui.add_space(4.0);
        });
    }

    fn left_panel(&mut self, ctx: &egui::Context) {
        // Largeur pilotée par la poignée : au moins 140, et toujours de la place pour la liste.
        let max_w = (ctx.screen_rect().width() - RIGHT_W - 320.0).max(LEFT_MIN);
        self.cfg.left_width = self.cfg.left_width.clamp(LEFT_MIN, max_w);
        egui::SidePanel::left("folders")
            .resizable(false)
            .exact_width(self.cfg.left_width)
            .show_separator_line(false)
            .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("Accès rapide").font(bold_font(13.0)).color(Color32::from_gray(90)));
                let mut go = None;
                for (label, p) in &self.quick {
                    let sel = *p == self.dir;
                    if ui.selectable_label(sel, format!("⭐ {label}")).on_hover_text(display_dir(p)).clicked() {
                        go = Some(p.clone());
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Lecteurs").font(bold_font(13.0)).color(Color32::from_gray(90)));
                for d in &self.drives {
                    let sel = *d == self.dir;
                    if ui.selectable_label(sel, format!("🖴 {}", display_dir(d))).clicked() {
                        go = Some(d.clone());
                    }
                }
                ui.add_space(8.0);
                let name = self
                    .dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| display_dir(&self.dir));
                ui.label(RichText::new(format!("Dans « {name} »")).font(bold_font(13.0)).color(Color32::from_gray(90)));
                let mut any = false;
                for e in self.entries.iter().filter(|e| e.is_dir) {
                    any = true;
                    if ui.selectable_label(false, format!("📁 {}", e.name)).clicked() {
                        go = Some(e.path.clone());
                    }
                }
                if !any {
                    ui.label(RichText::new("(aucun sous-dossier)").weak().italics());
                }
                if let Some(p) = go {
                    self.navigate(p);
                }
            });
        });

        // Poignée verticale entre les dossiers et la liste des fichiers.
        egui::SidePanel::left("folders_grip")
            .resizable(false)
            .exact_width(GRIP)
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let resp = ui.interact(rect, ui.id().with("grip"), egui::Sense::click_and_drag());
                if resp.dragged() {
                    self.cfg.left_width = (self.cfg.left_width + resp.drag_delta().x).clamp(LEFT_MIN, max_w);
                }
                if resp.double_clicked() {
                    self.cfg.left_width = 200.0;
                }
                paint_grip(ui, rect, &resp, true);
                resp.on_hover_text("Glisser pour élargir ou réduire le panneau des dossiers (double-clic : taille normale)");
            });
    }

    fn right_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("options").resizable(false).exact_width(RIGHT_W).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("Type de sortie").font(bold_font(13.0)).size(15.0));
                let o = &mut self.cfg.options;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut o.output, OutputKind::Html, "HTML");
                    ui.radio_value(&mut o.output, OutputKind::Pdf, "PDF");
                    ui.radio_value(&mut o.output, OutputKind::Both, "HTML + PDF");
                });
                ui.add_space(6.0);
                ui.separator();

                ui.label(RichText::new("Mise en forme").font(bold_font(13.0)));
                egui::Grid::new("fmt").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("Style :");
                    egui::ComboBox::from_id_salt("theme").selected_text(o.theme.label()).width(160.0).show_ui(ui, |ui| {
                        for t in Theme::ALL {
                            ui.selectable_value(&mut o.theme, t, t.label());
                        }
                    });
                    ui.end_row();
                    ui.label("CSS perso :");
                    ui.horizontal(|ui| {
                        let txt = o
                            .custom_css
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "aucun".into());
                        ui.label(RichText::new(txt).weak());
                        if ui.small_button("…").on_hover_text("Choisir une feuille de style").clicked() {
                            if let Some(f) = rfd::FileDialog::new().add_filter("CSS", &["css"]).pick_file() {
                                o.custom_css = Some(f);
                            }
                        }
                        if o.custom_css.is_some() && ui.small_button("✖").on_hover_text("Retirer").clicked() {
                            o.custom_css = None;
                        }
                    });
                    ui.end_row();
                });
                ui.checkbox(&mut o.toc, "Table des matières");
                ui.add_enabled_ui(o.output.wants_html(), |ui| {
                    ui.checkbox(&mut o.embed_fonts, "Intégrer les polices (HTML)").on_hover_text(
                        "Ajoute au fichier HTML les polices de repli DejaVu (~120 Ko), utilisées quand                          Verdana manque (Linux, Mac, téléphone). Décochée : HTML léger, polices du système.                          Le PDF n'est pas concerné.",
                    );
                });
                ui.add_space(4.0);
                ui.separator();

                ui.add_enabled_ui(o.output.wants_pdf(), |ui| {
                    ui.label(RichText::new("Page (PDF et impression)").font(bold_font(13.0)));
                    egui::Grid::new("page").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label("Format :");
                        egui::ComboBox::from_id_salt("pagesize").selected_text(o.page.label()).width(100.0).show_ui(ui, |ui| {
                            for p in PageSize::ALL {
                                ui.selectable_value(&mut o.page, p, p.label());
                            }
                        });
                        ui.end_row();
                        ui.label("Orientation :");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut o.landscape, false, "Portrait");
                            ui.radio_value(&mut o.landscape, true, "Paysage");
                        });
                        ui.end_row();
                        ui.label("Haut / bas :");
                        ui.add(egui::Slider::new(&mut o.margin_v_mm, 0..=40).suffix(" mm"))
                            .on_hover_text("Marges en haut et en bas de chaque page");
                        ui.end_row();
                        ui.label("Gauche / droite :");
                        ui.add(egui::Slider::new(&mut o.margin_h_mm, 0..=40).suffix(" mm"))
                            .on_hover_text("Marges à gauche et à droite de chaque page");
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut o.page_numbers, "Numéros de page (PDF)")
                            .on_hover_text("« 3 / 12 » centré en bas de chaque page du PDF");
                        ui.end_row();
                    });
                });
                ui.add_space(4.0);
                ui.separator();

                ui.label(RichText::new("Enregistrer dans").font(bold_font(13.0)));
                ui.radio_value(&mut self.cfg.use_out_dir, false, "Le dossier de chaque fichier");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.cfg.use_out_dir, true, "Un autre dossier");
                    if ui.small_button("…").clicked() {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            self.cfg.out_dir_custom = Some(d);
                            self.cfg.use_out_dir = true;
                        }
                    }
                });
                if self.cfg.use_out_dir {
                    let t = self.cfg.out_dir_custom.as_ref().map(|p| display_dir(p)).unwrap_or_else(|| "(à choisir)".into());
                    ui.label(RichText::new(t).small().color(ACCENT));
                }
                ui.checkbox(&mut self.cfg.open_after, "Ouvrir le résultat après conversion");
                ui.add_space(6.0);
                ui.separator();

                let targets = self.targets();
                let n = targets.len();
                let busy = self.busy();
                let out_ok = !self.cfg.use_out_dir || self.cfg.out_dir_custom.is_some();
                ui.add_space(4.0);
                let label = match n {
                    0 => "Convertir".to_string(),
                    1 => "Convertir 1 fichier".to_string(),
                    n => format!("Convertir {n} fichiers"),
                };
                let btn = egui::Button::new(RichText::new(format!("▶  {label}")).color(Color32::WHITE).font(bold_font(13.0)).size(15.0))
                    .fill(ACCENT)
                    .min_size(Vec2::new(ui.available_width(), 34.0));
                if ui.add_enabled(n > 0 && !busy && out_ok, btn).clicked() {
                    self.start_convert(ui.ctx());
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 8.0) / 2.0;
                    if ui
                        .add_enabled(n > 0, egui::Button::new("👁 Aperçu").min_size(Vec2::new(w, 28.0)))
                        .on_hover_text("Ouvre le rendu dans le navigateur")
                        .clicked()
                    {
                        self.preview_targets();
                    }
                    if ui
                        .add_enabled(n > 0, egui::Button::new("🖶 Imprimer…").min_size(Vec2::new(w, 28.0)))
                        .on_hover_text("Ouvre la boîte d'impression (choix de l'imprimante ou « Enregistrer en PDF »)")
                        .clicked()
                    {
                        self.print_targets();
                    }
                });
                if busy {
                    let (a, b) = self.progress;
                    ui.add(egui::ProgressBar::new(if b > 0 { a as f32 / b as f32 } else { 0.0 }).text(format!("{a} / {b}")).animate(true));
                }

                ui.add_space(8.0);
                let title = if self.checked.is_empty() {
                    "Sélection (fichier en surbrillance)".to_string()
                } else {
                    format!("Sélection ({} cochés)", self.checked.len())
                };
                egui::CollapsingHeader::new(title).default_open(true).show(ui, |ui| {
                    if targets.is_empty() {
                        ui.label(RichText::new("Cochez des fichiers dans la liste.").weak().italics());
                    }
                    let mut remove = None;
                    for t in targets.iter().take(30) {
                        ui.horizontal(|ui| {
                            if !self.checked.is_empty() && ui.small_button("✖").on_hover_text("Retirer").clicked() {
                                remove = Some(t.clone());
                            }
                            let name = t.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            ui.label(RichText::new(name).small()).on_hover_text(display_dir(t));
                        });
                    }
                    if targets.len() > 30 {
                        ui.label(RichText::new(format!("… et {} autres", targets.len() - 30)).small().weak());
                    }
                    if let Some(r) = remove {
                        self.checked.remove(&r);
                    }
                });
            });
        });
    }

    fn bottom_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("log").resizable(true).default_height(120.0).min_height(60.0).show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Journal").font(bold_font(13.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Effacer").clicked() {
                        self.log.clear();
                    }
                });
            });
            egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                for (lvl, line) in &self.log {
                    let color = match lvl {
                        LogLevel::Info => Color32::from_gray(60),
                        LogLevel::Ok => Color32::from_rgb(16, 124, 16),
                        LogLevel::Error => Color32::from_rgb(196, 43, 28),
                    };
                    ui.label(RichText::new(line).monospace().color(color));
                }
            });
        });
    }

    fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                let n_md = self.entries.iter().filter(|e| !e.is_dir).count();
                ui.label(RichText::new(format!("{n_md} fichier(s)")).font(bold_font(13.0)));
                ui.separator();
                if ui.small_button("Tout cocher").clicked() {
                    self.check_all(true);
                }
                if ui.small_button("Tout décocher").clicked() {
                    self.checked.clear();
                }
                ui.separator();
                if ui.checkbox(&mut self.cfg.only_markdown, "Seulement Markdown").changed() {
                    self.refresh();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("➕ Ajouter…").on_hover_text("Ajouter des fichiers Markdown à la sélection").clicked() {
                        self.add_files_dialog();
                    }
                });
            });
            ui.add_space(2.0);

            // Hauteur partagée entre la liste et l'aperçu (en-tête, poignée et titre d'aperçu déduits).
            let usable = (ui.available_height() - 24.0 - GRIP - 26.0 - 24.0).max(140.0);
            self.cfg.list_frac = self.cfg.list_frac.clamp(0.1, 0.9);
            let list_h = (usable * self.cfg.list_frac).clamp(50.0, (usable - 60.0).max(50.0));
            let row_h = 22.0;
            let width = ui.available_width();
            let (w_check, w_size, w_date) = (26.0, 80.0, 130.0);
            let w_name = (width - w_check - w_size - w_date - 24.0).max(120.0);

            // En-tête de colonnes
            egui::Frame::new().fill(Color32::from_rgb(240, 241, 244)).inner_margin(egui::Margin::symmetric(4, 3)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([w_check, 16.0], egui::Label::new(""));
                    ui.allocate_ui_with_layout(Vec2::new(w_name, 16.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_width(w_name);
                        ui.label(RichText::new("Nom").font(bold_font(13.0)));
                    });
                    ui.add_sized([w_size, 16.0], egui::Label::new(RichText::new("Taille").font(bold_font(13.0))));
                    ui.add_sized([w_date, 16.0], egui::Label::new(RichText::new("Modifié le").font(bold_font(13.0))));
                });
            });

            let mut nav = None;
            let mut sel = None;
            let mut toggle: Option<(PathBuf, bool)> = None;
            egui::ScrollArea::vertical().id_salt("files").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                if let Some(err) = &self.list_error {
                    ui.colored_label(Color32::from_rgb(196, 43, 28), err);
                }
                if self.entries.is_empty() && self.list_error.is_none() {
                    ui.add_space(12.0);
                    ui.label(RichText::new("Aucun fichier Markdown dans ce dossier.").weak().italics());
                }
                for (i, e) in self.entries.iter().enumerate() {
                    let is_sel = self.highlighted.as_ref() == Some(&e.path);
                    let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), egui::Sense::click());
                    let bg = if is_sel {
                        Color32::from_rgb(204, 228, 247)
                    } else if i % 2 == 1 {
                        Color32::from_rgb(245, 246, 248)
                    } else {
                        Color32::WHITE
                    };
                    ui.painter().rect_filled(rect, 0.0, bg);
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(4.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    let ui = &mut child;
                    if e.is_dir {
                        ui.add_sized([w_check, row_h], egui::Label::new(""));
                    } else {
                        let mut c = self.checked.contains(&e.path);
                        let resp = ui.add_sized([w_check, row_h], egui::Checkbox::without_text(&mut c));
                        if resp.changed() {
                            toggle = Some((e.path.clone(), c));
                        }
                    }
                    let icon = if e.is_dir { "📁" } else if convert::is_markdown(&e.path) { "📝" } else { "🗋" };
                    ui.allocate_ui_with_layout(Vec2::new(w_name, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(w_name);
                            ui.add(egui::Label::new(format!("{icon} {}", e.name)).truncate().selectable(false))
                        });
                    let r = row;
                    if r.double_clicked() {
                        if e.is_dir {
                            nav = Some(e.path.clone());
                        } else {
                            toggle = Some((e.path.clone(), !self.checked.contains(&e.path)));
                        }
                    } else if r.clicked() && !e.is_dir {
                        sel = Some(e.path.clone());
                    }
                    let size = if e.is_dir { "Dossier".to_string() } else { human_size(e.size) };
                    ui.add_sized([w_size, row_h], egui::Label::new(RichText::new(size).color(Color32::from_gray(100))));
                    ui.add_sized([w_date, row_h], egui::Label::new(RichText::new(fmt_date(e.modified)).color(Color32::from_gray(100))));
                }
            });
            if let Some((p, on)) = toggle {
                if on {
                    self.checked.insert(p);
                } else {
                    self.checked.remove(&p);
                }
            }
            if let Some(p) = sel {
                self.select(p);
            }
            if let Some(p) = nav {
                self.navigate(p);
            }

            // Poignée horizontale : monter ou descendre l'aperçu.
            ui.add_space(2.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), GRIP), egui::Sense::click_and_drag());
            if resp.dragged() {
                self.cfg.list_frac = (self.cfg.list_frac + resp.drag_delta().y / usable).clamp(0.1, 0.9);
            }
            if resp.double_clicked() {
                self.cfg.list_frac = 0.55;
            }
            paint_grip(ui, rect, &resp, false);
            resp.on_hover_text("Glisser pour monter ou descendre l'aperçu (double-clic : taille normale)");
            ui.add_space(2.0);
            let title = self
                .highlighted
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| format!("Aperçu : {}", n.to_string_lossy()))
                .unwrap_or_else(|| "Aperçu".into());
            ui.label(RichText::new(title).font(bold_font(13.0)));
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(egui::Stroke::new(1.0_f32, Color32::from_gray(215)))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("preview").auto_shrink([false, false]).show(ui, |ui| {
                        if self.preview.is_empty() {
                            ui.label(RichText::new("Cliquez sur un fichier pour voir son contenu.").weak().italics());
                        } else {
                            draw_preview(ui, &self.preview);
                        }
                    });
                });
        });
    }

    fn windows(&mut self, ctx: &egui::Context) {
        let mut open = self.show_help;
        egui::Window::new("Utilisation en console").open(&mut open).default_width(560.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                ui.label(RichText::new(crate::cli::HELP).monospace());
            });
        });
        self.show_help = open;
        let mut open = self.show_about;
        egui::Window::new("À propos").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.heading("md2print");
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
            ui.label("Convertit des fichiers Markdown en HTML et en PDF, en fenêtre ou en console.");
            ui.label(RichText::new(crate::COPYRIGHT).strong());
            ui.label(match &self.browser {
                Some(b) => format!("Moteur PDF : {}", convert::browser_name(b)),
                None => "Moteur PDF : introuvable (Edge ou Chrome requis)".into(),
            });
        });
        self.show_about = open;
    }
}

/// Aperçu simplifié du Markdown : titres, listes, citations et blocs de code.
fn draw_preview(ui: &mut egui::Ui, text: &str) {
    let mut in_code = false;
    for line in text.lines().take(1500) {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            ui.label(RichText::new(line).monospace().background_color(Color32::from_rgb(243, 245, 247)));
            continue;
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            let size = [22.0, 19.0, 17.0, 15.5, 15.0, 14.5][hashes - 1];
            ui.add_space(if hashes <= 2 { 6.0 } else { 3.0 });
            ui.label(RichText::new(t[hashes..].trim()).font(bold_font(size)).color(Color32::from_gray(20)));
        } else if t == ">" || t.starts_with("> ") {
            // Citation : barre grise à gauche, texte mis en forme.
            let rest = t[1..].trim_start();
            ui.horizontal(|ui| {
                let h = ui.text_style_height(&egui::TextStyle::Body);
                let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, h), egui::Sense::hover());
                ui.painter().rect_filled(bar, 0.0, Color32::from_gray(205));
                ui.add_space(4.0);
                ui.label(inline_job(ui, rest));
            });
        } else if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("+ ")) {
            let indent = (line.len() - t.len()) as f32 * 4.0;
            ui.horizontal(|ui| {
                ui.add_space(indent + 6.0);
                let (mark, rest) = if let Some(r) = rest.strip_prefix("[x] ").or_else(|| rest.strip_prefix("[X] ")) {
                    ("☑", r)
                } else if let Some(r) = rest.strip_prefix("[ ] ") {
                    ("☐", r)
                } else {
                    ("•", rest)
                };
                ui.label(mark);
                ui.label(inline_job(ui, rest));
            });
        } else if t.is_empty() {
            ui.add_space(4.0);
        } else {
            ui.label(inline_job(ui, line));
        }
    }
}

/// Mise en forme simple des éléments en ligne : **gras**, *italique*, `code`, [lien](url).
fn inline_job(ui: &egui::Ui, text: &str) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let body = egui::TextStyle::Body.resolve(ui.style());
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let base = Color32::from_gray(40);
    let mut job = LayoutJob::default();
    let (mut bold, mut italic) = (false, false);
    let mut buf = String::new();
    let flush = |job: &mut LayoutJob, buf: &mut String, bold: bool, italic: bool| {
        if !buf.is_empty() {
            let fmt = TextFormat {
                font_id: if bold { bold_font(body.size) } else { body.clone() },
                color: if bold { Color32::from_gray(0) } else { base },
                italics: italic,
                ..Default::default()
            };
            job.append(buf, 0.0, fmt);
            buf.clear();
        }
    };
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&x| x == '`') {
                flush(&mut job, &mut buf, bold, italic);
                let code: String = chars[i + 1..i + 1 + end].iter().collect();
                job.append(&code, 0.0, TextFormat {
                    font_id: mono.clone(),
                    color: Color32::from_rgb(160, 40, 80),
                    background: Color32::from_rgb(240, 242, 245),
                    ..Default::default()
                });
                i += end + 2;
                continue;
            }
        }
        if (c == '*' || c == '_') && i + 1 < chars.len() && chars[i + 1] == c {
            flush(&mut job, &mut buf, bold, italic);
            bold = !bold;
            i += 2;
            continue;
        }
        if c == '*' || (c == '_' && (i == 0 || !chars[i - 1].is_alphanumeric())) || (c == '_' && italic) {
            flush(&mut job, &mut buf, bold, italic);
            italic = !italic;
            i += 1;
            continue;
        }
        if c == '[' {
            let rest: String = chars[i..].iter().collect();
            if let Some(close) = rest.find("](") {
                if let Some(end) = rest[close..].find(')') {
                    flush(&mut job, &mut buf, bold, italic);
                    let label = &rest[1..close];
                    job.append(label, 0.0, TextFormat {
                        font_id: body.clone(),
                        color: ACCENT,
                        underline: egui::Stroke::new(1.0_f32, ACCENT),
                        ..Default::default()
                    });
                    i += rest[..close + end + 1].chars().count();
                    continue;
                }
            }
        }
        buf.push(c);
        i += 1;
    }
    flush(&mut job, &mut buf, bold, italic);
    job.wrap.max_width = ui.available_width();
    job
}

const BOLD: &str = "verdana-bold";

/// Verdana et Consolas dans la fenêtre quand elles sont installées, sinon DejaVu Sans et
/// DejaVu Sans Mono intégrées au programme (même dessin que dans les PDF produits).
fn install_fonts(ctx: &egui::Context) {
    use crate::fonts::embedded;
    use egui::{FontData, FontDefinitions, FontFamily};
    use std::sync::Arc;
    let a = crate::fonts::verdana();
    let load = |p: &Option<PathBuf>, fallback: &'static [u8]| -> FontData {
        match p.as_deref().and_then(crate::fonts::read) {
            Some(data) => FontData::from_owned(data),
            None => FontData::from_static(fallback),
        }
    };
    let bold_path = a.bold.clone().or_else(|| a.regular.clone());
    let mut defs = FontDefinitions::default();
    for (key, data, family) in [
        ("texte", load(&a.regular, embedded::SANS_TTF), FontFamily::Proportional),
        ("code", load(&a.mono, embedded::MONO_TTF), FontFamily::Monospace),
        (BOLD, load(&bold_path, embedded::SANS_BOLD_TTF), FontFamily::Name(BOLD.into())),
    ] {
        defs.font_data.insert(key.to_owned(), Arc::new(data));
        defs.families.entry(family).or_default().insert(0, key.to_owned());
    }
    // Caractères absents (emoji, symboles rares) : polices d'origine d'egui.
    let rest = defs.families[&FontFamily::Proportional][1..].to_vec();
    defs.families.get_mut(&FontFamily::Name(BOLD.into())).unwrap().extend(rest);
    ctx.set_fonts(defs);
}

fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(BOLD.into()))
}

fn save_png(path: &Path, img: &egui::ColorImage) -> Result<(), String> {
    if let Some(d) = path.parent() {
        if !d.as_os_str().is_empty() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.size[0] as u32, img.size[1] as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    let data: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    w.write_image_data(&data).map_err(|e| e.to_string())
}

fn app_icon() -> egui::IconData {
    let s = 32usize;
    let mut rgba = vec![0u8; s * s * 4];
    for y in 0..s {
        for x in 0..s {
            let i = (y * s + x) * 4;
            let inside = (5..27).contains(&x) && (2..30).contains(&y) && !(x > 19 && y < 2 + (x - 19));
            if inside {
                let band = (12..22).contains(&y) && (9..23).contains(&x) && (y % 3 != 2);
                let c = if band { [255, 255, 255, 255] } else { [0, 103, 192, 255] };
                rgba[i..i + 4].copy_from_slice(&c);
            }
        }
    }
    egui::IconData { rgba, width: s as u32, height: s as u32 }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        self.handle_drops(ctx);
        self.menu_bar(ctx);
        self.toolbar(ctx);
        self.bottom_panel(ctx);
        self.left_panel(ctx);
        self.right_panel(ctx);
        self.central(ctx);
        self.windows(ctx);
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.handle_screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.screenshot.is_none() {
            self.cfg.save();
        }
    }
}

pub fn run(files: Vec<PathBuf>, screenshot: Option<PathBuf>) -> Result<(), String> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("md2print — Markdown vers HTML / PDF")
        .with_app_id("md2print")
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([860.0, 520.0])
        .with_drag_and_drop(true)
        .with_icon(app_icon());
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use eframe::egui_winit::winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        "md2print",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, files, screenshot)))),
    )
    .map_err(|e| e.to_string())
}
