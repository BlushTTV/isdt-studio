//! Die Oberflaeche.

use crate::lang::{Sprache, gespeichert, tr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

// Auf dem Rechner die Systemuhr, im Browser die Uhr der Seite.
// `std::time::Instant::now()` bricht auf wasm32-unknown-unknown mit
// "time not implemented on this platform" ab -- es gibt dort keine
// Uhr, die Rust von sich aus ansprechen koennte. web-time liefert
// dieselbe Schnittstelle ueber performance.now() und kommt ohnehin
// schon mit eframe mit.
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use eframe::egui::{self, Color32, RichText, Ui};
use egui_plot::{Legend, Line, Plot, PlotPoints};

use crate::config::{Accent, Config};
use crate::export::{self, RunReport};
use crate::model::Confidence;
use crate::device::slot_accepts;
use crate::sampler::{Command, Phase, Sampler, MAX_SWEEP, MIN_SWEEP};

const SLOT_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x4a, 0xa8, 0xff),
    Color32::from_rgb(0x3d, 0xdc, 0x84),
    Color32::from_rgb(0xff, 0xb0, 0x20),
    Color32::from_rgb(0xff, 0x5c, 0x5c),
    Color32::from_rgb(0xc0, 0x84, 0xfc),
    Color32::from_rgb(0x2d, 0xd4, 0xbf),
    Color32::from_rgb(0xf4, 0x72, 0xb6),
    Color32::from_rgb(0xa3, 0xe6, 0x35),
];

/// Das gewaehlte Farbthema, fuer die Farbfunktionen unten erreichbar.
///
/// Die Farben werden an rund fuenfzig Stellen gebraucht, auch in
/// Funktionen ohne Zugriff auf die Einstellungen. Zwei Atome sind dafuer
/// der schlankere Weg als fuenfzig zusaetzliche Parameter; geschrieben
/// wird einmal je Bild, gelesen ohne Sperre.
static LIGHT: AtomicBool = AtomicBool::new(false);
static ACCENT: AtomicU8 = AtomicU8::new(0);
/// Ob die Oberflaeche fuer den Finger gebaut wird.
///
/// Wie LIGHT und ACCENT ein globaler Schalter und kein Parameter: die
/// Groessen werden in Zeichenfunktionen tief im Baum gebraucht, und ein
/// zusaetzliches Argument durch jede davon zu reichen brachte nichts
/// ausser Rauschen.
static TOUCH: AtomicBool = AtomicBool::new(false);

/// Ob der Touch-Modus an ist.
fn touch() -> bool {
    TOUCH.load(Ordering::Relaxed)
}

/// Waehlt zwischen einem Wert fuer die Maus und einem fuer den Finger.
fn tw<T>(maus: T, finger: T) -> T {
    if touch() { finger } else { maus }
}

fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

/// Die Akzentfarbe, wie sie in den Einstellungen gewaehlt ist.
fn accent() -> Color32 {
    let i = ACCENT.load(Ordering::Relaxed) as usize;
    let [r, g, b] = Accent::ALL
        .get(i)
        .copied()
        .unwrap_or(Accent::Blau)
        .rgb();
    Color32::from_rgb(r, g, b)
}

/// Zurueckhaltende Schrift fuer Beschriftungen und Erklaerungen.
fn muted() -> Color32 {
    if is_light() {
        Color32::from_rgb(0x55, 0x5f, 0x72)
    } else {
        Color32::from_rgb(0x8d, 0x97, 0xab)
    }
}

/// Gut: verbunden, fertig, in Ordnung.
fn ok_color() -> Color32 {
    if is_light() {
        Color32::from_rgb(0x12, 0x8a, 0x4a)
    } else {
        Color32::from_rgb(0x3d, 0xdc, 0x84)
    }
}

/// Schlecht: getrennt, Fehler, Abbruch.
fn bad_color() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xc8, 0x28, 0x28)
    } else {
        Color32::from_rgb(0xff, 0x5c, 0x5c)
    }
}

/// Achtung: laedt, Hinweis.
fn warn_color() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xa8, 0x6a, 0x00)
    } else {
        Color32::from_rgb(0xff, 0xb0, 0x20)
    }
}

/// Hochgerechnet statt gemessen.
fn est_color() -> Color32 {
    if is_light() {
        Color32::from_rgb(0x7c, 0x3a, 0xed)
    } else {
        Color32::from_rgb(0xc0, 0x84, 0xfc)
    }
}

/// Hintergrund einer Karte.
fn card_fill() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xff, 0xff, 0xff)
    } else {
        Color32::from_rgb(0x1b, 0x1f, 0x27)
    }
}

/// Rand einer Karte.
fn card_stroke() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xd8, 0xdd, 0xe6)
    } else {
        Color32::from_rgb(0x2e, 0x35, 0x42)
    }
}

/// Fuellung einer flachen Flaeche innerhalb einer Karte, etwa eines Balkens.
fn track_fill() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xe8, 0xeb, 0xf0)
    } else {
        Color32::from_rgb(0x2a, 0x30, 0x3c)
    }
}

/// Breite einer Schachtkarte.
const CARD_W: f32 = 268.0;
/// Kartenbreite fuer den Finger. Breiter, weil die Zahlen groesser
/// werden und sonst umbrechen.
const CARD_W_TOUCH: f32 = 330.0;

/// Hoehe, die eine Reihe Schachtkarten braucht.
const CARD_H: f32 = 196.0;

/// Wie weit ein Druck auf die Zoomknoepfe den Ausschnitt aendert.
const ZOOM_STEP: f32 = 1.3;

/// Erklaerung zum Innenwiderstand, ueberall dieselbe.
fn resistance_hint() -> &'static str {
    tr("Innenwiderstand in mΩ. Gegen das Gerätedisplay geprüft: die hier gezeigte Zahl stimmt mit der am Gerät überein. isdttool beschriftet dieses Feld als Ohm, das ist ein Versehen.

Das Display rundet auf, die übertragene Zahl rundet ab; ein Unterschied von 1 ist deshalb normal.", "Internal resistance in mΩ. Checked against the charger's display: the number shown here matches the one on the device. isdttool labels this field as ohms, which is a mistake.\n\nThe display rounds up, the transmitted number rounds down; a difference of 1 is therefore normal.")
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Live,
    Results,
    Compare,
    Device,
    Settings,
}

/// X-Achse der Kurven.
///
/// `Energy` ist fuer den Vergleich von Einwegzellen oft die ehrlichste
/// Achse: zwei Zellen koennen gleich viele mAh liefern und dabei sehr
/// unterschiedlich viel Energie, wenn ihre Spannung verschieden stark
/// Was der Vergleich zeigt.
#[derive(PartialEq, Clone, Copy)]
enum CompareView {
    /// Die Spannungsverlaeufe uebereinander.
    Kurven,
    /// Mittel und Streuung je Kuerzel.
    Auswertung,
}

/// Was gerade umbenannt wird.
struct Umbenennen {
    run: String,
    /// Je Ergebnis: seine Stelle in der Liste, die Beschriftung fuer den
    /// Dialog und das neue Kuerzel.
    ///
    /// Die Stelle und nicht die Schachtnummer, weil ein Schacht in einem
    /// Lauf mehrere Durchgaenge haben kann. Die Beschriftung nennt
    /// deshalb auch die Kapazitaet -- zwei Zeilen "Schacht 2" waeren
    /// sonst nicht auseinanderzuhalten.
    labels: Vec<(usize, String, String)>,
    notiz: String,
    /// Fassung, die den Lauf geschrieben hat; leer, wenn unbekannt.
    fassung: String,
}

/// einbricht.
#[derive(PartialEq, Clone, Copy)]
enum XAxis {
    Time,
    Capacity,
    Energy,
}

impl XAxis {
    fn label(self) -> &'static str {
        match self {
            Self::Time => tr("Zeit (min)", "Time (min)"),
            Self::Capacity => tr("Kapazität (mAh)", "Capacity (mAh)"),
            Self::Energy => tr("Energie (mWh)", "Energy (mWh)"),
        }
    }
}

pub struct App {
    sampler: Sampler,
    tab: Tab,
    runs_dir: PathBuf,

    // Live
    note: String,
    labels: Vec<String>,
    show_voltage: bool,
    show_current: bool,
    live_x: XAxis,
    /// Ausschnitt dem neuesten Messpunkt nachfuehren.
    follow: bool,
    /// Beim naechsten Bild die Ansicht des Live-Graphen zuruecksetzen.
    plot_reset: bool,
    /// Noch anzuwendender Zoomschritt aus den Knoepfen; 1.0 heisst keiner.
    zoom_pending: f32,
    /// Hoehe der hoechsten Karte aus dem vorigen Bild.
    ///
    /// Geschaetzt wurde sie vorher, und daran scheiterte es: eine Karte
    /// mit Fortschrittsbalken ist rund 50 Punkte hoeher als eine im
    /// Leerlauf, eine fertige noch einmal 44. Lag die Schaetzung zu
    /// niedrig, schnitt der Scrollbereich die unterste Zeile ab. Die
    /// gezeichnete Karte kennt ihre Hoehe aber genau -- also wird sie
    /// gemessen und gilt fuers naechste Bild. Das eine Bild Verzug
    /// sieht niemand.
    card_h_gemessen: f32,
    /// Kurzangaben zu jedem Lauf fuer die Liste im Vergleich.
    run_list: Vec<export::RunKurz>,
    /// Sucheingabe ueber der Laufliste.
    run_filter: String,
    /// Ob der Vergleich Kurven oder die Auswertung zeigt.
    compare_view: CompareView,
    /// Lauf, der gerade umbenannt wird.
    rename: Option<Umbenennen>,
    /// Angetippte Erklaerung, die als Fenster offen steht.
    ///
    /// Am Beruehrungsbildschirm gibt es kein Schweben, also waere alles,
    /// was nur im Hinweisfeld steht, dort unerreichbar. Im Touch-Modus
    /// wird aus dem Hinweis deshalb ein Fenster, das sich antippen
    /// laesst.
    hinweis: Option<(String, String)>,
    /// Laeufe, deren Loeschung gerade bestaetigt werden soll.
    ///
    /// Geloescht wird erst nach ausdruecklicher Rueckfrage: die Messdaten
    /// sind oft stundenlange Durchgaenge und nirgends sonst vorhanden.
    ///
    /// Eine Liste, weil derselbe Weg fuer einen einzelnen Lauf und fuer
    /// eine ganze Auswahl gilt. Leer heisst: keine Rueckfrage offen.
    delete_candidates: Vec<String>,

    // Vergleich
    runs: Vec<String>,
    selected_runs: Vec<String>,
    loaded: Vec<(String, RunReport, Vec<(u8, Vec<[f64; 4]>)>)>,
    compare_x: XAxis,
    compare_error: Option<String>,
    /// Beim naechsten Bild die Ansicht des Vergleichsgraphen zuruecksetzen.
    compare_reset: bool,

    // Geraet
    rename_to: String,
    rename_armed: bool,

    // Einstellungen, die einen Neustart ueberdauern
    cfg: Config,
    config_dir: PathBuf,
    /// Stand, der zuletzt auf die Platte ging.
    saved: Config,
    /// Wann zuletzt gespeichert wurde, um beim Schieben eines Reglers
    /// nicht bei jedem Bild die Datei neu zu schreiben.
    last_save: Instant,
    /// Zuletzt angewandtes Aussehen; verhindert unnoetige Neuaufbauten.
    applied_look: Option<(bool, Accent, f32, bool, bool)>,
    /// Die berechneten Farben, jedes Bild auf die Wurzel gelegt.
    ///
    /// Ueber den Zusammenhang allein geht es nicht: eframe baut die
    /// Wurzel-Oberflaeche in jedem Bild aus dem Thema des Systems neu auf.
    look: Option<egui::Visuals>,

    // Eingabefeld fuer eine neue Schwelle
    new_cutoff: String,

    // Einblendungen
    toasts: Vec<Toast>,
    /// Zuletzt gesehene Protokollzeile.
    seen_log: u64,

    status: Option<String>,
}

/// Eine kurze Einblendung am unteren Rand.
struct Toast {
    text: String,
    color: Color32,
    born: Instant,
}

/// Wie lange eine Einblendung stehen bleibt.
const TOAST_LIFE: Duration = Duration::from_secs(6);

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        runs_dir: PathBuf,
        config_dir: PathBuf,
        cfg: Config,
    ) -> Self {
        crate::lang::setzen(cfg.sprache);
        // Das richtige Thema gleich beim ersten Bild, sonst blitzt kurz
        // das falsche auf. Die Feinheiten setzt `apply_look` danach.
        let start = if cfg.light_theme {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        cc.egui_ctx
            .set_visuals_of(egui::Theme::Dark, start.clone());
        cc.egui_ctx.set_visuals_of(egui::Theme::Light, start);

        let sampler = Sampler::start(runs_dir.clone());
        let runs = export::list_runs(&runs_dir);
        let run_list = export::run_overview(&runs_dir);

        // Die gespeicherten Einstellungen an den Messthread durchreichen.
        // Er startet mit seinen eigenen Vorgaben und weiss nichts von der
        // Datei; ohne das hier waere die Einstellung nur Zierde.
        sampler.send(Command::SetSweep(Duration::from_millis(cfg.sweep_ms)));
        sampler.send(Command::SetCutoff(cfg.cutoff_v));
        sampler.send(Command::SetCutoffs(cfg.cutoffs.clone()));
        sampler.send(Command::SetOnlyOnChange(cfg.only_on_change));
        sampler.send(Command::SetRecordIdle(cfg.record_idle));
        sampler.send(Command::SetAutoStart(cfg.auto_start));
        sampler.send(Command::SetAutoStop(cfg.auto_stop_min));
        sampler.send(Command::SetDecimalComma(cfg.decimal_comma));
        sampler.send(Command::SetMinRun(cfg.min_run_mah));
        sampler.send(Command::SetKeepAwake(cfg.keep_awake));
        for (i, l) in cfg.labels.iter().enumerate() {
            if !l.is_empty() {
                sampler.send(Command::SetLabel {
                    slot: i as u8,
                    label: l.clone(),
                });
            }
        }

        let labels = cfg.labels.clone();
        let show_voltage = cfg.show_voltage;
        let show_current = cfg.show_current;

        Self {
            sampler,
            tab: Tab::Live,
            runs_dir,
            note: String::new(),
            labels,
            show_voltage,
            show_current,
            live_x: XAxis::Time,
            follow: true,
            plot_reset: false,
            card_h_gemessen: CARD_H,
            zoom_pending: 1.0,
            runs,
            selected_runs: Vec::new(),
            run_list,
            run_filter: String::new(),
            delete_candidates: Vec::new(),
            compare_view: CompareView::Kurven,
            rename: None,
            hinweis: None,
            loaded: Vec::new(),
            compare_x: XAxis::Capacity,
            compare_error: None,
            compare_reset: false,
            rename_to: String::new(),
            rename_armed: false,
            saved: cfg.clone(),
            cfg,
            config_dir,
            last_save: Instant::now(),
            applied_look: None,
            look: None,
            new_cutoff: String::new(),
            toasts: Vec::new(),
            seen_log: 0,
            status: None,
        }
    }

    /// Setzt Farbthema, Akzent, Groesse und Rundungen.
    ///
    /// Laeuft nur, wenn sich wirklich etwas geaendert hat: ein neuer Stil
    /// je Bild wuerde egui zu dauerndem Neuzeichnen zwingen.
    fn apply_look(&mut self, ctx: &egui::Context) {
        let want = (
            self.cfg.light_theme,
            self.cfg.accent,
            self.cfg.font_scale,
            self.cfg.rounded,
            self.cfg.touch,
        );
        if self.applied_look == Some(want) {
            return;
        }
        self.applied_look = Some(want);

        LIGHT.store(self.cfg.light_theme, Ordering::Relaxed);
        TOUCH.store(self.cfg.touch, Ordering::Relaxed);
        ACCENT.store(
            Accent::ALL
                .iter()
                .position(|a| *a == self.cfg.accent)
                .unwrap_or(0) as u8,
            Ordering::Relaxed,
        );

        let theme = if self.cfg.light_theme {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        };
        let mut v = if self.cfg.light_theme {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };

        let a = accent();
        v.selection.bg_fill = a.gamma_multiply(0.45);
        v.selection.stroke.color = if self.cfg.light_theme {
            Color32::from_rgb(0x10, 0x14, 0x1c)
        } else {
            Color32::WHITE
        };
        v.hyperlink_color = a;
        v.widgets.hovered.bg_stroke.color = a;
        v.widgets.active.bg_stroke.color = a;

        let r = if self.cfg.rounded { 8 } else { 0 };
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(r);
        }
        v.window_corner_radius = egui::CornerRadius::same(r.max(4));

        if !self.cfg.light_theme {
            v.panel_fill = Color32::from_rgb(0x12, 0x15, 0x1c);
            v.window_fill = Color32::from_rgb(0x16, 0x1a, 0x22);
            v.extreme_bg_color = Color32::from_rgb(0x0d, 0x10, 0x16);
        }

        // Die Farben fuer beide Themen hinterlegen, nicht nur fuer das
        // gewaehlte. eframe setzt das Thema nach der Systemeinstellung,
        // und zwar in jedem Bild; wuerde hier nur eines gefuellt, bliebe
        // der Hintergrund beim naechsten Bild wieder der alte. So gilt
        // die Wahl in den Einstellungen unabhaengig davon, was das
        // Betriebssystem meint.
        ctx.set_theme(theme);
        ctx.set_visuals_of(egui::Theme::Dark, v.clone());
        ctx.set_visuals_of(egui::Theme::Light, v.clone());
        ctx.set_zoom_factor(self.cfg.font_scale);

        // Finger sind ungenauer als ein Mauszeiger. Die Zahlen hier
        // folgen der ueblichen Empfehlung von rund 9 mm Kantenlaenge
        // fuer eine Schaltflaeche; bei den 44 Punkten unten kommt die
        // Oberflaechengroesse noch obendrauf.
        ctx.all_styles_mut(|st| {
            let sp = &mut st.spacing;
            if self.cfg.touch {
                sp.item_spacing = egui::vec2(10.0, 10.0);
                sp.button_padding = egui::vec2(14.0, 10.0);
                sp.interact_size.y = 44.0;
                sp.icon_width = 010.0 + 14.0;
                sp.icon_width_inner = 16.0;
                sp.slider_width = 220.0;
                sp.scroll.bar_width = 18.0;
                // Ein Griff, der kuerzer ist als eine Fingerkuppe,
                // laesst sich nicht fassen.
                sp.scroll.handle_min_length = 48.0;
                sp.scroll.floating = false;
            } else {
                let vor = egui::style::Spacing::default();
                sp.item_spacing = vor.item_spacing;
                sp.button_padding = vor.button_padding;
                sp.interact_size.y = vor.interact_size.y;
                sp.icon_width = vor.icon_width;
                sp.icon_width_inner = vor.icon_width_inner;
                sp.slider_width = vor.slider_width;
                sp.scroll = vor.scroll;
            }
        });

        self.look = Some(v);
    }

    /// Merkt sich Groesse und Zustand des Fensters.
    ///
    /// Die Groesse nur, solange das Fenster nicht maximiert ist -- sonst
    /// stuende dort die Bildschirmgroesse, und ein spaeteres Verkleinern
    /// fuehrte zu einem Fenster, das genau den Bildschirm ausfuellt.
    fn remember_window(&mut self, ctx: &egui::Context) {
        let (rect, max) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.maximized.unwrap_or(false))
        });
        self.cfg.maximized = max;
        if !max {
            if let Some(r) = rect {
                let (w, h) = (r.width().round(), r.height().round());
                if w >= 640.0 && h >= 420.0 {
                    self.cfg.window_size = Some([w, h]);
                }
            }
        }
    }

    /// Schreibt die Einstellungen, wenn sie sich geaendert haben.
    ///
    /// Hoechstens einmal je Sekunde: beim Ziehen eines Reglers aendert
    /// sich der Wert sonst sechzigmal und die Datei ebenso oft.
    fn save_config_if_needed(&mut self) {
        if self.cfg == self.saved || self.last_save.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_save = Instant::now();
        match self.cfg.save(&self.config_dir) {
            Ok(()) => self.saved = self.cfg.clone(),
            Err(e) => self.status = Some(tf!("Einstellungen nicht gespeichert: {e}", "Settings not saved: {e}")),
        }
    }

    /// Tastenkuerzel.
    ///
    /// Nur, solange kein Eingabefeld den Fokus hat -- sonst waere kein
    /// Kuerzel mit Leerzeichen mehr einzutippen.
    fn handle_keys(&mut self, ctx: &egui::Context) {
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let keys = ctx.input(|i| {
            use egui::Key::*;
            [Space, Num1, Num2, Num3, Num4, Num5, F5]
                .map(|k| i.key_pressed(k))
        });

        if keys[0] {
            self.toggle_run();
        }
        for (i, tab) in [
            Tab::Live,
            Tab::Results,
            Tab::Compare,
            Tab::Device,
            Tab::Settings,
        ]
        .into_iter()
        .enumerate()
        {
            if keys[i + 1] {
                self.tab = tab;
            }
        }
        if keys[6] {
            self.sampler.send(Command::Reconnect);
        }
    }

    /// Startet oder beendet die Aufzeichnung.
    fn toggle_run(&mut self) {
        let running = self.sampler.state.lock().unwrap().run.is_some();
        if running {
            self.sampler.send(Command::StopRun);
            self.refresh_runs();
        } else {
            self.sampler.send(Command::StartRun {
                note: self.note.clone(),
            });
        }
    }

    /// Holt neue Protokollzeilen und blendet sie kurz ein.
    fn pull_log(&mut self) {
        let (seq, lines) = {
            let st = self.sampler.state.lock().unwrap();
            let n = (st.log_seq - self.seen_log.min(st.log_seq)) as usize;
            let lines: Vec<String> = st
                .log
                .iter()
                .rev()
                .take(n.min(4))
                .rev()
                .cloned()
                .collect();
            (st.log_seq, lines)
        };
        if self.seen_log == 0 {
            // Beim ersten Bild nicht die ganze Vorgeschichte einblenden.
            self.seen_log = seq;
            return;
        }
        for line in lines {
            let color = if ["fertig", "Verbunden", " done", "Connected"]
                .iter()
                .any(|w| line.contains(w)) {
                ok_color()
            } else if ["nicht", "verloren", " not ", "Not ", "lost", "failed"]
                .iter()
                .any(|w| line.contains(w)) {
                bad_color()
            } else {
                accent()
            };
            // Der Zeitstempel steht schon in der Statusleiste.
            let text = line.splitn(2, "  ").nth(1).unwrap_or(&line).to_string();
            self.toasts.push(Toast {
                text,
                color,
                born: Instant::now(),
            });
        }
        self.seen_log = seq;
        while self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    /// Zeichnet die Einblendungen unten rechts.
    fn draw_toasts(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|t| t.born.elapsed() < TOAST_LIFE);
        if self.toasts.is_empty() {
            return;
        }
        let texts: Vec<(String, Color32, f32)> = self
            .toasts
            .iter()
            .map(|t| {
                // Die letzte Sekunde ausblenden statt hart verschwinden.
                let left = TOAST_LIFE.as_secs_f32() - t.born.elapsed().as_secs_f32();
                (t.text.clone(), t.color, left.min(1.0).max(0.0))
            })
            .collect();

        egui::Area::new(egui::Id::unique("isdt-toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::Vec2::new(-16.0, -42.0))
            .interactable(false)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    // Ohne feste Breite bricht der Text nach jedem zweiten
                    // Wort um und die Einblendung wird zu einer Saeule.
                    ui.set_max_width(340.0);
                    for (text, color, alpha) in texts {
                        egui::Frame::new()
                            .fill(card_fill().gamma_multiply(alpha))
                            .stroke(egui::Stroke::new(1.0, color.gamma_multiply(alpha)))
                            .corner_radius(8)
                            .inner_margin(egui::Margin::symmetric(12, 7))
                            .show(ui, |ui| {
                                ui.set_max_width(316.0);
                                ui.label(
                                    RichText::new(text)
                                        .color(color.gamma_multiply(alpha))
                                        .size(12.0),
                                );
                            });
                        ui.add_space(4.0);
                    }
                });
            });
    }
}

fn hms(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "–".into();
    }
    let s = secs.round() as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn confidence_hint(c: Confidence) -> &'static str {
    match c {
        Confidence::Measured => tr("am Gerät nachgewiesen", "confirmed on the device"),
        Confidence::Guessed => tr("aus der isdttool-Tabelle übernommen, hier nicht geprüft", "taken from the isdttool table, not verified here"),
        Confidence::Unknown => tr("Bedeutung unbekannt", "meaning unknown"),
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // Die Anzeige laeuft unabhaengig vom Sampler; zehn Bilder je Sekunde
        // reichen und halten die Last niedrig. Der Sampler misst in seinem
        // eigenen Takt weiter, auch wenn das Fenster nichts zu tun hat.
        ui.ctx().request_repaint_after(Duration::from_millis(100));

        // Im Browser gibt es keinen Hintergrund-Thread: die Demo rueckt
        // ihre Wiedergabe hier weiter, einmal je Bild.
        #[cfg(target_arch = "wasm32")]
        self.sampler.tick();

        self.apply_look(ui.ctx());
        if let Some(v) = self.look.clone() {
            ui.style_mut().visuals = v;
        }
        self.handle_keys(ui.ctx());
        self.pull_log();

        self.top_bar(ui);
        self.bottom_bar(ui);
        egui::CentralPanel::default_margins().show(ui, |ui| match self.tab {
            Tab::Live => self.live_tab(ui),
            Tab::Results => self.results_tab(ui),
            Tab::Compare => self.compare_tab(ui),
            Tab::Device => self.device_tab(ui),
            Tab::Settings => self.settings_tab(ui),
        });

        self.draw_toasts(ui.ctx());
        self.remember_window(ui.ctx());
        self.save_config_if_needed();
    }
}

impl App {
    fn top_bar(&mut self, ui: &mut Ui) {
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            // Umbrechend, damit bei schmalem Fenster kein Reiter und auch
            // der Sprachschalter nicht rechts hinausfaellt.
            ui.horizontal_wrapped(|ui| {
                let (connected, model, fw, running) = {
                    let st = self.sampler.state.lock().unwrap();
                    (
                        st.connected,
                        st.info.model.clone(),
                        st.info.app_version.clone(),
                        st.run.is_some(),
                    )
                };

                let color = if connected { ok_color() } else { bad_color() };
                ui.label(RichText::new("\u{25cf}").color(color).size(14.0));
                ui.heading("ISDT Studio");
                if connected {
                    let name = if model.is_empty() { tr("Ladegerät", "Charger") } else { &model };
                    ui.label(RichText::new(format!("{name} · FW {fw}")).color(muted()));
                } else {
                    ui.label(RichText::new(tr("nicht verbunden", "not connected")).color(bad_color()));
                    if ui.button(tr("Neu verbinden", "Reconnect")).clicked() {
                        self.sampler.send(Command::Reconnect);
                    }
                }

                ui.separator();

                // Die Aufzeichnung steht bewusst links bei den Reitern und
                // nicht rechts in der Ecke: dort liegt sie direkt unter dem
                // Maximieren-Knopf des Fensters, und Windows legt beim
                // Darueberfahren sein Snap-Menue darueber. Der Knopf ist
                // dann nicht mehr anklickbar.
                if running {
                    if ui
                        .button(RichText::new(tr("\u{25a0} Aufzeichnung beenden", "\u{25a0} Stop recording")).color(bad_color()))
                        .clicked()
                    {
                        self.sampler.send(Command::StopRun);
                        self.refresh_runs();
                    }
                } else {
                    if ui
                        .button(RichText::new(tr("\u{25cf} Aufzeichnung starten", "\u{25cf} Start recording")).color(ok_color()))
                        .clicked()
                    {
                        self.sampler.send(Command::StartRun {
                            note: self.note.clone(),
                        });
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.note)
                            .hint_text(tr("Notiz zum Lauf", "Run note"))
                            .desired_width(105.0),
                    );
                }

                ui.separator();
                ui.selectable_value(&mut self.tab, Tab::Live, "Live");
                ui.selectable_value(&mut self.tab, Tab::Results, tr("Ergebnisse", "Results"));
                ui.selectable_value(&mut self.tab, Tab::Compare, tr("Vergleich", "Compare"));
                ui.selectable_value(&mut self.tab, Tab::Device, tr("Gerät", "Device"));
                ui.selectable_value(&mut self.tab, Tab::Settings, tr("Einstellungen", "Settings"));

                ui.separator();
                let vorher = self.cfg.sprache;
                // Als ein Stueck, damit beim Umbrechen nicht eine der
                // beiden allein in die naechste Zeile rutscht.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (s, text, hinweis) in [
                        (Sprache::De, "DE", "Oberfläche auf Deutsch"),
                        (Sprache::En, "EN", "Interface in English"),
                    ] {
                        ui.selectable_value(&mut self.cfg.sprache, s, text)
                            .on_hover_text(hinweis);
                    }
                });
                if self.cfg.sprache != vorher {
                    // Gilt ab dem naechsten Bild; gespeichert wird sie
                    // mit den uebrigen Einstellungen.
                    crate::lang::setzen(self.cfg.sprache);
                    self.refresh_runs();
                }
            });
            ui.add_space(4.0);
        });
    }

    fn bottom_bar(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                let st = self.sampler.state.lock().unwrap();
                // In der Demo gibt es keine Abfragezeiten zu messen. Statt
                // ueberall Nullen zu zeigen, sagt die Zeile, was laeuft.
                #[cfg(target_arch = "wasm32")]
                let zeile = tr("Demo im Browser · aufgezeichneter Lauf, 280-fache \
                             Geschwindigkeit · kein Gerät", "Browser demo · recorded run at 280x speed · no device")
                    .to_string();
                #[cfg(not(target_arch = "wasm32"))]
                let zeile = tf!(
                    "Durchlauf {:.0} ms von {} ms Takt · Einzelabfrage {:.1} ms · \
                     neuer Messwert alle {:.0} ms", "Sweep {:.0} ms of {} ms interval · single query {:.1} ms · new reading every {:.0} ms",
                    st.stats.sweep_ms,
                    st.sweep.as_millis(),
                    st.stats.roundtrip_ms,
                    st.stats.device_update_ms
                );
                ui.label(
                    RichText::new(zeile)
                    .color(muted())
                    .size(11.0),
                )
                .on_hover_text(
                    tr("Durchlauf: wie lange das Abfragen aller Schächte dauert. Takt: in \
                     welchem Abstand das wiederholt wird. Neuer Messwert: wie oft sich \
                     ein gemeldeter Wert tatsächlich ändert — bei ruhenden Zellen auch \
                     durch Rauschen in den letzten Millivolt.", "Sweep: how long it takes to query all slots. Interval: how often that is repeated. New reading: how often a reported value actually changes — with resting cells, also due to noise in the last few millivolts."),
                );
                ui.separator();
                ui.label(
                    RichText::new(tf!(
                        "{} Durchläufe · {} Messpunkte · {} Wiederholungen übersprungen", "{} sweeps · {} samples · {} repeats skipped",
                        st.stats.sweeps, st.stats.samples_recorded, st.stats.duplicate_polls
                    ))
                    .color(muted())
                    .size(11.0),
                );
                if let Some(run) = st.run.as_ref() {
                    ui.separator();
                    ui.label(
                        RichText::new(tf!("Lauf {} · {} Zeilen", "Run {} · {} rows", run.id, run.rows))
                            .color(ok_color())
                            .size(11.0),
                    );
                    // Ein stehengebliebenes Geraet muss man sehen.
                    // Vorher sah die Oberflaeche in genau diesem Fall
                    // kerngesund aus: gruener Punkt, letzte Werte auf
                    // den Karten, und die Zahl der Zeilen wuchs nicht
                    // mehr.
                    if st.geraet_steht {
                        ui.label(
                            RichText::new(tr("· Gerät meldet nichts Neues", "· device reports nothing new"))
                                .color(bad_color())
                                .size(11.0),
                        )
                        .on_hover_text(
                            tr("Seit über einer Minute kommt kein neuer Messwert. Die \
                             Aufzeichnung läuft weiter, es kommt aber nichts an — Kabel, \
                             Gerät oder USB-Energiesparen prüfen.", "No new reading for over a minute. The recording continues, but nothing is arriving — check the cable, the device and USB power saving."),
                        );
                    }
                    // Sichtbar machen, dass der Rechner festgehalten
                    // wird. Sonst wundert sich jemand, warum er nicht
                    // mehr einschläft -- und wer sich darauf verlassen
                    // will, soll es nachsehen können.
                    if st.awake_held {
                        ui.label(
                            RichText::new(tr("· bleibt wach", "· stays awake"))
                                .color(ok_color())
                                .size(11.0),
                        )
                        .on_hover_text(
                            tr("Der Rechner wird bis zum Ende der Aufzeichnung am Einschlafen \
                             gehindert. Der Bildschirm darf ausgehen.", "The computer is kept awake until the recording ends. The display may turn off."),
                        );
                    } else if st.keep_awake {
                        ui.label(RichText::new(tr("· schläft evtl. ein", "· may fall asleep")).color(bad_color()).size(11.0))
                            .on_hover_text(
                                tr("Der Rechner liess sich nicht am Einschlafen hindern. Schläft \
                                 er ein, wird in der Zeit nicht gezählt.", "The computer could not be kept awake. If it falls asleep, nothing is counted during that time."),
                            );
                    }
                }
                drop(st);
                if let Some(s) = self.status.clone() {
                    ui.separator();
                    ui.label(RichText::new(s).size(11.0));
                }
            });
            ui.add_space(2.0);
        });
    }

    // -- Live ----------------------------------------------------------

    fn live_tab(&mut self, ui: &mut Ui) {
        self.hinweis_fenster(ui);
        let (slots, run, err, model, auto_start) = {
            let st = self.sampler.state.lock().unwrap();
            (
                st.slots.clone(),
                st.run.clone(),
                st.error.clone(),
                st.info.model.clone(),
                st.auto_start,
            )
        };

        if let Some(e) = err {
            ui.colored_label(bad_color(), e);
        }
        self.overview(ui, &slots, run.as_ref(), auto_start);
        ui.add_space(6.0);

        // Die Karten bekommen oben so viel Platz, wie sie brauchen; alles
        // Weitere gehoert dem Graphen. Andersherum -- Graph in fester
        // Hoehe unten -- waechst beim Vergroessern des Fensters nur die
        // Luecke zwischen den Karten, und genau der Graph bliebe klein.
        //
        // Dass die Karten in einer eigenen Flaeche liegen, hat noch einen
        // zweiten Grund: ihr Scrollbereich verschluckt das Mausrad. Lage
        // der Graph darin, kaeme das Zoomen nie bei ihm an.
        let breite = tw(CARD_W, CARD_W_TOUCH);
        let cols = ((ui.available_width() / (breite + 14.0)).floor() as usize).max(1);
        let rows = slots.len().div_ceil(cols);

        // Dem Graphen bleibt immer so viel, dass er noch etwas zeigt; was
        // darueber hinausgeht, bekommen die Karten -- aber nie mehr, als
        // sie brauchen. Genau so hoch wird die Flaeche gesetzt, nicht nur
        // vorgeschlagen: `default_size` wirkt allein im ersten Bild, und
        // da stand noch nicht fest, wie viel Platz es wirklich gibt --
        // die Flaeche blieb danach auf diesem ersten, zu kleinen Wert
        // stehen und schnitt die zweite Kartenreihe ab.
        const PLOT_MIN: f32 = 150.0;
        let moeglich = (ui.available_height() - PLOT_MIN).max(120.0);
        let gebraucht = rows as f32 * (self.card_h_gemessen + 8.0) + 18.0;
        let cards_h = gebraucht.min(moeglich);

        let mut hoechste = 0.0f32;
        egui::Panel::top("slot_cards_v2")
            .exact_size(cards_h)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("slots").show(ui, |ui| {
                    egui::Grid::new("slots")
                        .num_columns(cols)
                        .spacing([8.0, 8.0])
                        .show(ui, |ui| {
                            for (i, s) in slots.iter().enumerate() {
                                let h = self.slot_card(ui, s, &model);
                                hoechste = hoechste.max(h);
                                if (i + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                });
            });
        if hoechste > 0.0 {
            self.card_h_gemessen = hoechste;
        }

        self.live_plot(ui, &slots);
    }

    /// Die Leiste ueber den Karten: was gerade laeuft, auf einen Blick.
    fn overview(
        &mut self,
        ui: &mut Ui,
        slots: &[crate::sampler::SlotState],
        run: Option<&crate::sampler::RunInfo>,
        auto_start: bool,
    ) {
        let mut entladen = 0;
        let mut laden = 0;
        let mut leer = 0;
        let mut fertig = 0;
        let mut mah = 0.0;
        let mut mwh = 0.0;
        // Die Summe bekommt nur dann ein Minus, wenn alles, was dazu
        // beitraegt, eine Entladung ist. Laeuft daneben eine Ladung,
        // waere ein einzelnes Vorzeichen fuer die Summe schlicht
        // falsch -- dann steht der Betrag da, und wie viel in welche
        // Richtung geht, zeigen die Karten.
        let mut nur_entladen = true;
        for s in slots {
            let active = s.phase == Phase::Running;
            let charging = s.latest.as_ref().is_some_and(|m| m.is_charging());
            if active && charging {
                laden += 1;
            } else if active {
                entladen += 1;
            } else if s.phase == Phase::Done {
                fertig += 1;
            } else if s.latest.as_ref().is_some_and(|m| !m.has_cell()) {
                leer += 1;
            }
            mah += s.mah;
            mwh += s.mwh;
            if s.mah > 0.05 && !s.discharging {
                nur_entladen = false;
            }
        }

        egui::Frame::new()
            .fill(card_fill())
            .stroke(egui::Stroke::new(1.0, card_stroke()))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    match run {
                        Some(r) => {
                            Self::pill(ui, tr("zeichnet auf", "recording"), ok_color()).on_hover_text(
                                tr("Alles, was Strom zieht, wird mitgeschrieben.", "Everything that draws current is being recorded."),
                            );
                            ui.label(
                                RichText::new(tf!("{} · {} Zeilen", "{} · {} rows", r.id, r.rows))
                                    .color(muted())
                                    .size(11.0),
                            );
                        }
                        None => {
                            // Im Browser haengt kein Geraet dran. Wer die
                            // Seite ohne die Anleitung aufruft, soll das
                            // sofort sehen und nicht erst vermuten.
                            #[cfg(target_arch = "wasm32")]
                            Self::pill(ui, tr("Demo", "Demo"), est_color());
                            #[cfg(not(target_arch = "wasm32"))]
                            Self::pill(ui, tr("zeichnet nicht auf", "not recording"), warn_color());
                            ui.label(
                                // Kurz halten: die Zeile teilt sich den
                                // Platz mit den Zaehlern rechts und lief
                                // bei schmalem Fenster in sie hinein.
                                RichText::new(if cfg!(target_arch = "wasm32") {
                                    tr("Aufgezeichneter Lauf im Zeitraffer, kein Gerät.", "Recorded run in time lapse, no device.")
                                } else if auto_start {
                                    tr("Startet von selbst, sobald ein Schacht Strom zieht.", "Starts by itself as soon as a slot draws current.")
                                } else {
                                    tr("Messwerte werden angezeigt, aber nicht gespeichert.", "Readings are shown but not saved.")
                                })
                                .color(muted())
                                .size(11.0),
                            );
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} mAh · {} mWh",
                                Self::mit_vorzeichen(mah, nur_entladen),
                                Self::mit_vorzeichen(mwh, nur_entladen)
                            ))
                                .color(accent())
                                .strong()
                                .size(13.0),
                        )
                        .on_hover_text(
                            tr("Summe über alle Schächte in dieser Sitzung. Das Minus \
                             steht nur, wenn ausschließlich entladen wird -- bei \
                             gemischter Richtung wäre ein Vorzeichen für die Summe \
                             falsch.", "Total over all slots in this session. The minus sign only appears when every slot is discharging -- with mixed directions, a sign on the total would be wrong."),
                        );
                        ui.add_space(10.0);
                        for (n, text, col) in [
                            (entladen, tr("entlädt", "discharging"), SLOT_COLORS[0]),
                            (laden, tr("lädt", "charging"), warn_color()),
                            (fertig, tr("fertig", "done"), ok_color()),
                            (leer, tr("leer", "empty"), muted()),
                        ] {
                            if n > 0 {
                                Self::pill(ui, &format!("{n}× {text}"), col);
                            }
                        }
                    });
                });
            });
    }

    /// Beschriftet einen Wert der X-Achse. Bei der Zeit steht der Wert in
    /// Minuten; daraus wird `h:mm` oder `m:ss`, je nachdem, wie lang der
    /// Lauf schon ist. Ein nackter Minutenwert wie `187` zwingt sonst zum
    /// Kopfrechnen.
    fn x_achse(achse: XAxis, wert: f64) -> String {
        match achse {
            XAxis::Time => {
                // Das Vorzeichen muss mit. Ohne es fielen alle Werte links
                // der Null auf "0:00" zusammen, und die Achse zeigte
                // sechsmal dieselbe Beschriftung.
                let vz = if wert < 0.0 { "-" } else { "" };
                let s = (wert.abs() * 60.0).round() as u64;
                if s >= 3600 {
                    format!("{vz}{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
                } else {
                    format!("{vz}{}:{:02}", s / 60, s % 60)
                }
            }
            XAxis::Capacity => format!("{wert:.0} mAh"),
            XAxis::Energy => format!("{wert:.0} mWh"),
        }
    }

    fn live_plot(&mut self, ui: &mut Ui, slots: &[crate::sampler::SlotState]) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr("Live-Kurven", "Live curves")).strong());
            ui.checkbox(&mut self.show_voltage, tr("Spannung", "Voltage"));
            ui.checkbox(&mut self.show_current, tr("Strom", "Current"));
            ui.separator();
            ui.label(tr("X-Achse:", "X axis:"));
            ui.selectable_value(&mut self.live_x, XAxis::Time, tr("Zeit", "Time"));
            ui.selectable_value(&mut self.live_x, XAxis::Capacity, "mAh");
            ui.selectable_value(&mut self.live_x, XAxis::Energy, "mWh");
            ui.separator();
            ui.checkbox(&mut self.follow, tr("Mitlaufen", "Follow")).on_hover_text(
                tr("Hält den Ausschnitt so, dass der neueste Messpunkt immer zu sehen \
                 ist. Sobald du ziehst oder zoomst, schaltet sich das von selbst ab, \
                 damit dir die Ansicht nicht unter den Händen wegspringt.", "Keeps the newest sample in view. As soon as you drag or zoom, this turns itself off so the view does not jump away under your hands."),
            );
            if ui
                .button(tr("Ansicht zurücksetzen", "Reset view"))
                .on_hover_text(tr("Zeigt wieder alles und schaltet das Mitlaufen ein.", "Shows everything again and turns Follow back on."))
                .clicked()
            {
                self.plot_reset = true;
                self.follow = true;
            }
            if ui.small_button("−").on_hover_text(tr("Herauszoomen", "Zoom out")).clicked() {
                self.zoom_pending *= 1.0 / ZOOM_STEP;
            }
            if ui.small_button("+").on_hover_text(tr("Hineinzoomen", "Zoom in")).clicked() {
                self.zoom_pending *= ZOOM_STEP;
            }
            ui.label(
                RichText::new(tr("Mausrad zoomt · Ziehen verschiebt · rechte Maustaste rahmt ein", "Scroll to zoom · drag to pan · right button to frame an area"))
                    .color(muted())
                    .size(10.0),
            );
        });

        let live_x = self.live_x;
        let show_u = self.show_voltage;
        let show_i = self.show_current;
        let follow = self.follow;

        let mut plot = Plot::new("live")
            .legend(Legend::default())
            .x_axis_label(live_x.label())
            .y_axis_label("U (V) / I (A)")
            .allow_zoom(true)
            // Das Mausrad schiebt hier nicht, es zoomt -- siehe unten.
            // So herum erwartet es jeder, der schon einmal einen Graphen
            // bedient hat, und genau daran ist das Zoomen vorher
            // gescheitert.
            .allow_scroll(false)
            .allow_drag(true)
            .allow_boxed_zoom(true)
            .min_size(egui::Vec2::new(120.0, 80.0))
            // Den ganzen verbleibenden Platz nehmen, statt einer festen Hoehe.
            .height(ui.available_height().max(80.0))
            // Die Zeitachse in Stunden und Minuten statt in rohen Minuten:
            // "1:30" liest sich schneller als "90".
            .x_axis_formatter(move |m, _| Self::x_achse(live_x, m.value))
            // Was unter dem Mauszeiger liegt, in Klartext.
            //
            // egui_plot nennt nicht nur den Namen der naechsten Kurve,
            // sondern auch den Index des Punktes darin. Der zeigt in
            // dieselbe Reihenfolge, aus der die Kurve gebaut wurde --
            // damit laesst sich der ganze Messpunkt nachschlagen und
            // nicht nur der eine Wert, ueber dem der Zeiger steht. Also
            // Spannung, Strom, mAh und mWh zu diesem Augenblick auf
            // einmal, statt zweier nackter Zahlen.
            .label_formatter(move |pos| {
                use egui_plot::HoverPosition;
                Some(match pos {
                    HoverPosition::NearDataPoint {
                        plot_name,
                        position,
                        index,
                    } => {
                        // Die Namen lauten "<Schacht> · U" bzw. "· I".
                        let basis = plot_name
                            .rsplit_once(" · ")
                            .map_or(*plot_name, |(a, _)| a);
                        let treffer = slots.iter().find(|s| {
                            let n = if s.label.is_empty() {
                                format!("S{}", s.slot + 1)
                            } else {
                                s.label.clone()
                            };
                            n == basis
                        });
                        match treffer.and_then(|s| s.curve.get(*index)) {
                            Some(p) => format!(
                                // Ohne Vorzeichen: die Kurve haelt den Betrag
                                // des Stroms (current_abs_a), nicht den
                                // vorzeichenbehafteten Wert. Ein "+" haette
                                // hier beim Entladen das Falsche behauptet,
                                // waehrend die Karte daneben "-0.108 A"
                                // anzeigt. Welche Richtung gerade gilt,
                                // steht ohnehin als Zustand auf der Karte.
                                "{}\n{}\n{:.3} V · {:.3} A\n{:.1} mAh · {:.1} mWh",
                                basis,
                                Self::x_achse(live_x, position.x),
                                p.u_v,
                                p.i_a,
                                p.mah,
                                p.mwh
                            ),
                            None => format!(
                                "{}\n{}\n{:.3}",
                                basis,
                                Self::x_achse(live_x, position.x),
                                position.y
                            ),
                        }
                    }
                    HoverPosition::Elsewhere { position } => format!(
                        "{}\n{:.3}",
                        Self::x_achse(live_x, position.x),
                        position.y
                    ),
                })
            });
        if std::mem::take(&mut self.plot_reset) {
            plot = plot.reset();
        }

        // Eine fast gerade Kurve soll auch gerade aussehen.
        //
        // Ohne Untergrenze zieht der Graph drei Millivolt Rauschen ueber
        // die volle Hoehe auseinander; aus einer ruhig laufenden
        // Entladung wird dann eine Klippe, und die Achse zeigt Zahlen wie
        // 1,2861 bis 1,2880. Die Grenze wirkt nur auf die selbst
        // gewaehlten Grenzen -- wer von Hand zoomt, kommt beliebig nah
        // heran.
        const MIN_Y_SPAN: f64 = 0.05;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for s in slots {
            for p in &s.curve {
                if show_u {
                    lo = lo.min(p.u_v);
                    hi = hi.max(p.u_v);
                }
                if show_i {
                    lo = lo.min(p.i_a);
                    hi = hi.max(p.i_a);
                }
            }
        }
        if lo.is_finite() && hi.is_finite() && hi - lo < MIN_Y_SPAN {
            let mitte = (lo + hi) / 2.0;
            plot = plot
                .include_y(mitte - MIN_Y_SPAN / 2.0)
                .include_y(mitte + MIN_Y_SPAN / 2.0);
        }

        // Die Knoepfe zoomen bewusst, ohne das Mitlaufen abzuschalten --
        // anders als Ziehen und Mausrad, wo der Benutzer die Ansicht selbst
        // in die Hand nimmt.
        let zoom_step = std::mem::replace(&mut self.zoom_pending, 1.0);
        let by_button = (zoom_step - 1.0).abs() > 0.001;

        let mut user_moved = false;
        plot.show(ui, |pui| {
            for s in slots {
                if s.curve.is_empty() {
                    continue;
                }
                let color = SLOT_COLORS[s.slot as usize % SLOT_COLORS.len()];
                let name = if s.label.is_empty() {
                    format!("S{}", s.slot + 1)
                } else {
                    s.label.clone()
                };
                if show_u {
                    let pts: Vec<[f64; 2]> = s
                        .curve
                        .iter()
                        .map(|p| match live_x {
                            XAxis::Time => [p.t_s / 60.0, p.u_v],
                            XAxis::Capacity => [p.mah, p.u_v],
                            XAxis::Energy => [p.mwh, p.u_v],
                        })
                        .collect();
                    let pts = ausduennen(pts);
                    pui.line(
                        Line::new(format!("{name} · U"), PlotPoints::from(pts))
                            .color(color)
                            .width(2.0),
                    );
                }
                if show_i {
                    let pts: Vec<[f64; 2]> = s
                        .curve
                        .iter()
                        .map(|p| match live_x {
                            XAxis::Time => [p.t_s / 60.0, p.i_a],
                            XAxis::Capacity => [p.mah, p.i_a],
                            XAxis::Energy => [p.mwh, p.i_a],
                        })
                        .collect();
                    let pts = ausduennen(pts);
                    pui.line(
                        Line::new(format!("{name} · I"), PlotPoints::from(pts))
                            .color(color)
                            .width(1.0)
                            // Durchgezogen, nicht gestrichelt: egui_plot
                            // fasst eine Kurve nur dann spaltenweise auf
                            // ein Pixel zusammen, wenn sie durchgezogen
                            // ist. Gestrichelt ging jeder einzelne Punkt
                            // an die Grafikkarte -- nach acht Stunden
                            // gemessene 23 ms je Bild und 286 MB/s statt
                            // 4,2 ms und 18 MB/s. Unterscheidbar bleiben
                            // die Kurven ueber die Farbe und die
                            // zweite Achse.
                            .width(1.2),
                    );
                }
            }

            // Erst ablesen, dann loslassen: die Aenderungen weiter unten
            // brauchen den Graphen wieder veraenderlich.
            let (hovered, dragged, ctx) = {
                let r = pui.response();
                (r.hovered(), r.dragged(), r.ctx.clone())
            };

            // Mausrad: zoomen statt schieben.
            let wheel = if hovered {
                ctx.input(|i| i.smooth_scroll_delta.y)
            } else {
                0.0
            };
            let pinched = hovered && ctx.input(|i| (i.zoom_delta() - 1.0).abs() > 0.001);

            let mut moved = dragged || pinched;
            if wheel.abs() > 0.1 {
                pui.zoom_bounds_around_hovered(egui::Vec2::splat((wheel * 0.005).exp()));
                moved = true;
            }
            if (zoom_step - 1.0).abs() > 0.001 {
                let b = pui.plot_bounds();
                let center = egui_plot::PlotPoint::new(
                    (b.min()[0] + b.max()[0]) / 2.0,
                    (b.min()[1] + b.max()[1]) / 2.0,
                );
                pui.zoom_bounds(egui::Vec2::splat(zoom_step), center);
                moved = true;
            }

            if moved {
                user_moved = true;
            } else if follow {
                // Mitlaufen heisst: den Ausschnitt so weit fassen, dass der
                // neueste Punkt darin liegt.
                pui.set_auto_bounds(true);
            }
        });

        if user_moved && !by_button {
            self.follow = false;
        }
    }

    /// Zeichnet eine Schachtkarte und gibt ihre Hoehe zurueck.
    fn slot_card(
        &mut self,
        ui: &mut Ui,
        s: &crate::sampler::SlotState,
        model: &str,
    ) -> f32 {
        let color = SLOT_COLORS[s.slot as usize % SLOT_COLORS.len()];
        let idx = s.slot as usize;
        // Wird in den Zeichenschleifen gesetzt und erst danach nach
        // `self` uebernommen: `self` ist hier schon ausgeliehen.
        let mut neuer_hinweis: Option<(String, String)> = None;

        let (u, i, temp, res, chem, size, empty, charging, progress, mode_hint) =
            match s.latest.as_ref() {
                Some(m) => {
                    let (c, _) = m.chemistry_text();
                    let (z, _) = m.size_text();
                    let (mode, conf) = m.mode_text();
                    (
                        m.voltage_v,
                        m.current_a,
                        m.temperature_c,
                        m.resistance_mohm,
                        c,
                        z,
                        !m.has_cell(),
                        m.is_charging(),
                        m.progress_pct,
                        Some(tf!(
                            "Gerät meldet Modus {} ({}) — {}.\n\
                             Entscheidend ist hier aber der Stromfluss, nicht die Modus-Nummer.", "Device reports mode {} ({}) — {}.\nWhat counts here is the current flow, not the mode number.",
                            m.mode_id,
                            mode,
                            confidence_hint(conf)
                        )),
                    )
                }
                None => (0.0, 0.0, 0, 0, "–", "–", true, false, 0, None),
            };

        let (state_text, state_color) = match s.phase {
            Phase::Running if charging => (tr("lädt", "charging"), warn_color()),
            Phase::Running => (tr("entlädt", "discharging"), color),
            Phase::Done => (tr("fertig", "done"), ok_color()),
            Phase::Idle if empty => (tr("leer", "empty"), muted()),
            Phase::Idle => (tr("Leerlauf", "idle"), muted()),
        };

        let card = egui::Frame::new()
            .fill(card_fill())
            .stroke(egui::Stroke::new(1.0, card_stroke()))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(0, 10))
            .show(ui, |ui| {
                // Die Karte sitzt in einer Zelle des aeusseren Rasters, und
                // Zellen ordnen ihren Inhalt waagerecht an. Ohne dieses
                // `vertical` stuende die ganze Karte in einer Reihe.
                ui.vertical(|ui| {
                    ui.set_width(tw(CARD_W, CARD_W_TOUCH));

                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(tf!("SCHACHT {}", "SLOT {}", s.slot + 1))
                                .color(color)
                                .strong()
                                .size(11.0),
                        );
                        if let Some(a) = slot_accepts(model, s.slot) {
                            ui.label(RichText::new(a).color(muted()).size(10.0))
                                .on_hover_text(
                                    tr("Bauform dieses Schachts. Sie steht in keinem Messwert: \
                                     für einen leeren Schacht meldet das Gerät immer \
                                     „automatisch AAA\", auch dort, wo keine AAA hineinpasst.", "Cell size this slot accepts. No reading contains it: for an empty slot the device always reports \"automatic AAA\", even where no AAA fits."),
                                );
                        }
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.add_space(12.0);
                                let resp = Self::pill(ui, state_text, state_color);
                                if let Some(h) = mode_hint {
                                    resp.on_hover_text(h);
                                }
                            },
                        );
                    });

                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.set_width(tw(CARD_W, CARD_W_TOUCH) - 24.0);

                            if idx < self.labels.len() {
                                let before = self.labels[idx].clone();
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.labels[idx])
                                        .hint_text(tr("Kürzel, z. B. GG", "Label, e.g. GG"))
                                        // Hier begrenzen, nicht erst beim
                                        // Speichern: sonst steht im Feld etwas
                                        // anderes als spaeter in der Datei.
                                        .char_limit(crate::config::MAX_KUERZEL)
                                        .desired_width(f32::INFINITY),
                                );
                                if self.labels[idx] != before {
                                    self.cfg.labels[idx] = self.labels[idx].clone();
                                    self.sampler.send(Command::SetLabel {
                                        slot: s.slot,
                                        label: self.labels[idx].clone(),
                                    });
                                }
                            }

                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{u:.3}"))
                                        .size(26.0)
                                        .strong()
                                        .color(if empty { muted() } else { accent() }),
                                );
                                ui.label(RichText::new("V").size(13.0).color(muted()));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let c = if i < -0.02 {
                                            color
                                        } else if i > 0.02 {
                                            warn_color()
                                        } else {
                                            muted()
                                        };
                                        ui.label(
                                            RichText::new(format!("{i:+.3} A")).size(14.0).color(c),
                                        )
                                        .on_hover_text(
                                            tr("Negativ heißt entladen, positiv laden. Diese \
                                             Richtung entscheidet, nicht die Modus-Nummer \
                                             des Geräts.", "Negative means discharging, positive means charging. This direction decides, not the device's mode number."),
                                        );
                                    },
                                );
                            });

                            // Verlauf der Spannung in diesem Durchgang. Ohne
                            // Messpunkte waere das nur ein leerer Kasten, der
                            // die Karte unnoetig hoch macht.
                            if s.curve.len() > 1 {
                                ui.add_space(4.0);
                                Self::sparkline(ui, &s.curve, color, 26.0)
                                    .on_hover_text(
                                        tr("Spannungsverlauf dieses Durchgangs, zuletzt \
                                         240 Messpunkte. Die Höhe ist auf den gezeigten \
                                         Bereich gedehnt — sie sagt nichts über den \
                                         absoluten Wert, nur über den Verlauf.", "Voltage of this pass, last 240 samples. The height is stretched to the range shown — it says nothing about the absolute value, only about the shape."),
                                    );
                            }

                            // Ein Balken, der zeigt, wie weit der Durchgang
                            // ist. Beim Entladen von der Startspannung bis
                            // zur Auswerteschwelle, beim Laden die Angabe
                            // des Geraets.
                            let gauge = if s.phase == Phase::Running && !charging {
                                let lo = self.cfg.cutoff_v;
                                let hi = s.u_start_load_v.max(s.u_start_v);
                                if hi > lo + 0.01 {
                                    Some((
                                        1.0 - (((u - lo) / (hi - lo)) as f32).clamp(0.0, 1.0),
                                        tf!(
                                            "Von {hi:.3} V bis zur Auswerteschwelle {lo:.2} V. \
                                             Der Balken schätzt nur den Weg, nicht die \
                                             verbleibende Kapazität.", "From {hi:.3} V to the threshold at {lo:.2} V. The bar only estimates the distance, not the remaining capacity."
                                        ),
                                    ))
                                } else {
                                    None
                                }
                            } else if s.phase == Phase::Running && progress > 0 {
                                Some((
                                    (progress as f32 / 100.0).clamp(0.0, 1.0),
                                    tf!("Das Gerät meldet {progress} % Fortschritt.", "The device reports {progress} % progress."),
                                ))
                            } else {
                                None
                            };
                            if let Some((frac, hint)) = gauge {
                                ui.add_space(3.0);
                                Self::gauge(ui, frac, state_color, 6.0).on_hover_text(hint);
                            }

                            ui.add_space(6.0);
                            // Zwei gleich breite Haelften je Zeile. Die
                            // Breite wird hier einmal ausgerechnet und an
                            // jede Zelle weitergereicht, damit alle vier
                            // Spalten der Karte buendig stehen.
                            let halb = (tw(CARD_W, CARD_W_TOUCH) - 24.0 - 8.0) / 2.0;
                            ui.spacing_mut().item_spacing.y = 4.0;

                            // Das Geraet zaehlt selbst mit, und zwar rund
                            // 9 % niedriger. Der Hinweis steht hier, damit
                            // niemand erst am Display nachsehen und sich
                            // wundern muss.
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let ent = s.discharging;
                                Self::mit_hinweis(
                                    &mut neuer_hinweis,
                                    Self::kv_info(
                                        ui,
                                        halb,
                                        "mAh",
                                        &Self::mit_vorzeichen(s.mah, ent),
                                    ),
                                    tr("Kapazität", "Capacity"),
                                    &Self::counter_hint(
                                        s.mah,
                                        f64::from(s.dev_capacity_mah),
                                        "mAh",
                                        ent,
                                    ),
                                );
                                Self::mit_hinweis(
                                    &mut neuer_hinweis,
                                    Self::kv_info(
                                        ui,
                                        halb,
                                        "mWh",
                                        &Self::mit_vorzeichen(s.mwh, ent),
                                    ),
                                    tr("Energie", "Energy"),
                                    &Self::counter_hint(
                                        s.mwh,
                                        f64::from(s.dev_energy_mwh),
                                        "mWh",
                                        ent,
                                    ),
                                );
                            });
                            // Der Zaehler des Geraets, auf Wunsch. Nicht
                            // umgerechnet: genau die Zahl, die das Geraet
                            // uebertraegt und auf seinem Display zeigt.
                            if self.cfg.show_device_counter {
                                let ent = s.discharging;
                                let vz = |w: i64| {
                                    if ent && w > 0 {
                                        format!("-{w}")
                                    } else {
                                        w.to_string()
                                    }
                                };
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    Self::mit_hinweis(
                                        &mut neuer_hinweis,
                                        Self::kv_info(
                                            ui,
                                            halb,
                                            tr("Gerät mAh", "Device mAh"),
                                            &vz(i64::from(s.dev_capacity_mah)),
                                        ),
                                        tr("Zähler des Geräts", "The device's own counter"),
                                        &Self::counter_hint(
                                            s.mah,
                                            f64::from(s.dev_capacity_mah),
                                            "mAh",
                                            ent,
                                        ),
                                    );
                                    Self::mit_hinweis(
                                        &mut neuer_hinweis,
                                        Self::kv_info(
                                            ui,
                                            halb,
                                            tr("Gerät mWh", "Device mWh"),
                                            &vz(i64::from(s.dev_energy_mwh)),
                                        ),
                                        tr("Zähler des Geräts", "The device's own counter"),
                                        &Self::counter_hint(
                                            s.mwh,
                                            f64::from(s.dev_energy_mwh),
                                            "mWh",
                                            ent,
                                        ),
                                    );
                                });
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                Self::kv(ui, halb, tr("Laufzeit", "Runtime"), &hms(s.runtime_s()));
                                Self::kv(
                                    ui,
                                    halb,
                                    tr("Start-U", "Start V"),
                                    &if s.u_start_v > 0.0 {
                                        format!("{:.3} V", s.u_start_v)
                                    } else {
                                        "–".into()
                                    },
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                Self::kv(ui, halb, tr("Temperatur", "Temp."), &format!("{temp} °C"));
                                let ri = Self::kv(
                                    ui,
                                    halb,
                                    "Ri",
                                    &if res > 0 {
                                        format!("{res} mΩ")
                                    } else {
                                        "–".into()
                                    },
                                );
                                Self::mit_hinweis(
                                    &mut neuer_hinweis,
                                    ri,
                                    tr("Innenwiderstand", "Internal resistance"),
                                    resistance_hint(),
                                );
                            });
                            // Am Finger eine Zeile weniger. Die Groesse
                            // steht schon im Kartenkopf, und die Zahl der
                            // Messpunkte ist reine Diagnose -- auf einem
                            // Kassenbildschirm kostet sie nur Platz, den
                            // die wichtigen Zahlen brauchen.
                            if !touch() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                Self::kv(
                                    ui,
                                    halb,
                                    tr("Zelle", "Cell"),
                                    &if empty {
                                        // Fuer einen leeren Schacht meldet das
                                        // Geraet einen Vorgabewert, keine
                                        // Messung.
                                        "–".to_string()
                                    } else {
                                        format!("{chem} {size}")
                                    },
                                );
                                Self::kv(ui, halb, tr("Punkte", "Samples"), &format!("{}", s.curve.len()));
                            });
                            }

                            if s.phase == Phase::Done {
                                ui.add_space(4.0);
                                let reason = s
                                    .last_result()
                                    .map(|r| gespeichert(&r.finish_reason))
                                    .unwrap_or_else(|| tr("festgehalten", "kept").to_string());
                                ui.label(RichText::new(reason).color(ok_color()).size(10.0));
                                if ui
                                    .small_button(tr("verwerfen", "discard"))
                                    .on_hover_text(
                                        tr("Setzt diesen Schacht zurück. Alle festgehaltenen \
                                         Ergebnisse dieses Schachts gehen verloren; bereits \
                                         geschriebene Messwerte bleiben in der Datei.", "Resets this slot. All results kept for this slot are lost; samples already written stay in the file."),
                                    )
                                    .clicked()
                                {
                                    self.sampler.send(Command::ResetSlot(s.slot));
                                }
                            }
                        });
                    });
                });
            });

        // Farbiger Streifen am linken Rand, nachtraeglich auf die fertige
        // Karte gemalt: vorher ist ihre Hoehe noch nicht bekannt. Oben und
        // unten eingerueckt, damit er nicht aus den runden Ecken ragt.
        let r = card.response.rect;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                r.min + egui::vec2(0.0, 9.0),
                egui::vec2(3.0, (r.height() - 18.0).max(0.0)),
            ),
            2,
            color,
        );
        if neuer_hinweis.is_some() {
            self.hinweis = neuer_hinweis;
        }
        r.height()
    }

    /// Schreibt einen Zaehlerstand mit Vorzeichen.
    ///
    /// Das Geraet zeigt beim Entladen `-1670 mAh`, und der Strom darueber
    /// steht hier ebenfalls mit Minus. Die aufsummierten mAh und mWh
    /// standen trotzdem ohne -- sie werden aus dem Strombetrag
    /// integriert und sind darum immer positiv. Die Richtung steht aber
    /// in `discharging`, also kann sie auch drangeschrieben werden.
    ///
    /// Die Dateien bleiben davon unberuehrt: dort steht weiterhin der
    /// Betrag, und die Richtung in einer eigenen Spalte. Wer damit
    /// rechnet, soll nicht ploetzlich Vorzeichen abfangen muessen.
    fn mit_vorzeichen(wert: f64, entladen: bool) -> String {
        // Die Null bekommt keins: "-0.0" sieht nach einem Fehler aus.
        if entladen && wert > 0.05 {
            format!("-{wert:.1}")
        } else {
            format!("{wert:.1}")
        }
    }

    /// Breite der Bezeichnungsspalte in einer Kartenzeile.
    const KV_LABEL_W: f32 = 52.0;
    /// Am Finger breiter: bei 72 lief „Temperatur" in die Wertspalte
    /// hinein, und die rechte Haelfte der Karte stand nicht mehr
    /// buendig. 88 traegt das laengste Wort.
    const KV_LABEL_W_TOUCH: f32 = 88.0;

    /// Eine Zelle „Bezeichnung  Wert" mit fester Breite.
    ///
    /// Vorher stand hier ein `Grid`, das seine Spalten nach dem laengsten
    /// Eintrag bemisst. Dadurch bekam die linke Haelfte eine andere
    /// Spaltenbreite als die rechte -- „Laufzeit" ist breiter als „T",
    /// „Start-U" breiter als „Ri" --, und die Werte begannen in jeder
    /// Zeile woanders. Hier ist beides fest: jede Zelle gleich breit,
    /// die Bezeichnung darin auch. Damit stehen alle vier Spalten der
    /// Karte auf einer Linie, egal wie lang die Texte sind.
    /// Haengt eine Erklaerung an ein Bedienelement.
    ///
    /// Mit der Maus das gewohnte Hinweisfeld. Am Finger gibt es kein
    /// Schweben, darum wird daraus ein Tippziel: der Hinweis kommt als
    /// Fenster, das sich wieder schliessen laesst.
    fn mit_hinweis(
        ziel: &mut Option<(String, String)>,
        antwort: egui::Response,
        titel: &str,
        text: &str,
    ) {
        if touch() {
            if antwort.clicked() {
                *ziel = Some((titel.to_string(), text.to_string()));
            }
        } else {
            antwort.on_hover_text(text);
        }
    }

    /// Das Fenster fuer eine angetippte Erklaerung.
    fn hinweis_fenster(&mut self, ui: &mut Ui) {
        let Some((titel, text)) = self.hinweis.clone() else {
            return;
        };
        let mut zu = false;
        egui::Modal::new(egui::Id::unique("hinweis")).show(ui.ctx(), |ui| {
            ui.set_width(tw(420.0, 520.0));
            ui.heading(&titel);
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .max_height(tw(360.0, 420.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(&text).size(tw(12.0, 15.0)));
                });
            ui.add_space(12.0);
            if ui
                .add_sized(
                    [ui.available_width(), tw(26.0, 46.0)],
                    egui::Button::new(RichText::new(tr("Schließen", "Close")).strong()),
                )
                .clicked()
            {
                zu = true;
            }
        });
        if zu {
            self.hinweis = None;
        }
    }

    fn kv_label_w() -> f32 {
        tw(Self::KV_LABEL_W, Self::KV_LABEL_W_TOUCH)
    }

    /// Wie [`Self::kv`], aber mit einem (i) hinter dem Wert.
    ///
    /// Schlichtes ASCII mit Absicht. ⓘ (U+24D8) fehlt in den
    /// Schriften, die eframe mitbringt, und wurde als leeres Kaestchen
    /// gezeichnet; ℹ (U+2139) kommt aus der Emoji-Schrift und wird
    /// deshalb als blaues Bildchen gezeichnet, das keine Farbangabe
    /// annimmt -- neben den grauen Beschriftungen sah das aus wie eine
    /// Statusanzeige. "(i)" nimmt die gedaempfte Farbe an und ist in
    /// jeder Schrift vorhanden.
    ///
    /// Ohne das Zeichen ist nicht zu sehen, dass hinter der Zahl eine
    /// Erklaerung steckt -- ein Hinweisfeld, das nur beim Zeigen
    /// erscheint, findet niemand, der nicht zufaellig darueberfaehrt.
    /// Die Antwort gilt fuer die ganze Zelle, damit im Touch-Modus ein
    /// Tippen daneben auch zaehlt.
    fn kv_info(ui: &mut Ui, w: f32, k: &str, v: &str) -> egui::Response {
        let hoehe = tw(15.0, 26.0);
        let r = ui.allocate_ui_with_layout(
            egui::vec2(w, hoehe),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(w);
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(Self::kv_label_w(), hoehe),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(Self::kv_label_w());
                        ui.label(RichText::new(k).color(muted()).size(tw(10.0, 13.0)));
                    },
                );
                ui.label(RichText::new(v).size(tw(11.0, 17.0)).strong());
                ui.label(RichText::new("(i)").color(muted()).size(tw(9.0, 12.0)));
            },
        );
        r.response.interact(egui::Sense::click())
    }

    fn kv(ui: &mut Ui, w: f32, k: &str, v: &str) -> egui::Response {
        let hoehe = tw(15.0, 26.0);
        ui.allocate_ui_with_layout(
            egui::vec2(w, hoehe),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(w);
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(Self::kv_label_w(), hoehe),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(Self::kv_label_w());
                        ui.label(RichText::new(k).color(muted()).size(tw(10.0, 13.0)));
                    },
                );
                ui.label(RichText::new(v).size(tw(11.0, 17.0)).strong())
            },
        )
        .inner
    }

    /// Eine kleine Plakette mit Punkt, etwa „entlädt".
    fn pill(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
        egui::Frame::new()
            .fill(color.gamma_multiply(0.18))
            .corner_radius(9)
            .inner_margin(egui::Margin::symmetric(7, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("\u{25cf}").color(color).size(8.0));
                    ui.label(RichText::new(text).color(color).size(11.0));
                });
            })
            .response
    }

    /// Der Spannungsverlauf des laufenden Durchgangs als schmale Linie.
    ///
    /// Bewusst ohne Achsen: die Linie soll auf einen Blick zeigen, ob die
    /// Zelle faellt, steht oder einbricht. Die Zahlen stehen daneben.
    fn sparkline(
        ui: &mut Ui,
        curve: &[crate::sampler::CurvePoint],
        color: Color32,
        h: f32,
    ) -> egui::Response {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
        ui.painter().rect_filled(rect, 5, track_fill());

        if curve.len() < 2 {
            return resp;
        }
        // Nur das jüngste Stück: bei stundenlangen Läufen ginge der
        // Verlauf der letzten Minuten sonst in der Breite unter.
        let pts = &curve[curve.len().saturating_sub(240)..];
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in pts {
            lo = lo.min(p.u_v);
            hi = hi.max(p.u_v);
        }
        if !lo.is_finite() || !hi.is_finite() {
            return resp;
        }
        let span = (hi - lo).max(0.002);
        let inner = rect.shrink(3.0);
        let n = (pts.len() - 1).max(1) as f32;
        let line: Vec<egui::Pos2> = pts
            .iter()
            .enumerate()
            .map(|(k, p)| {
                egui::pos2(
                    inner.left() + inner.width() * (k as f32 / n),
                    inner.bottom() - inner.height() * ((p.u_v - lo) / span) as f32,
                )
            })
            .collect();
        ui.painter()
            .add(egui::Shape::line(line, egui::Stroke::new(1.6, color)));
        resp
    }

    /// Erklaert, warum der Zaehler des Geraets eine andere Zahl zeigt.
    ///
    /// Der Unterschied hat zwei Ursachen, die nichts miteinander zu tun
    /// haben, und beide verwirren, solange sie nicht dastehen: der
    /// andere Nullpunkt und ein gleichbleibender Faktor.
    fn counter_hint(eigen: f64, geraet: f64, einheit: &str, entladen: bool) -> String {
        let vz = if entladen && eigen > 0.05 { "-" } else { "" };
        let vzg = if entladen && geraet > 0.5 { "-" } else { "" };
        let mut t = tf!(
            "Eigene Rechnung {vz}{eigen:.1} {einheit}, \
             Gerät zeigt {vzg}{geraet:.0} {einheit}.", "Calculated here: {vz}{eigen:.1} {einheit}, device shows {vzg}{geraet:.0} {einheit}."
        );
        if eigen > 0.5 {
            t.push_str(&tf!(" Das sind {:.0} %.", " That is {:.0} %.", 100.0 * geraet / eigen));
        }
        t.push_str(
            tr("\n\nDrei Gründe, warum das auseinandergeht:\n\n\
             1. Anderer Nullpunkt. Der Zähler des Geräts läuft ab dem Moment, \
             in dem das Gerät den Durchgang begonnen hat, nicht ab dem Start \
             der Aufzeichnung. Fing die Aufzeichnung später an, steht dort mehr.\n\n\
             2. Das Gerät zählt niedriger. Auch bei gleichem Start kommt es \
             auf rund 9 % weniger Kapazität, als die Integration seiner \
             eigenen gemeldeten Ströme ergibt. Über vier vergleichbare \
             Durchgänge lag das Verhältnis bei 0,9102, 0,9102, 0,9103 und \
             0,9113 — nah beieinander, aber kein einziger fester Faktor: \
             rechnet man zurück, schließen sich die Werte gegenseitig aus. \
             Der Unterschied lässt sich also nicht herausrechnen, und \
             deshalb zeigt diese Anzeige die Zahl, die das Gerät überträgt, \
             statt einer umgerechneten. Das Gerät schneidet seine Zähler \
             ausserdem ab, statt zu runden.\n\n\
             3. Bei der Energie kommt hinzu, dass das Gerät offenbar mit der \
             Spannung an der Last rechnet, also abzüglich des Abfalls am \
             Innenwiderstand. Diese Anzeige nimmt die Spannung, die das Gerät \
             meldet — das ist die Energie, welche die Zelle abgibt, nicht die, \
             welche an der Last ankommt.\n\n\
             Spannung und Strom sind am Display des Geräts gegengeprüft und \
             stimmen mit dem überein, was hier steht. Die Abweichung liegt \
             also im Zähler des Geräts, nicht in dieser Rechnung.", "\n\nThree reasons why the two differ:\n\n1. Different zero point. The device's counter runs from the moment the device started the pass, not from the start of the recording. If the recording began later, the device shows more.\n\n2. The device counts low. Even with the same start it arrives at about 9 % less capacity than integrating the currents it reports itself. Over four comparable passes the ratio was 0.9102, 0.9102, 0.9103 and 0.9113 — close together, but not one fixed factor: calculating backwards, the values rule each other out. The difference therefore cannot be corrected for, which is why this display shows the number the device transmits rather than a converted one. The device also truncates its counters instead of rounding them.\n\n3. For energy, the device apparently also uses the voltage at the load, i.e. minus the drop across the internal resistance. This display uses the voltage the device reports — that is the energy the cell delivers, not the energy that arrives at the load.\n\nVoltage and current were checked against the device's display and match what is shown here. The deviation is therefore in the device's counter, not in this calculation."),
        );
        t
    }

    /// Ein flacher Fortschrittsbalken.
    fn gauge(ui: &mut Ui, frac: f32, color: Color32, h: f32) -> egui::Response {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
        ui.painter().rect_filled(rect, h / 2.0, track_fill());
        let filled = rect.width() * frac.clamp(0.0, 1.0);
        if filled > 1.0 {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, egui::vec2(filled, rect.height())),
                h / 2.0,
                color,
            );
        }
        resp
    }

    // -- Ergebnisse ----------------------------------------------------

    fn results_tab(&mut self, ui: &mut Ui) {
        let (slots, cutoffs) = {
            let st = self.sampler.state.lock().unwrap();
            (st.slots.clone(), st.effective_cutoffs())
        };
        let results: Vec<export::SlotResult> = slots
            .iter()
            .flat_map(|s| s.results.iter().cloned())
            .collect();

        ui.horizontal(|ui| {
            ui.heading(tr("Ergebnisse", "Results"));
            ui.label(
                RichText::new(tf!(
                    "{} abgeschlossene Durchgänge", "{} finished passes",
                    results.len()
                ))
                .color(muted())
                .size(11.0),
            );
        });
        ui.label(
            RichText::new(
                tr("Ein Durchgang endet, wenn das Gerät umschaltet — nicht bei einer Spannung. \
                 Die Schwellen sind reine Auswertung.", "A pass ends when the device switches over — not at a certain voltage. The thresholds are evaluation only."),
            )
            .color(muted())
            .size(11.0),
        );
        ui.add_space(8.0);

        if results.is_empty() {
            egui::Frame::new()
                .fill(card_fill())
                .stroke(egui::Stroke::new(1.0, card_stroke()))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(16, 20))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(tr("Noch keine abgeschlossenen Durchgänge", "No finished passes yet"))
                                .strong()
                                .size(14.0),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                tr("Hier steht ein Eintrag, sobald das Gerät einen Schacht \
                                 umschaltet oder die Aufzeichnung beendet wird. Bis dahin \
                                 laufen die Zahlen im Reiter „Live\".", "An entry appears here as soon as the device switches a slot over or the recording is stopped. Until then the numbers run in the \"Live\" tab."),
                            )
                            .color(muted())
                            .size(11.0),
                        );
                    });
                });
            return;
        }

        let mut want_export = false;
        let mut want_clipboard = false;
        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("results")
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for h in [
                        tr("Kürzel", "Label"),
                        tr("Schacht", "Slot"),
                        tr("Art", "Type"),
                        tr("Start-U", "Start V"),
                        tr("End-U", "End V"),
                        "mAh",
                        "mWh",
                        tr("Laufzeit", "Runtime"),
                        "Ri (mΩ)",
                    ] {
                        ui.label(RichText::new(h).color(muted()).size(11.0).strong());
                    }
                    // Dieselbe Einstellung wie auf der Karte: zwei
                    // weitere Spalten mit dem, was das Geraet gezaehlt
                    // hat.
                    if self.cfg.show_device_counter {
                        for h in [tr("mAh Gerät", "mAh device"), tr("mWh Gerät", "mWh device")] {
                            ui.label(
                                RichText::new(h).color(muted()).size(11.0).strong(),
                            )
                            .on_hover_text(
                                tr("Der Zähler des Geräts, wie er übertragen wird — nicht \
                                 umgerechnet. Er liegt rund 9 % unter der eigenen \
                                 Rechnung; die Spalten mAh und mWh links erklären das \
                                 beim Zeigen.", "The device's own counter as transmitted — not converted. It is about 9 % below the value calculated here; hovering over the mAh and mWh columns on the left explains why."),
                            );
                        }
                    }
                    for c in &cutoffs {
                        ui.label(
                            RichText::new(format!("mAh @{c:.2} V"))
                                .color(muted())
                                .size(11.0)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format!("mWh @{c:.2} V"))
                                .color(muted())
                                .size(11.0)
                                .strong(),
                        );
                    }
                    ui.label(RichText::new(tr("Ende", "End")).color(muted()).size(11.0).strong());
                    ui.end_row();

                    for r in &results {
                        let color = SLOT_COLORS[r.slot as usize % SLOT_COLORS.len()];
                        let label = if r.label.is_empty() {
                            "–".to_string()
                        } else {
                            r.label.clone()
                        };
                        ui.label(RichText::new(label).color(color));
                        ui.label(format!("{}", r.slot + 1));
                        ui.label(
                            RichText::new(if r.discharging { tr("entladen", "discharged") } else { tr("geladen", "charged") })
                                .color(if r.discharging { SLOT_COLORS[0] } else { warn_color() }),
                        )
                        .on_hover_text(if r.discharging {
                            tr("Die Schwellen rechts gelten für diesen Durchgang.", "The thresholds on the right apply to this pass.")
                        } else {
                            tr("Beim Laden steigt die Spannung. Eine Endspannung auszuwerten \
                             ergäbe dabei keinen Sinn, deshalb stehen dort Striche.", "Voltage rises while charging. Evaluating an end voltage would make no sense there, hence the dashes.")
                        });
                        ui.label(format!("{:.3} V", r.u_start_v));
                        ui.label(format!("{:.3} V", r.u_end_v));
                        // Wie auf der Karte und wie am Geraet: beim
                        // Entladen mit Minus. Der Export bleibt beim
                        // Betrag, dort steht die Richtung in einer
                        // eigenen Spalte.
                        // Steckt eine Messluecke in der Zahl, muss man
                        // das sehen, ohne erst die CSV zu oeffnen.
                        //
                        // Das Zeichen gehoert in *dieselbe* Zelle: Die
                        // Tabelle ist ein Raster mit fester Spaltenzahl,
                        // ein zusaetzliches Feld haette in genau den
                        // betroffenen Zeilen alle folgenden Spalten um
                        // eins verschoben -- die mWh waeren unter
                        // "Laufzeit" gelandet.
                        let luecke = {
                            let mut sagen = Vec::new();
                            if r.skipped_s >= 1.0 {
                                sagen.push(tf!(
                                    "{:.0} s Messlücke nicht mitgerechnet — das Gerät lief in \
                                     der Zeit nicht.", "{:.0} s gap not counted — the device was not running during that time.",
                                    r.skipped_s
                                ));
                            }
                            if r.caught_up_s >= 1.0 {
                                sagen.push(tf!(
                                    "{:.0} s nach der Laufzeit des Geräts ergänzt — die Uhr \
                                     des Rechners stand.", "{:.0} s added from the device's own timer — the computer's clock had stopped.",
                                    r.caught_up_s
                                ));
                            }
                            sagen.join("\n")
                        };
                        let mah_text = Self::mit_vorzeichen(r.mah, r.discharging);
                        if luecke.is_empty() {
                            ui.label(mah_text);
                        } else {
                            ui.label(RichText::new(format!("⚠ {mah_text}")).color(warn_color()))
                                .on_hover_text(&luecke);
                        }
                        ui.label(Self::mit_vorzeichen(r.mwh, r.discharging));
                        ui.label(r.runtime_hms());
                        ui.label(if r.resistance_mohm > 0 {
                            r.resistance_mohm.to_string()
                        } else {
                            "–".into()
                        })
                        .on_hover_text(resistance_hint());
                        if self.cfg.show_device_counter {
                            let vz = |w: i64| {
                                if r.discharging && w > 0 {
                                    format!("-{w}")
                                } else {
                                    w.to_string()
                                }
                            };
                            ui.label(vz(i64::from(r.dev_capacity_mah)));
                            ui.label(vz(i64::from(r.dev_energy_mwh)));
                        }
                        for c in &cutoffs {
                            match r.cutoff(*c) {
                                Some(cr) => {
                                    let col = if cr.extrapolated {
                                        est_color()
                                    } else {
                                        ui.visuals().text_color()
                                    };
                                    ui.label(
                                        RichText::new(Self::mit_vorzeichen(
                                            cr.mah,
                                            r.discharging,
                                        ))
                                        .color(col),
                                    )
                                        .on_hover_text(gespeichert(&cr.note));
                                    ui.label(
                                        RichText::new(Self::mit_vorzeichen(
                                            cr.mwh,
                                            r.discharging,
                                        ))
                                        .color(col),
                                    )
                                        .on_hover_text(gespeichert(&cr.note));
                                }
                                None => {
                                    ui.label("–");
                                    ui.label("–");
                                }
                            }
                        }
                        ui.label(RichText::new(gespeichert(&r.finish_reason)).size(11.0))
                            .on_hover_text(tf!(
                                "Zum Vergleich die Zähler des Geräts: {} mAh / {} mWh.\n\
                                 Sie sind ganzzahlig und damit grob aufgelöst.", "For comparison, the device's counters: {} mAh / {} mWh.\nThey are whole numbers and therefore coarse.",
                                r.dev_capacity_mah, r.dev_energy_mwh
                            ));
                        ui.end_row();
                    }
                });

            ui.add_space(10.0);
            ui.label(
                RichText::new(
                    tr("Werte in Violett liegen unterhalb des gemessenen Bereichs und sind \
                     hochgerechnet, nicht gemessen. Zeiger darüber halten zeigt die Begründung.", "Values in purple lie below the measured range and are extrapolated, not measured. Hover over them to see why."),
                )
                .color(muted())
                .size(11.0),
            );
            ui.label(
                RichText::new(
                    tr("Eine Schwellenspalte kann kleiner sein als die Spalte mAh, auch wenn \
                     die Endspannung genau der Schwelle entspricht.", "A threshold column can be smaller than the mAh column, even if the end voltage exactly matches the threshold."),
                )
                .color(muted())
                .size(11.0),
            )
            .on_hover_text(
                tr("Die Schwelle zählt bis zu dem Punkt, an dem die Spannung sie unter Last \
                 zum ersten Mal erreicht -- also das Ergebnis eines reinen \
                 Konstantstrom-Tests.\n\n\
                 Das Gerät hört dort aber nicht auf: es hält die Zelle auf der \
                 Endspannung und nimmt den Strom zurück. Was in diesem Nachlauf noch \
                 herauskommt, steht in der Spalte mAh, nicht in der Schwellenspalte.\n\n\
                 Beim Lauf vom 16.12.2026 waren das 841,9 mAh bis zum Erreichen von \
                 0,90 V und 860,2 mAh einschließlich Nachlauf -- gut zwei Prozent.", "The threshold counts up to the point where the voltage first reaches it under load -- the result of a pure constant-current test.\n\nBut the device does not stop there: it holds the cell at the end voltage and reduces the current. Whatever still comes out in that tail is in the mAh column, not in the threshold column.\n\nIn the run of 2026-12-16 that was 841.9 mAh up to reaching 0.90 V and 860.2 mAh including the tail -- a good two percent."),
            );

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Ergebnisse woanders speichern …", "Save results elsewhere …")).clicked() {
                    want_export = true;
                }
                if ui
                    .button(tr("In die Zwischenablage", "To clipboard"))
                    .on_hover_text(
                        tr("Die Tabelle als Text mit Tabulatoren — so lässt sie sich direkt                          in eine Tabellenkalkulation einfügen.", "The table as tab-separated text — it can be pasted directly into a spreadsheet."),
                    )
                    .clicked()
                {
                    want_clipboard = true;
                }
            });
        });

        if want_export {
            self.export_results(&results, &cutoffs);
        }
        if want_clipboard {
            let text = Self::results_as_text(&results, &cutoffs, self.cfg.decimal_comma);
            ui.ctx().copy_text(text);
            self.status = Some(tr("Ergebnisse in der Zwischenablage", "Results copied to clipboard").into());
        }
    }

    /// Die Ergebnistabelle als Text mit Tabulatoren.
    ///
    /// Tabulatoren statt Semikolon: so landet sie beim Einfuegen direkt in
    /// getrennten Spalten, ohne Umweg ueber einen Importdialog.
    fn results_as_text(
        results: &[export::SlotResult],
        cutoffs: &[f64],
        comma: bool,
    ) -> String {
        let num = |v: String| {
            if comma {
                v.replace('.', ",")
            } else {
                v
            }
        };
        let mut head = vec![
            tr("Kürzel", "Label").to_string(),
            tr("Schacht", "Slot").into(),
            tr("Art", "Type").into(),
            tr("Start-U", "Start V").into(),
            tr("End-U", "End V").into(),
            "mAh".into(),
            "mWh".into(),
            tr("Laufzeit", "Runtime").into(),
            "Ri (mΩ)".into(),
        ];
        for c in cutoffs {
            head.push(format!("mAh @{c:.2} V"));
            head.push(format!("mWh @{c:.2} V"));
        }
        head.push(tr("Ende", "End").into());

        let mut out = head.join("\t");
        out.push('\n');
        // Ein Tabulator im Kuerzel wuerde beim Einfuegen in die Tabelle
        // alle folgenden Spalten um eins verschieben -- in TSV gibt es
        // keine Anfuehrungszeichen, die das auffangen. Ein eingefuegtes
        // Kuerzel aus einer anderen Tabelle bringt so etwas leicht mit.
        let flach = |t: &str| {
            t.replace(['\t', '\n', '\r'], " ")
        };
        for r in results {
            let mut row = vec![
                flach(&r.label),
                (r.slot + 1).to_string(),
                if r.discharging { tr("entladen", "discharged") } else { tr("geladen", "charged") }.to_string(),
                num(format!("{:.3}", r.u_start_v)),
                num(format!("{:.3}", r.u_end_v)),
                num(format!("{:.1}", r.mah)),
                num(format!("{:.1}", r.mwh)),
                r.runtime_hms(),
                r.resistance_mohm.to_string(),
            ];
            for c in cutoffs {
                match r.cutoff(*c) {
                    Some(cr) => {
                        row.push(num(format!("{:.1}", cr.mah)));
                        row.push(num(format!("{:.1}", cr.mwh)));
                    }
                    None => {
                        row.push(String::new());
                        row.push(String::new());
                    }
                }
            }
            row.push(gespeichert(&r.finish_reason));
            out.push_str(&row.join("\t"));
            out.push('\n');
        }
        out
    }

    fn export_results(&mut self, results: &[export::SlotResult], cutoffs: &[f64]) {
        // Im Browser gibt es weder Dateidialog noch Dateisystem.
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (results, cutoffs);
            self.status = Some(tr("Die Demo im Browser kann keine Dateien schreiben.", "The browser demo cannot write files.").into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.export_results_nativ(results, cutoffs);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export_results_nativ(&mut self, results: &[export::SlotResult], cutoffs: &[f64]) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let report = {
            let st = self.sampler.state.lock().unwrap();
            RunReport {
                run_id: st.run.as_ref().map(|r| r.id.clone()).unwrap_or_default(),
                note: st.run.as_ref().map(|r| r.note.clone()).unwrap_or_default(),
                started: st
                    .run
                    .as_ref()
                    .map(|r| r.started.clone())
                    .unwrap_or_default(),
                device_model: st.info.model.clone(),
                device_name: st.info.name.clone(),
                app_version: st.info.app_version.clone(),
                studio_version: export::STUDIO_VERSION.to_string(),
                cutoff_v: st.cutoff_v,
                cutoffs: cutoffs.to_vec(),
                results: results.to_vec(),
            }
        };
        self.status = match export::write_report(&dir, &report, self.cfg.decimal_comma) {
            Ok(()) => Some(tf!(
                "Ergebnisse und {} Messreihen nach {} geschrieben", "Results and {} sample series written to {}",
                results.iter().filter(|r| !r.reihe.is_empty()).count(),
                export::pfad_kurz(&dir)
            )),
            Err(e) => Some(tf!("Speichern schlug fehl: {e}", "Saving failed: {e}")),
        };
    }

    // -- Vergleich -----------------------------------------------------

    fn compare_tab(&mut self, ui: &mut Ui) {
        self.loesch_rueckfrage(ui);
        self.umbenennen_dialog(ui);

        // Die Liste steht in einer eigenen Flaeche links, nicht in einer
        // Spalte innerhalb einer waagerechten Anordnung. Das war der
        // Grund, warum die Laeufe frueher als eine einzige lange Zeile
        // quer ueber das Fenster liefen: ein Scrollbereich uebernimmt die
        // Richtung seiner Umgebung, und die war waagerecht.
        egui::Panel::left("vergleich_liste")
            .resizable(true)
            .default_size(258.0)
            .size_range(190.0..=420.0)
            .show(ui, |ui| self.run_sidebar(ui));

        self.compare_plot(ui);
    }

    /// Die Liste der gespeicherten Laeufe, nach Tagen gruppiert.
    fn run_sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.heading(tr("Läufe", "Runs"));
            ui.label(
                RichText::new(format!("{}", self.run_list.len()))
                    .color(muted())
                    .size(12.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("\u{21bb}")
                    .on_hover_text(tr("Liste neu einlesen", "Reload the list"))
                    .clicked()
                {
                    self.refresh_runs();
                }
            });
        });

        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.run_filter)
                .hint_text(tr("suchen \u{2026}", "search \u{2026}"))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);

        let treffer: Vec<export::RunKurz> = {
            let f = self.run_filter.trim().to_lowercase();
            self.run_list
                .iter()
                .filter(|r| {
                    f.is_empty()
                        || r.id.to_lowercase().contains(&f)
                        || r.notiz.to_lowercase().contains(&f)
                })
                .cloned()
                .collect()
        };

        let mut toggled = false;
        let mut loeschen: Option<String> = None;
        let mut umbenennen_von: Option<String> = None;

        egui::ScrollArea::vertical()
            .id_salt("runlist")
            .auto_shrink([false, false])
            // Darunter stehen zwei Knopfzeilen, im Fingermodus hoehere.
            .max_height(ui.available_height() - tw(64.0, 116.0))
            .show(ui, |ui| {
                if self.run_list.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(tr("Noch keine gespeicherten Läufe.", "No saved runs yet."))
                            .color(muted())
                            .size(12.0),
                    );
                    return;
                }
                if treffer.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(tr("Kein Lauf passt zur Suche.", "No run matches the search."))
                            .color(muted())
                            .size(12.0),
                    );
                    return;
                }

                let mut letzter_tag = String::new();
                for r in &treffer {
                    if r.tag != letzter_tag {
                        if !letzter_tag.is_empty() {
                            ui.add_space(8.0);
                        }
                        ui.label(
                            RichText::new(Self::tag_text(&r.tag))
                                .color(muted())
                                .size(10.0)
                                .strong(),
                        );
                        ui.add_space(2.0);
                        letzter_tag = r.tag.clone();
                    }

                    let gewaehlt = self.selected_runs.contains(&r.id);
                    let (klick, weg, umben) = Self::run_row(ui, r, gewaehlt);
                    if klick {
                        if gewaehlt {
                            self.selected_runs.retain(|x| x != &r.id);
                        } else {
                            self.selected_runs.push(r.id.clone());
                        }
                        toggled = true;
                    }
                    if weg {
                        loeschen = Some(r.id.clone());
                    }
                    if umben {
                        umbenennen_von = Some(r.id.clone());
                    }
                }
            });

        if let Some(id) = loeschen {
            self.delete_candidates = self.ohne_aktiven(vec![id]);
        }
        if let Some(id) = umbenennen_von {
            // Denselben Bericht schreibt waehrend eines Laufs auch der
            // Messthread nach jedem fertigen Schacht -- er wuerde das
            // eben Eingetippte wortlos ueberschreiben.
            if self.aktiver_lauf().as_deref() == Some(id.as_str()) {
                self.status = Some(tf!(
                    "{id} wird gerade aufgezeichnet. Das Kürzel lässt sich oben \
                     am Schacht eintragen, nicht hier.", "{id} is being recorded right now. Enter the label at the slot above, not here."
                ));
            } else {
                self.umbenennen_oeffnen(&id);
            }
        }

        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !self.selected_runs.is_empty(),
                    egui::Button::new(RichText::new(tr("Auswahl leeren", "Clear selection")).size(11.0)),
                )
                .clicked()
            {
                self.selected_runs.clear();
                toggled = true;
            }
            if ui
                .add_enabled(
                    !self.selected_runs.is_empty(),
                    egui::Button::new(
                        RichText::new(tr("Auswahl löschen", "Delete selected"))
                            .size(11.0)
                            .color(bad_color()),
                    ),
                )
                .on_hover_text(tr("Alle angehakten Läufe löschen", "Delete all ticked runs"))
                .clicked()
            {
                // Dieselbe Rueckfrage wie beim einzelnen Lauf, nur mit
                // mehreren Kennungen darin.
                let auswahl = self.selected_runs.clone();
                self.delete_candidates = self.ohne_aktiven(auswahl);
            }
            if ui
                .button(RichText::new(tr("Ordner", "Folder")).size(11.0))
                .on_hover_text(tr("Den Ordner mit den gespeicherten Läufen öffnen", "Open the folder with the saved runs"))
                .clicked()
            {
                ordner_zeigen(&mut self.status, &self.runs_dir);
            }
        });
        if ui
            .add_enabled(
                !self.selected_runs.is_empty(),
                egui::Button::new(RichText::new(tr("Messreihen erzeugen", "Create sample series")).size(11.0)),
            )
            .on_hover_text(
                tr("Für die angehakten Läufe: je Durchgang eine CSV mit einem Messpunkt \
                 alle zehn Sekunden, abgelegt im Ordner des Laufs. Nötig nur bei \
                 Läufen aus älteren Fassungen, neue haben sie schon.", "For the ticked runs: one CSV per pass with one sample every ten seconds, stored in the run's folder. Only needed for runs from older versions, new ones already have them."),
            )
            .clicked()
        {
            self.messreihen_nachtragen();
        }

        if toggled {
            self.reload_comparison();
        }
    }

    fn messreihen_nachtragen(&mut self) {
        // Der laufende Lauf bekommt seine Reihen von selbst.
        let laeufe = self.ohne_aktiven(self.selected_runs.clone());
        let mut geschrieben = 0;
        let mut fehler = Vec::new();
        for id in &laeufe {
            match crate::messreihe::nachtragen(&self.runs_dir, id, self.cfg.decimal_comma) {
                Ok(0) => fehler.push(tf!("{id}: keine passenden Messwerte", "{id}: no matching samples")),
                Ok(n) => geschrieben += n,
                Err(e) => fehler.push(format!("{id}: {e}")),
            }
        }
        self.status = Some(tf!("{geschrieben} Messreihen geschrieben", "{geschrieben} sample series written"));
        if !fehler.is_empty() {
            self.compare_error = Some(fehler.join("\n"));
        }
    }

    /// Eine Zeile der Laufliste. Gibt zurueck, ob sie angeklickt und ob
    /// das Loeschzeichen getroffen wurde.
    /// Eine Zeile der Laufliste.
    ///
    /// Zurueck kommt: angeklickt, Loeschzeichen getroffen, Stift
    /// getroffen.
    fn run_row(
        ui: &mut Ui,
        r: &export::RunKurz,
        gewaehlt: bool,
    ) -> (bool, bool, bool) {
        let mut klick = false;
        let mut weg = false;
        let mut umbenennen = false;
        // Wo die beiden Zeichen rechts liegen.
        //
        // Die ganze Zeile ist anklickbar, und ihre Trefferflaeche wird
        // nach dem Knopf angemeldet -- bei egui gewinnt dann die spaetere.
        // Der Klick auf das Kreuz landete so in der Zeile und waehlte den
        // Lauf aus, statt die Rueckfrage zu oeffnen. Deshalb wird die
        // Zeigerposition zusaetzlich gegen die Flaeche des Kreuzes
        // geprueft, statt sich auf die Reihenfolge zu verlassen.
        let mut x_rect: Option<egui::Rect> = None;
        let mut stift_rect: Option<egui::Rect> = None;

        let rahmen = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(7, 5))
            .corner_radius(6)
            .fill(if gewaehlt {
                ui.visuals().selection.bg_fill.linear_multiply(0.30)
            } else {
                Color32::TRANSPARENT
            });

        let antwort = rahmen
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    // Das Haekchen zeigt nur an; geklickt wird die ganze
                    // Zeile. Ein 13 Punkte grosses Kaestchen zu treffen
                    // ist unnoetig fummelig.
                    ui.label(
                        RichText::new(if gewaehlt { "\u{2611}" } else { "\u{2610}" })
                            .size(13.0)
                            .color(if gewaehlt {
                                ui.visuals().selection.stroke.color
                            } else {
                                muted()
                            }),
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(&r.zeit).size(12.0).strong());
                        let unten = if !r.vollstaendig {
                            RichText::new(tr("unvollständig", "incomplete"))
                                .size(10.0)
                                .color(warn_color())
                        } else if r.schaechte == 0 {
                            RichText::new(tr("ohne Ergebnis", "no result")).size(10.0).color(muted())
                        } else {
                            RichText::new(format!(
                                "{} {} · {:.0} mAh",
                                r.schaechte,
                                if r.schaechte == 1 { tr("Schacht", "slot") } else { tr("Schächte", "slots") },
                                r.mah_gesamt
                            ))
                            .size(10.0)
                            .color(muted())
                        };
                        ui.label(unten);
                        if !r.notiz.is_empty() {
                            ui.label(
                                RichText::new(&r.notiz)
                                    .size(10.0)
                                    .italics()
                                    .color(muted()),
                            );
                        }
                    });
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            // Etwas groesser als das Zeichen, damit es
                            // sich ohne Zielen treffen laesst.
                            let r = ui.add_sized(
                                [tw(24.0, 44.0), tw(24.0, 44.0)],
                                egui::Button::new(
                                    RichText::new("\u{2715}").size(12.0).color(muted()),
                                )
                                .frame(false),
                            );
                            x_rect = Some(r.rect);
                            if r.on_hover_text(tr("Diesen Lauf löschen", "Delete this run")).clicked() {
                                weg = true;
                            }
                            let st = ui.add_sized(
                                [tw(24.0, 44.0), tw(24.0, 44.0)],
                                egui::Button::new(
                                    RichText::new("\u{270e}").size(tw(13.0, 19.0)).color(muted()),
                                )
                                .frame(false),
                            );
                            stift_rect = Some(st.rect);
                            if st
                                .on_hover_text(tr("Kürzel und Notiz nachtragen", "Add label and note"))
                                .clicked()
                            {
                                umbenennen = true;
                            }
                        },
                    );
                });
            })
            .response;

        let treffer = antwort.interact(egui::Sense::click());
        let zeiger = ui.ctx().pointer_interact_pos();
        let drin = |rect: Option<egui::Rect>| {
            zeiger.zip(rect).is_some_and(|(p, r)| r.contains(p))
        };
        if treffer.clicked() {
            if drin(x_rect) {
                weg = true;
            } else if drin(stift_rect) {
                umbenennen = true;
            } else {
                klick = true;
            }
        }
        if treffer.hovered() && !gewaehlt {
            ui.painter().rect_filled(
                antwort.rect,
                6,
                ui.visuals().widgets.hovered.bg_fill.linear_multiply(0.22),
            );
        }
        // Woher der Lauf stammt, ohne die Datei zu oeffnen. Ohne
        // Eintrag stammt er aus der Zeit davor; dann wird nichts
        // behauptet.
        treffer.on_hover_text(if r.studio_version.is_empty() {
            r.id.clone()
        } else {
            format!("{}\nISDT Studio {}", r.id, r.studio_version)
        });
        (klick, weg, umbenennen)
    }

    /// `2026-12-19` wird zu `Heute`, `Gestern` oder einem lesbaren Datum.
    fn tag_text(tag: &str) -> String {
        use chrono::{Datelike, Local, NaiveDate};
        let Ok(d) = NaiveDate::parse_from_str(tag, "%Y-%m-%d") else {
            return tag.to_string();
        };
        let heute = Local::now().date_naive();
        match (heute - d).num_days() {
            0 => tr("Heute", "Today").to_string(),
            1 => tr("Gestern", "Yesterday").to_string(),
            // Im Englischen waere 03.04. nicht eindeutig.
            _ if crate::lang::englisch() => tag.to_string(),
            _ => format!("{:02}.{:02}.{}", d.day(), d.month(), d.year()),
        }
    }

    /// Oeffnet den Dialog zum Nachtragen von Kuerzeln und Notiz.
    fn umbenennen_oeffnen(&mut self, run: &str) {
        match export::load_report(&self.runs_dir, run) {
            Ok(r) => {
                self.rename = Some(Umbenennen {
                    run: run.to_string(),
                    labels: r
                        .results
                        .iter()
                        .enumerate()
                        .map(|(i, x)| {
                            let richtung = if x.discharging { tr("entladen", "discharged") } else { tr("geladen", "charged") };
                            (
                                i,
                                tf!(
                                    "Schacht {} \u{00b7} {richtung} \u{00b7} {:.0} mAh", "Slot {} \u{00b7} {richtung} \u{00b7} {:.0} mAh",
                                    x.slot + 1,
                                    x.mah
                                ),
                                x.label.clone(),
                            )
                        })
                        .collect(),
                    notiz: r.note.clone(),
                    fassung: r.studio_version.clone(),
                });
            }
            Err(e) => {
                // Ohne Bericht gibt es keine Schaechte, denen sich ein
                // Kuerzel zuordnen liesse.
                self.compare_error =
                    Some(tf!("{run} hat keinen Bericht zum Ändern: {e}", "{run} has no report to change: {e}"));
            }
        }
    }

    /// Der Dialog zum Nachtragen von Kuerzeln und Notiz.
    fn umbenennen_dialog(&mut self, ui: &mut Ui) {
        let Some(u) = self.rename.as_mut() else {
            return;
        };
        let run = u.run.clone();
        let mut schliessen = false;
        let mut sichern = false;

        egui::Modal::new(egui::Id::unique("lauf_umbenennen")).show(ui.ctx(), |ui| {
            ui.set_width(420.0);
            ui.heading(tr("Kürzel nachtragen", "Add labels"));
            ui.add_space(2.0);
            ui.label(RichText::new(&run).color(muted()).size(11.0));
            if !u.fassung.is_empty() {
                ui.label(
                    RichText::new(tf!("geschrieben mit ISDT Studio {}", "written with ISDT Studio {}", u.fassung))
                        .color(muted())
                        .size(11.0),
                );
            }
            ui.add_space(10.0);

            if u.labels.is_empty() {
                ui.label(
                    RichText::new(tr("Dieser Lauf hat keine Ergebnisse.", "This run has no results."))
                        .color(muted())
                        .size(12.0),
                );
            }
            for (_, beschriftung, text) in u.labels.iter_mut() {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [180.0, 18.0],
                        egui::Label::new(
                            RichText::new(beschriftung.as_str())
                                .size(11.0)
                                .color(muted()),
                        ),
                    );
                    ui.add(
                        egui::TextEdit::singleline(text)
                            .hint_text(tr("z. B. GG", "e.g. GG"))
                            .char_limit(crate::config::MAX_KUERZEL)
                            .desired_width(200.0),
                    );
                });
            }

            ui.add_space(8.0);
            ui.label(RichText::new(tr("Notiz zum Lauf", "Note for this run")).size(12.0).color(muted()));
            ui.add(
                egui::TextEdit::singleline(&mut u.notiz)
                    .desired_width(f32::INFINITY),
            );

            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    tr("Geändert werden ergebnisse.json, ergebnisse.csv und die \
                     Dateinamen der Messreihen. Die Messwerte selbst bleiben \
                     unberührt.", "This changes ergebnisse.json, ergebnisse.csv and the file names of the sample series. The samples themselves stay untouched."),
                )
                .color(muted())
                .size(11.0),
            );

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Abbrechen", "Cancel")).clicked() {
                    schliessen = true;
                }
                if ui.button(RichText::new(tr("Übernehmen", "Apply")).strong()).clicked() {
                    sichern = true;
                }
            });
        });

        if sichern {
            let (labels, notiz) = {
                let u = self.rename.as_ref().expect("Dialog ist offen");
                (
                    u.labels
                        .iter()
                        .map(|(i, _, t)| (*i, t.clone()))
                        .collect::<Vec<_>>(),
                    u.notiz.clone(),
                )
            };
            match export::rename_run(
                &self.runs_dir,
                &run,
                &labels,
                Some(&notiz),
                self.cfg.decimal_comma,
            ) {
                Ok(()) => {
                    self.refresh_runs();
                    self.reload_comparison();
                    self.status = Some(tf!("{run} geändert", "{run} changed"));
                }
                Err(e) => {
                    self.compare_error = Some(tf!("{run} liess sich nicht ändern: {e}", "{run} could not be changed: {e}"));
                }
            }
            schliessen = true;
        }
        if schliessen {
            self.rename = None;
        }
    }

    /// Mittel und Streuung je Kuerzel ueber die gewaehlten Laeufe.
    fn auswertung(&mut self, ui: &mut Ui) {
        let alle: Vec<export::SlotResult> = self
            .loaded
            .iter()
            .flat_map(|(_, bericht, _)| bericht.results.iter().cloned())
            .collect();

        if alle.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(
                        tr("Keine auswertbaren Ergebnisse in der Auswahl. \
                         Abgebrochene Läufe haben keine.", "No usable results in the selection. Aborted runs have none."),
                    )
                    .color(muted()),
                );
            });
            return;
        }

        let zs = crate::analysis::zusammenfassen(&alle);
        ui.add_space(6.0);
        egui::ScrollArea::both().id_salt("auswertung").show(ui, |ui| {
            egui::Grid::new("auswertung_tabelle")
                .striped(true)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    for h in [
                        tr("Kürzel", "Label"),
                        tr("Richtung", "Direction"),
                        tr("Läufe", "Runs"),
                        "\u{2300} mAh",
                        tr("Streuung", "Spread"),
                        tr("schwächster", "weakest"),
                        tr("stärkster", "strongest"),
                        "\u{2300} mWh",
                        tr("\u{2300} Dauer", "\u{2300} duration"),
                    ] {
                        ui.label(RichText::new(h).strong().size(11.0));
                    }
                    ui.end_row();

                    // Hier ohne Vorzeichen, anders als auf der Karte: die
                    // Tabelle vergleicht Kapazitaeten der Groesse nach,
                    // und mit Minus vor jeder Zahl waere "schwaechster
                    // -1833" groesser als "staerkster -1". Welche
                    // Richtung gilt, steht in der eigenen Spalte.
                    for z in &zs {
                        ui.label(RichText::new(&z.kuerzel).strong());
                        ui.label(
                            RichText::new(if z.entladen { tr("entladen", "discharged") } else { tr("geladen", "charged") })
                                .color(muted())
                                .size(11.0),
                        );
                        ui.label(format!("{}", z.anzahl));
                        ui.label(RichText::new(format!("{:.0}", z.mah_mittel)).strong());
                        // Aus einem einzelnen Lauf laesst sich keine
                        // Streuung bestimmen; dort steht ein Strich und
                        // keine 0.
                        match (z.mah_streuung, z.streuung_prozent()) {
                            (Some(sd), Some(pz)) => {
                                ui.label(format!("\u{00b1} {sd:.0}  ({pz:.1} %)"))
                            }
                            _ => ui.label(
                                RichText::new("\u{2013}")
                                    .color(muted())
                                    .size(11.0),
                            )
                            .on_hover_text(
                                tr("Aus einem einzelnen Lauf lässt sich keine Streuung \
                                 bestimmen. Dafür braucht es mindestens zwei Durchgänge \
                                 mit demselben Kürzel.", "A single run gives no spread. That takes at least two passes with the same label."),
                            ),
                        };
                        ui.label(format!("{:.0}", z.mah_min));
                        ui.label(format!("{:.0}", z.mah_max));
                        ui.label(format!("{:.0}", z.mwh_mittel));
                        ui.label(hms(z.laufzeit_mittel_s));
                        ui.end_row();
                    }
                });

            ui.add_space(10.0);
            ui.label(
                RichText::new(
                    tr("Die Streuung ist die Standardabweichung der Stichprobe. Zwei \
                     Kürzel unterscheiden sich erst dann belastbar, wenn ihre \
                     Mittelwerte weiter auseinanderliegen als die Streuungen breit \
                     sind.", "The spread is the sample standard deviation. Two labels only differ reliably once their means are further apart than the spreads are wide."),
                )
                .color(muted())
                .size(11.0),
            );
        });
    }

    /// Die Rueckfrage vor dem Loeschen.
    /// Nimmt den gerade laufenden Lauf aus einer Loeschauswahl heraus
    /// und sagt, dass und warum.
    fn ohne_aktiven(&mut self, ids: Vec<String>) -> Vec<String> {
        let Some(aktiv) = self.aktiver_lauf() else {
            return ids;
        };
        if !ids.contains(&aktiv) {
            return ids;
        }
        let rest: Vec<String> = ids.into_iter().filter(|x| x != &aktiv).collect();
        self.status = Some(tf!(
            "{aktiv} wird gerade aufgezeichnet und bleibt stehen. Erst die \
             Aufzeichnung beenden.", "{aktiv} is being recorded right now and is left alone. Stop the recording first."
        ));
        rest
    }

    /// Die Kennung des Laufs, der gerade aufgezeichnet wird.
    ///
    /// Sein Ordner ist in Benutzung: unter Windows haengt die offene
    /// messwerte.csv, und remove_dir_all laesst einen halb geleerten
    /// Ordner zurueck; unter Linux und macOS geht das Loeschen durch
    /// und der Schreiber fuellt stundenlang eine Datei, die es nicht
    /// mehr gibt. Beides endet ohne Messdaten.
    #[cfg(not(target_arch = "wasm32"))]
    fn aktiver_lauf(&self) -> Option<String> {
        let st = self.sampler.state.lock().unwrap();
        st.run.as_ref().map(|r| r.id.clone())
    }

    #[cfg(target_arch = "wasm32")]
    fn aktiver_lauf(&self) -> Option<String> {
        None
    }

    fn loesch_rueckfrage(&mut self, ui: &mut Ui) {
        if self.delete_candidates.is_empty() {
            return;
        }
        let ids = self.delete_candidates.clone();
        let anzahl = ids.len();
        let mut schliessen = false;
        let mut jetzt_loeschen = false;

        egui::Modal::new(egui::Id::unique("lauf_loeschen")).show(ui.ctx(), |ui| {
            ui.set_width(380.0);
            if anzahl == 1 {
                ui.heading(tr("Lauf löschen?", "Delete run?"));
            } else {
                ui.heading(tf!("{anzahl} Läufe löschen?", "Delete {anzahl} runs?"));
            }
            ui.add_space(6.0);

            if anzahl == 1 {
                ui.label(&ids[0]);
            } else {
                // Bei vielen Laeufen ist die Zahl allein zu wenig: wer
                // loescht, will sehen, was weg ist. Die Liste bleibt
                // trotzdem im Rahmen.
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for id in &ids {
                            ui.label(RichText::new(id).size(12.0));
                        }
                    });
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new(if anzahl == 1 {
                    tr("Der ganze Ordner mit Messwerten und Ergebnissen wird gelöscht. \
                     Das lässt sich nicht rückgängig machen; die Dateien gehen nicht \
                     in den Papierkorb.", "The whole folder with samples and results will be deleted. This cannot be undone; the files do not go to the recycle bin.")
                } else {
                    tr("Alle zugehörigen Ordner mit Messwerten und Ergebnissen werden \
                     gelöscht. Das lässt sich nicht rückgängig machen; die Dateien \
                     gehen nicht in den Papierkorb.", "All folders belonging to these runs, with samples and results, will be deleted. This cannot be undone; the files do not go to the recycle bin.")
                })
                .color(muted())
                .size(12.0),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Abbrechen", "Cancel")).clicked() {
                    schliessen = true;
                }
                let knopf = if anzahl == 1 {
                    tr("Endgültig löschen", "Delete permanently").to_string()
                } else {
                    tf!("Alle {anzahl} endgültig löschen", "Delete all {anzahl} permanently")
                };
                if ui.button(RichText::new(knopf).color(bad_color())).clicked() {
                    jetzt_loeschen = true;
                }
                if anzahl == 1 {
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui.small_button(tr("Ordner zeigen", "Show folder")).clicked() {
                                let ziel = self.runs_dir.join(&ids[0]);
                                ordner_zeigen(&mut self.status, &ziel);
                            }
                        },
                    );
                }
            });
        });

        if jetzt_loeschen {
            let (geloescht, fehler) = export::delete_runs(&self.runs_dir, &ids);
            // Nur die wirklich geloeschten verlieren ihren Haken. Was
            // fehlschlug, bleibt angehakt und laesst sich sofort erneut
            // versuchen, statt in der Liste gesucht werden zu muessen.
            self.selected_runs.retain(|x| !geloescht.contains(x));
            self.refresh_runs();
            self.reload_comparison();

            self.status = Some(match (geloescht.len(), ids.len()) {
                (0, _) => tr("Nichts gelöscht", "Nothing deleted").to_string(),
                (1, 1) => tf!("Lauf {} gelöscht", "Run {} deleted", ids[0]),
                (n, _) => tf!("{n} Läufe gelöscht", "{n} runs deleted"),
            });
            if !fehler.is_empty() {
                self.compare_error = Some(tf!(
                    "{} von {} liessen sich nicht löschen — {}", "{} of {} could not be deleted — {}",
                    fehler.len(),
                    ids.len(),
                    fehler.join("; ")
                ));
            }
            schliessen = true;
        }
        if schliessen {
            self.delete_candidates.clear();
        }
    }

    /// Der Graph rechts neben der Liste.
    fn compare_plot(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            // Ohne diesen Abstand klebt die erste Beschriftung an der
            // Trennlinie zur Liste und wird angeschnitten.
            ui.add_space(8.0);
            ui.selectable_value(&mut self.compare_view, CompareView::Kurven, tr("Kurven", "Curves"));
            ui.selectable_value(
                &mut self.compare_view,
                CompareView::Auswertung,
                tr("Auswertung", "Analysis"),
            );
            ui.separator();
            ui.add_enabled_ui(self.compare_view == CompareView::Kurven, |ui| {
                ui.label(RichText::new(tr("X-Achse:", "X axis:")).color(muted()).size(11.0));
            ui.selectable_value(&mut self.compare_x, XAxis::Capacity, "mAh");
            ui.selectable_value(&mut self.compare_x, XAxis::Energy, "mWh");
            ui.selectable_value(&mut self.compare_x, XAxis::Time, tr("Zeit", "Time"));
            ui.separator();
                if ui
                    .button(tr("Ansicht zurücksetzen", "Reset view"))
                    .on_hover_text(tr("Zeigt wieder alle ausgewählten Kurven vollständig.", "Shows all selected curves in full again."))
                    .clicked()
                {
                    self.compare_reset = true;
                }
                ui.label(
                    RichText::new(
                        tr("Mausrad zoomt · Ziehen verschiebt · rechte Maustaste rahmt ein", "Scroll to zoom · drag to pan · right button to frame an area"),
                    )
                    .color(muted())
                    .size(10.0),
                );
            });
        });

        if let Some(e) = self.compare_error.clone() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.colored_label(bad_color(), e);
                if ui.small_button(tr("ausblenden", "hide")).clicked() {
                    self.compare_error = None;
                }
            });
        }

        if self.selected_runs.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(tr("Links einen oder mehrere Läufe auswählen.", "Select one or more runs on the left."))
                        .color(muted()),
                );
            });
            return;
        }

        if self.compare_view == CompareView::Auswertung {
            self.auswertung(ui);
            return;
        }

        ui.add_space(4.0);
        let compare_x = self.compare_x;
        let reset = std::mem::take(&mut self.compare_reset);
        let loaded = &self.loaded;
        let mut plot = Plot::new("compare")
            .height(ui.available_height().max(120.0))
            .legend(Legend::default())
            .x_axis_label(compare_x.label())
            .y_axis_label(tr("Spannung (V)", "Voltage (V)"))
            .x_axis_formatter(move |m, _| Self::x_achse(compare_x, m.value))
            .label_formatter(move |pos| {
                use egui_plot::HoverPosition;
                Some(match pos {
                    HoverPosition::NearDataPoint {
                        plot_name, position, ..
                    } => format!(
                        "{}\n{}\n{:.3} V",
                        plot_name,
                        Self::x_achse(compare_x, position.x),
                        position.y
                    ),
                    HoverPosition::Elsewhere { position } => format!(
                        "{}\n{:.3} V",
                        Self::x_achse(compare_x, position.x),
                        position.y
                    ),
                })
            })
            .allow_zoom(true)
            // Wie beim Live-Graphen: Mausrad zoomt, es schiebt nicht.
            .allow_scroll(false)
            .allow_drag(true)
            .allow_boxed_zoom(true)
            .min_size(egui::Vec2::new(120.0, 80.0));
        if reset {
            plot = plot.reset();
        }
        plot.show(ui, |pui| {
            let mut ci = 0usize;
            for (run_id, report, curves) in loaded {
                // Welcher Durchgang eines Schachts gerade an der Reihe
                // ist. Vorher stand hier `find`, also immer das *erste*
                // Ergebnis dieses Schachts -- bei zwei Durchgaengen
                // trugen beide Kurven dasselbe Kuerzel und dieselben
                // Werte, obwohl es zwei verschiedene Messungen waren.
                let mut durchgang: std::collections::BTreeMap<u8, usize> = Default::default();
                let mut anzahl: std::collections::BTreeMap<u8, usize> = Default::default();
                for (slot, _) in curves {
                    *anzahl.entry(*slot).or_insert(0) += 1;
                }
                for (slot, pts) in curves {
                    let nr = {
                        let n = durchgang.entry(*slot).or_insert(0);
                        let jetzt = *n;
                        *n += 1;
                        jetzt
                    };
                    if pts.len() < 2 {
                        continue;
                    }
                    let mut label = report
                        .results
                        .iter()
                        .filter(|r| r.slot + 1 == *slot)
                        .nth(nr)
                        .map(|r| r.label.clone())
                        .filter(|l| !l.is_empty())
                        .unwrap_or_else(|| format!("S{slot}"));
                    // Lief der Schacht mehrfach, muss die Legende das
                    // sagen, sonst stehen zwei gleich benannte Kurven
                    // nebeneinander.
                    if anzahl.get(slot).copied().unwrap_or(1) > 1 {
                        label = tf!("{label} ({}. Durchgang)", "{label} (pass {})", nr + 1);
                    }
                    let short: String = run_id.chars().skip(5).take(11).collect();
                    let data: Vec<[f64; 2]> = pts
                        .iter()
                        .map(|p| match compare_x {
                            XAxis::Time => [p[0] / 60.0, p[1]],
                            XAxis::Capacity => [p[2], p[1]],
                            XAxis::Energy => [p[3], p[1]],
                        })
                        .collect();
                    pui.line(
                        Line::new(format!("{label} · {short}"), PlotPoints::from(data))
                            .color(SLOT_COLORS[ci % SLOT_COLORS.len()])
                            .width(2.0),
                    );
                    ci += 1;
                }
            }

            let (hovered, ctx) = {
                let r = pui.response();
                (r.hovered(), r.ctx.clone())
            };
            let wheel = if hovered {
                ctx.input(|i| i.smooth_scroll_delta.y)
            } else {
                0.0
            };
            if wheel.abs() > 0.1 {
                pui.zoom_bounds_around_hovered(egui::Vec2::splat((wheel * 0.005).exp()));
            }
        });
    }

    /// Liest die Liste der gespeicherten Laeufe neu ein.
    ///
    /// Beides zusammen, weil die Kurzangaben sonst zur Liste nicht mehr
    /// passen -- etwa nach dem Loeschen oder nach einem beendeten Lauf.
    fn refresh_runs(&mut self) {
        self.runs = export::list_runs(&self.runs_dir);
        self.run_list = export::run_overview(&self.runs_dir);
    }

    fn reload_comparison(&mut self) {
        self.loaded.clear();
        self.compare_error = None;
        let mut ohne_daten: Vec<String> = Vec::new();

        for run in self.selected_runs.clone() {
            let curves = load_curves(&self.runs_dir, &run);
            match export::load_report(&self.runs_dir, &run) {
                Ok(report) => self.loaded.push((run, report, curves)),
                Err(_) => {
                    // Einem abgebrochenen Lauf fehlt nur `ergebnisse.json`
                    // -- die Messwerte liegen vollstaendig in
                    // `messwerte.csv`. Die Kurven lassen sich also
                    // zeichnen, nur ohne Kuerzel und Endergebnisse. Eine
                    // rote Fehlermeldung quer ueber die Ansicht zu setzen
                    // und die vorhandenen Daten wegzuwerfen, waere das
                    // Falsche; die Liste schreibt "unvollstaendig" an den
                    // Lauf, und das genuegt.
                    if curves.is_empty() {
                        ohne_daten.push(run);
                    } else {
                        self.loaded.push((run, Self::leerer_bericht(), curves));
                    }
                }
            }
        }

        if !ohne_daten.is_empty() {
            self.compare_error = Some(tf!(
                "Ohne verwertbare Messwerte: {}", "Without usable samples: {}",
                ohne_daten.join(", ")
            ));
        }
    }

    /// Ein Bericht ohne Inhalt, fuer Laeufe, die nie zu Ende kamen.
    ///
    /// Die Kurven brauchen einen Bericht, um an die Kuerzel zu kommen.
    /// Fehlt er, greift die Beschriftung auf die Schachtnummer zurueck.
    fn leerer_bericht() -> RunReport {
        RunReport {
            run_id: String::new(),
            note: String::new(),
            started: String::new(),
            device_model: String::new(),
            device_name: String::new(),
            app_version: String::new(),
            // Bleibt leer: dieser Platzhalter steht fuer einen Lauf
            // ohne Bericht, und von dem ist die Fassung nicht bekannt.
            studio_version: String::new(),
            cutoff_v: 0.0,
            cutoffs: Vec::new(),
            results: Vec::new(),
        }
    }

    // -- Geraet --------------------------------------------------------

    fn device_tab(&mut self, ui: &mut Ui) {
        let (info, serial, usb_serial, sensors, channels, slots) = {
            let st = self.sampler.state.lock().unwrap();
            (
                st.info.clone(),
                st.serial.clone(),
                st.usb_serial.clone(),
                st.sensors.clone(),
                st.channels,
                st.slots.clone(),
            )
        };

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(tr("Gerät", "Device"));
            ui.label(
                RichText::new(
                    tr("Alles hier kommt direkt vom Gerät, ohne Umweg über isdttool.", "Everything here comes straight from the device, without going through isdttool."),
                )
                .color(muted())
                .size(11.0),
            );
            ui.add_space(8.0);
            egui::Grid::new("devinfo")
                .num_columns(2)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    let rows = [
                        (tr("Modell", "Model"), info.model.clone()),
                        ("Name", info.name.clone()),
                        ("Hardware", info.hardware_version.clone()),
                        ("Bootloader", info.bootloader_version.clone()),
                        (tr("Anwendung", "Application"), info.app_version.clone()),
                        (tr("Schächte", "Slots"), describe_slots(&info.model, channels)),
                        (
                            tr("Seriennummer (USB)", "Serial number (USB)"),
                            if usb_serial.is_empty() {
                                tr("keine", "none").into()
                            } else {
                                usb_serial.clone()
                            },
                        ),
                        (
                            tr("Seriennummer (Abfrage)", "Serial number (queried)"),
                            serial
                                .clone()
                                .unwrap_or_else(|| tr("vom Gerät nicht unterstützt", "not supported by the device").into()),
                        ),
                        (
                            tr("Sensoren", "Sensors"),
                            match &sensors {
                                Some(s) => s.iter().map(|b| format!("{b:02x}")).collect(),
                                None => tr("vom Gerät nicht unterstützt", "not supported by the device").into(),
                            },
                        ),
                    ];
                    for (k, v) in rows {
                        ui.label(RichText::new(k).color(muted()));
                        ui.label(v);
                        ui.end_row();
                    }
                });

            ui.add_space(12.0);
            ui.separator();
            ui.label(RichText::new(tr("Rohwerte je Schacht", "Raw values per slot")).strong());
            ui.label(
                RichText::new(
                    tr("Kapazität und Energie sind die Zähler des Geräts. Sie laufen seit \
                     das Gerät den Durchgang begonnen hat, nicht seit dem Start der \
                     Aufzeichnung — hier stehen deshalb meist größere Zahlen als in der \
                     Ergebnistabelle. Die Zähler der Ergebnistabelle rechnet das Programm \
                     selbst aus Spannung, Strom und Zeit.", "Capacity and energy are the device's counters. They run from the moment the device started the pass, not from the start of the recording — so the numbers here are usually larger than in the results table. The figures in the results table are calculated by this program from voltage, current and time."),
                )
                .color(muted())
                .size(11.0),
            );
            ui.label(
                RichText::new(
                    tr("Alles, was das Gerät meldet — auch die Felder, deren Bedeutung nicht \
                     gesichert ist. Zeiger über Modus und Chemie zeigt, wie sicher die \
                     Deutung ist.", "Everything the device reports — including fields whose meaning is not certain. Hover over mode and chemistry to see how reliable the interpretation is."),
                )
                .color(muted())
                .size(11.0),
            );
            ui.add_space(4.0);

            egui::ScrollArea::horizontal()
                .id_salt("raw")
                .show(ui, |ui| {
                    egui::Grid::new("rawgrid")
                        .striped(true)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            for h in [
                                tr("Schacht", "Slot"),
                                tr("Modus", "Mode"),
                                tr("Chemie", "Chemistry"),
                                tr("Größe", "Size"),
                                "U (V)",
                                "I (A)",
                                tr("P (roh)", "P (raw)"),
                                tr("Energie (mWh)", "Energy (mWh)"),
                                tr("Kapazität (mAh)", "Capacity (mAh)"),
                                tr("Zeit (s)", "Time (s)"),
                                "T (°C)",
                                tr("T innen", "T internal"),
                                "R (mΩ)",
                                "%",
                                tr("Änderungen", "Changes"),
                            ] {
                                ui.label(RichText::new(h).color(muted()).size(11.0).strong());
                            }
                            ui.end_row();

                            for s in &slots {
                                let Some(m) = s.latest.as_ref() else {
                                    continue;
                                };
                                let (mode, mc) = m.mode_text();
                                let (chem, cc) = m.chemistry_text();
                                let (size, _) = m.size_text();
                                ui.label(format!("{}", s.slot + 1));
                                ui.label(format!("{} ({})", m.mode_id, mode))
                                    .on_hover_text(confidence_hint(mc));
                                ui.label(format!("{} ({})", m.chemistry_id, chem))
                                    .on_hover_text(confidence_hint(cc));
                                ui.label(format!("{} ({})", m.size_id, size));
                                ui.label(format!("{:.3}", m.voltage_v));
                                ui.label(format!("{:+.3}", m.current_a));
                                ui.label(format!("{}", m.power_raw));
                                ui.label(format!("{}", m.energy_mwh));
                                ui.label(format!("{}", m.capacity_raw));
                                ui.label(format!("{}", m.device_time_s));
                                ui.label(format!("{}", m.temperature_c));
                                ui.label(format!("{}", m.internal_temperature_c));
                                ui.label(format!("{}", m.resistance_mohm))
                                    .on_hover_text(resistance_hint());
                                ui.label(format!("{}", m.progress_pct));
                                ui.label(format!("{}", s.updates)).on_hover_text(
                                    tr("Wie oft sich der gemeldete Wert seit Programmstart \
                                     geändert hat. Bei ruhenden Zellen zählt das auch das \
                                     Rauschen der letzten Millivolt mit.", "How often the reported value has changed since the program started. With resting cells this also counts noise in the last few millivolts."),
                                );
                                ui.end_row();
                            }
                        });
                });

            ui.add_space(12.0);
            ui.separator();
            ui.label(RichText::new(tr("Gerät umbenennen", "Rename device")).strong());
            ui.label(
                RichText::new(
                    tr("Höchstens 8 Zeichen, Umlaute zählen doppelt — das Gerät hat dafür \
                     8 Byte. Es startet danach sofort neu, und die Verbindung bricht kurz \
                     ab. Eine laufende Ladung oder Entladung geht dabei verloren.", "At most 8 characters, accented letters count double — the device has 8 bytes for it. It restarts immediately afterwards and the connection drops briefly. A charge or discharge in progress is lost."),
                )
                .color(muted())
                .size(11.0),
            );
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.rename_to)
                        .hint_text(tr("neuer Name", "new name"))
                        .desired_width(140.0),
                );
                // Nach Byte messen, nicht nach Zeichen: genau so
                // schneidet das Geraet ab.
                let belegt = self.rename_to.trim().len();
                ui.label(
                    RichText::new(format!("{belegt}/8"))
                        .color(if belegt > 8 { bad_color() } else { muted() })
                        .size(11.0),
                );
                ui.checkbox(&mut self.rename_armed, tr("Ich weiß, dass das Gerät neu startet", "I know that the device will restart"));
                let can =
                    self.rename_armed && !self.rename_to.trim().is_empty() && belegt <= 8;
                if ui
                    .add_enabled(can, egui::Button::new(tr("Umbenennen", "Rename")))
                    .clicked()
                {
                    self.sampler
                        .send(Command::Rename(self.rename_to.trim().to_string()));
                    self.rename_armed = false;
                    self.status = Some(tr("Umbenennen gesendet — das Gerät startet neu.", "Rename sent — the device is restarting.").into());
                }
            });

            ui.add_space(12.0);
            ui.label(
                RichText::new(
                    tr("Bewusst nicht enthalten: Wechsel in den Bootloader, Firmware schreiben \
                     oder prüfen und Rohbefehle. Ein Fehlgriff dort macht das Gerät \
                     unbrauchbar, und zum Messen braucht es sie nicht.", "Deliberately left out: entering the bootloader, writing or verifying firmware, and raw commands. One mistake there makes the device unusable, and measuring does not need them."),
                )
                .color(muted())
                .size(11.0),
            );
        });
    }

    // -- Einstellungen -------------------------------------------------

    fn settings_tab(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("settings")
            .show(ui, |ui| {
                // Eine Textspalte ueber die volle Breite eines grossen
                // Bildschirms liest sich schlecht; 920 Punkte sind die
                // uebliche obere Grenze fuer gut lesbare Zeilen. Auf einem
                // breiten Bildschirm steht die Spalte mittig statt links
                // an der Kante zu kleben.
                let breit = 920.0_f32.min(ui.available_width());
                let rand = ((ui.available_width() - breit) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                ui.add_space(rand);
                ui.vertical(|ui| {
                ui.set_max_width(breit);
                ui.horizontal(|ui| {
                    ui.heading(tr("Einstellungen", "Settings"));
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui
                                .button(tr("Auf Vorgaben zurücksetzen", "Reset to defaults"))
                                .on_hover_text(
                                    tr("Setzt alles auf dieser Seite zurück. Gespeicherte \
                                     Messungen bleiben unberührt.", "Resets everything on this page. Saved measurements stay untouched."),
                                )
                                .clicked()
                            {
                                let labels = self.cfg.labels.clone();
                                // Die Sprache steht oben in der
                                // Kopfzeile, nicht auf dieser Seite.
                                let sprache = self.cfg.sprache;
                                self.cfg = Config {
                                    labels,
                                    sprache,
                                    ..Config::default()
                                };
                                self.push_all_settings();
                                self.status = Some(tr("Einstellungen zurückgesetzt", "Settings reset").into());
                            }
                            ui.label(
                                RichText::new(tr("Alles hier wird sofort gespeichert", "Everything here is saved immediately"))
                                    .color(muted())
                                    .size(11.0),
                            );
                        },
                    );
                });
                ui.add_space(10.0);

                self.setting_measurement(ui);
                self.setting_automation(ui);
                self.setting_thresholds(ui);
                self.setting_files(ui);
                self.setting_look(ui);
                self.setting_keys(ui);
                self.setting_log(ui);
                });
                });
            });
    }

    /// Rahmen und Ueberschrift eines Einstellungsblocks.
    fn section<R>(
        ui: &mut Ui,
        title: &str,
        subtitle: &str,
        body: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let out = egui::Frame::new()
            .fill(card_fill())
            .stroke(egui::Stroke::new(1.0, card_stroke()))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 28.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong().size(14.0).color(accent()));
                });
                if !subtitle.is_empty() {
                    ui.label(RichText::new(subtitle).color(muted()).size(11.0));
                }
                ui.add_space(8.0);
                body(ui)
            })
            .inner;
        ui.add_space(10.0);
        out
    }

    /// Schickt alle Einstellungen an den Messthread.
    fn push_all_settings(&mut self) {
        let c = self.cfg.clone();
        self.sampler
            .send(Command::SetSweep(Duration::from_millis(c.sweep_ms)));
        self.sampler.send(Command::SetCutoff(c.cutoff_v));
        self.sampler.send(Command::SetCutoffs(c.cutoffs.clone()));
        self.sampler.send(Command::SetOnlyOnChange(c.only_on_change));
        self.sampler.send(Command::SetRecordIdle(c.record_idle));
        self.sampler.send(Command::SetAutoStart(c.auto_start));
        self.sampler.send(Command::SetAutoStop(c.auto_stop_min));
        self.sampler.send(Command::SetDecimalComma(c.decimal_comma));
        self.sampler.send(Command::SetMinRun(c.min_run_mah));
        self.sampler.send(Command::SetKeepAwake(c.keep_awake));
    }

    fn setting_measurement(&mut self, ui: &mut Ui) {
        let mut sweep = self.cfg.sweep_ms;
        let mut only_change = self.cfg.only_on_change;
        let mut idle = self.cfg.record_idle;
        let mut dev_counter = self.cfg.show_device_counter;

        Self::section(
            ui,
            tr("Messung", "Measurement"),
            tr("Wie oft das Gerät gefragt wird und was davon in der Datei landet.", "How often the device is queried and what ends up in the file."),
            |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Slider::new(&mut sweep, MIN_SWEEP.as_millis() as u64..=MAX_SWEEP.as_millis() as u64)
                            .logarithmic(true)
                            .suffix(" ms")
                            .text(tr("Abfragetakt", "Query interval")),
                    );
                    ui.add_space(8.0);
                    for (ms, name) in [(100, tr("schnell", "fast")), (200, tr("normal", "normal")), (1000, tr("sparsam", "economical"))] {
                        let on = sweep == ms;
                        if ui
                            .selectable_label(on, name)
                            .on_hover_text(tf!("{ms} ms je Durchlauf", "{ms} ms per sweep"))
                            .clicked()
                        {
                            sweep = ms;
                        }
                    }
                });
                ui.label(
                    RichText::new(
                        tr("Am C4 EVO gemessen: eine Schachtabfrage dauert 10 ms, ein Durchlauf \
                         über sechs Schächte 60 ms. Das Gerät erneuert seine Werte aber nur \
                         etwa einmal pro Sekunde. Schneller zu fragen liefert deshalb keine \
                         neuen Daten — es verkürzt nur die Verzögerung, mit der eine Änderung \
                         bemerkt wird. Der Integrationsfehler häuft sich dabei nicht auf.", "Measured on the C4 EVO: querying one slot takes 10 ms, a sweep over six slots 60 ms. But the device only refreshes its values about once per second. Asking faster therefore yields no new data — it only shortens the delay until a change is noticed. The integration error does not build up."),
                    )
                    .color(muted())
                    .size(11.0),
                );

                ui.add_space(10.0);
                ui.checkbox(&mut only_change, tr("Nur aufzeichnen, wenn sich der Messwert ändert", "Record only when the reading changes"))
                    .on_hover_text(
                        tr("Empfohlen. Sonst steht derselbe Gerätewert mehrfach in der Datei, \
                         ohne dass dadurch mehr Information entsteht.", "Recommended. Otherwise the same device value appears several times in the file without adding any information."),
                    );
                ui.checkbox(&mut idle, tr("Auch Schächte ohne Stromfluss aufzeichnen", "Also record slots without current"))
                    .on_hover_text(
                        tr("Aus gutem Grund voreingestellt aus: eine ruhende Zelle zappelt um ein \
                         paar Millivolt, und jedes Zappeln wäre eine Zeile. Über Stunden sind \
                         das Zehntausende Zeilen ohne Aussage. Die Ruhespannung vor dem Lauf \
                         wird davon unabhängig gemerkt.", "Off by default for good reason: a resting cell jitters by a few millivolts, and every jitter would be a row. Over hours that adds up to tens of thousands of meaningless rows. The resting voltage before a run is remembered regardless."),
                    );

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.checkbox(&mut dev_counter, tr("Zähler des Geräts mit anzeigen", "Also show the device's own counters"));
                ui.label(
                    RichText::new(
                        tr("Zeigt je Schacht eine zusätzliche Zeile mit mAh und mWh, wie das \
                         Gerät sie selbst zählt — nützlich, wenn die Zahl vom Display \
                         wiedergefunden werden soll. Das ist keine Umrechnung: angezeigt \
                         wird, was das Gerät überträgt. Die beiden Zahlen gehen um rund \
                         9 % auseinander; das (i) an jeder von ihnen erklärt, woher der \
                         Unterschied kommt.", "Shows an extra line per slot with mAh and mWh as the device counts them — useful for finding the number from its display again. This is not a conversion: it shows what the device transmits. The two numbers differ by about 9 %; the (i) next to each explains where the difference comes from."),
                    )
                    .color(muted())
                    .size(11.0),
                );
            },
        );

        if sweep != self.cfg.sweep_ms {
            self.cfg.sweep_ms = sweep;
            self.sampler
                .send(Command::SetSweep(Duration::from_millis(sweep)));
        }
        if only_change != self.cfg.only_on_change {
            self.cfg.only_on_change = only_change;
            self.sampler.send(Command::SetOnlyOnChange(only_change));
        }
        if idle != self.cfg.record_idle {
            self.cfg.record_idle = idle;
            self.sampler.send(Command::SetRecordIdle(idle));
        }
        // Reine Anzeigesache: der Messthread muss davon nichts wissen.
        self.cfg.show_device_counter = dev_counter;
    }

    fn setting_automation(&mut self, ui: &mut Ui) {
        let mut auto_start = self.cfg.auto_start;
        let mut auto_stop = self.cfg.auto_stop_min;

        let mut min_run = self.cfg.min_run_mah;
        let mut wach = self.cfg.keep_awake;

        Self::section(
            ui,
            tr("Automatik", "Automation"),
            tr("Aufzeichnen, ohne daran zu denken.", "Record without having to think about it."),
            |ui| {
                ui.checkbox(
                    &mut auto_start,
                    tr("Aufzeichnung starten, sobald ein Schacht Strom zieht", "Start recording as soon as a slot draws current"),
                )
                .on_hover_text(
                    tr("Sobald irgendwo geladen oder entladen wird, legt das Programm von selbst \
                     einen Lauf an. Praktisch, wenn der Start am Gerät passiert und niemand \
                     am Rechner sitzt.", "As soon as anything charges or discharges, the program starts a run by itself. Handy when you start on the device and nobody is at the computer."),
                );

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Slider::new(&mut auto_stop, 0..=60)
                            .suffix(" min")
                            .text(tr("Beenden nach stromloser Zeit", "Stop after time without current")),
                    );
                    if auto_stop == 0 {
                        ui.label(RichText::new(tr("aus", "off")).color(muted()).size(11.0));
                    }
                });
                ui.label(
                    RichText::new(
                        tr("Fließt so lange nirgends Strom, wird der Lauf geschlossen und die \
                         Ergebnisse geschrieben. 0 schaltet das ab. Der Lauf endet dabei \
                         sauber — die Ergebnisse stehen also auch dann in der Datei, wenn \
                         niemand den Knopf drückt.", "If no current flows anywhere for this long, the run is closed and the results are written. 0 turns this off. The run ends cleanly — the results are in the file even if nobody presses the button."),
                    )
                    .color(muted())
                    .size(11.0),
                );

                if auto_start && auto_stop > 0 {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            tr("Beides an: das Programm zeichnet jeden Durchgang des Geräts von \
                             allein auf und schließt ihn danach ab.", "Both on: the program records every pass of the device by itself and closes it afterwards."),
                        )
                        .color(ok_color())
                        .size(11.0),
                    );
                }

                ui.add_space(10.0);
                ui.add(
                    egui::Slider::new(&mut min_run, 0.0..=10.0)
                        .fixed_decimals(1)
                        .suffix(" mAh")
                        .text(tr("Kleinstdurchgänge verwerfen", "Discard tiny passes")),
                );
                ui.label(
                    RichText::new(
                        tr("Beim Einlegen einer Zelle zuckt kurz Strom, bevor das Gerät seinen \
                         Durchgang wirklich beginnt. Daraus entsteht sonst eine Ergebniszeile \
                         von unter einer Millampèrestunde. Durchgänge unterhalb dieser Grenze \
                         werden deshalb nicht festgehalten; im Protokoll steht, dass sie \
                         verworfen wurden. 0 behält alles.", "When a cell is inserted, current twitches briefly before the device really starts its pass. That would otherwise produce a result row of less than one milliampere-hour. Passes below this limit are therefore not kept; the log says that they were discarded. 0 keeps everything."),
                    )
                    .color(muted())
                    .size(11.0),
                );
                ui.label(
                    RichText::new(
                        tr("Beendest du eine Aufzeichnung von Hand, gilt die Grenze nicht — dann \
                         willst du das Ergebnis ja sehen.", "If you stop a recording by hand, the limit does not apply — in that case you want to see the result."),
                    )
                    .color(muted())
                    .size(11.0),
                );

                ui.add_space(10.0);
                ui.separator();
                ui.checkbox(
                    &mut wach,
                    tr("Rechner während einer Aufzeichnung nicht einschlafen lassen", "Keep the computer awake during a recording"),
                )
                .on_hover_text(
                    tr("Gilt nur, solange wirklich aufgezeichnet wird. Danach darf der Rechner \
                     wieder von selbst einschlafen.", "Only applies while something is actually being recorded. Afterwards the computer may fall asleep by itself again."),
                );
                ui.label(
                    RichText::new(
                        tr("Eine Entladung läuft Stunden, und in der Zeit kommt keine Eingabe \
                         — Windows legt den Rechner dann nach den eingestellten Minuten \
                         schlafen, und es wird nicht weitergezählt. Die Kurve endet mitten \
                         in der Nacht, ohne dass etwas kaputt ist.", "A discharge takes hours with no input in the meantime — Windows then puts the computer to sleep after the configured minutes and counting stops. The curve ends in the middle of the night although nothing is broken."),
                    )
                    .color(muted())
                    .size(11.0),
                );
                ui.label(
                    RichText::new(
                        tr("Der Bildschirm darf trotzdem ausgehen — das allein stört die \
                         Messung nie, weil im Hintergrund weitergezählt wird. Unter macOS \
                         und Linux greift der Schalter nicht; dort muss der Ruhezustand von \
                         Hand abgeschaltet werden. Das Protokoll sagt, was gilt.", "The display may still turn off — that alone never disturbs the measurement, because counting continues in the background. On macOS and Linux this switch has no effect; there, sleep has to be disabled by hand. The log says which applies."),
                    )
                    .color(muted())
                    .size(11.0),
                );
            },
        );

        if auto_start != self.cfg.auto_start {
            self.cfg.auto_start = auto_start;
            self.sampler.send(Command::SetAutoStart(auto_start));
        }
        if auto_stop != self.cfg.auto_stop_min {
            self.cfg.auto_stop_min = auto_stop;
            self.sampler.send(Command::SetAutoStop(auto_stop));
        }
        if (min_run - self.cfg.min_run_mah).abs() > f64::EPSILON {
            self.cfg.min_run_mah = min_run;
            self.sampler.send(Command::SetMinRun(min_run));
        }
        if wach != self.cfg.keep_awake {
            self.cfg.keep_awake = wach;
            self.sampler.send(Command::SetKeepAwake(wach));
        }
    }

    fn setting_thresholds(&mut self, ui: &mut Ui) {
        let mut cutoff = self.cfg.cutoff_v;
        let mut list = self.cfg.cutoffs.clone();
        let mut new_cutoff = std::mem::take(&mut self.new_cutoff);
        let mut changed_list = false;

        Self::section(
            ui,
            tr("Auswertung", "Analysis"),
            tr("Bei welchen Spannungen die Ergebnistabelle zusätzlich nachsieht.", "The voltages at which the results table takes an additional reading."),
            |ui| {
                ui.add(
                    egui::Slider::new(&mut cutoff, 0.50..=1.60)
                        .fixed_decimals(2)
                        .suffix(" V")
                        .text(tr("Endspannung", "End voltage")),
                );
                ui.label(
                    RichText::new(
                        tr("Diese Spannung beendet nichts. Ein Durchgang endet, wenn das Gerät \
                         selbst umschaltet — eingestellt wird das am Gerät. Der C4 EVO hält \
                         an seiner Endspannung noch eine Weile Strom, und dieser Rest gehört \
                         zur Messung.", "This voltage does not end anything. A pass ends when the device itself switches over — that is set on the device. The C4 EVO holds current for a while at its end voltage, and that remainder is part of the measurement."),
                    )
                    .color(muted())
                    .size(11.0),
                );

                ui.add_space(10.0);
                ui.label(RichText::new(tr("Weitere Schwellen", "More thresholds")).size(12.0));
                ui.horizontal_wrapped(|ui| {
                    let mut remove = None;
                    for (i, c) in list.iter().enumerate() {
                        let text = format!("{c:.2} V  ×");
                        if ui
                            .button(RichText::new(text).color(accent()).size(11.0))
                            .on_hover_text(tr("Entfernen", "Remove"))
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    }
                    if let Some(i) = remove {
                        list.remove(i);
                        changed_list = true;
                    }

                    ui.add(
                        egui::TextEdit::singleline(&mut new_cutoff)
                            .hint_text(tr("z. B. 1,10", "e.g. 1.10"))
                            .desired_width(70.0),
                    );
                    let parsed = new_cutoff.trim().replace(',', ".").parse::<f64>().ok();
                    let valid = parsed.is_some_and(|v| (0.1..=4.5).contains(&v));
                    if ui
                        .add_enabled(valid, egui::Button::new(tr("Hinzufügen", "Add")))
                        .clicked()
                    {
                        if let Some(v) = parsed {
                            list.push((v * 100.0).round() / 100.0);
                            new_cutoff.clear();
                            changed_list = true;
                        }
                    }
                    if !new_cutoff.trim().is_empty() && !valid {
                        ui.label(
                            RichText::new(tr("Zahl zwischen 0,1 und 4,5", "Number between 0.1 and 4.5"))
                                .color(bad_color())
                                .size(11.0),
                        );
                    }
                });
                ui.label(
                    RichText::new(
                        tr("Die Ergebnistabelle weist für jede Schwelle aus, wie viel bis dahin \
                         herausgekommen war. So lassen sich Zellen vergleichen, die an \
                         verschiedenen Endspannungen gemessen wurden. Liegt eine Schwelle \
                         unterhalb des gemessenen Bereichs, wird hochgerechnet und das auch \
                         so gekennzeichnet.", "For each threshold, the results table shows how much had come out by then. That makes cells comparable that were measured to different end voltages. If a threshold lies below the measured range, the value is extrapolated and marked as such."),
                    )
                    .color(muted())
                    .size(11.0),
                );
            },
        );

        self.new_cutoff = new_cutoff;
        if cutoff != self.cfg.cutoff_v {
            self.cfg.cutoff_v = cutoff;
            self.sampler.send(Command::SetCutoff(cutoff));
        }
        if changed_list {
            list.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
            list.dedup_by(|a, b| (*a - *b).abs() < 0.001);
            list.truncate(8);
            self.cfg.cutoffs = list.clone();
            self.sampler.send(Command::SetCutoffs(list));
        }
    }

    fn setting_files(&mut self, ui: &mut Ui) {
        let mut comma = self.cfg.decimal_comma;
        let runs_dir = self.runs_dir.clone();

        let pick = Self::section(
            ui,
            tr("Dateien", "Files"),
            tr("Wie die Messwerte geschrieben werden und wohin.", "How the samples are written, and where to."),
            |ui| {
                ui.checkbox(&mut comma, tr("Zahlen mit Komma statt Punkt schreiben", "Write numbers with a comma instead of a point"))
                    .on_hover_text(
                        tr("Deutsches Excel liest eine Spalte mit Dezimalpunkt als Text und \
                         rechnet dann nicht damit. Zeitstempel bleiben unberührt. Wirkt ab \
                         dem nächsten Lauf.", "German Excel reads a column with decimal points as text and then does not calculate with it. Timestamps stay untouched. Takes effect from the next run."),
                    );
                ui.label(
                    RichText::new(if comma {
                        tr("Beispiel: 1,398 statt 1.398 — getrennt wird weiterhin mit Semikolon.", "Example: 1,398 instead of 1.398 — fields are still separated by semicolons.")
                    } else {
                        tr("Beispiel: 1.398 — so erwarten es die meisten Auswerteprogramme.", "Example: 1.398 — what most analysis programs expect.")
                    })
                    .color(muted())
                    .size(11.0),
                );

                ui.add_space(10.0);
                ui.label(RichText::new(tr("Speicherort", "Storage location")).size(12.0));
                ui.horizontal(|ui| {
                    // Gekuerzt, nicht vollstaendig: hier stand der
                    // Heimatordner mit dem Benutzernamen darin, und
                    // dieses Bild landet in Bildschirmfotos und in der
                    // Anleitung. Der ganze Pfad steht im Hinweisfeld
                    // und oeffnet sich mit dem Knopf darunter.
                    ui.label(
                        RichText::new(export::pfad_kurz(&runs_dir))
                            .color(muted())
                            .size(11.0),
                    )
                    .on_hover_text(export::pfad_kurz(&runs_dir));
                });
                ui.horizontal(|ui| {
                    let open = ui.button(tr("Ordner öffnen", "Open folder")).clicked();
                    if open {
                        ordner_zeigen(&mut self.status, &runs_dir);
                    }
                    ui.button(tr("Anderen Ordner wählen …", "Choose another folder …")).clicked()
                })
                .inner
            },
        );

        if comma != self.cfg.decimal_comma {
            self.cfg.decimal_comma = comma;
            self.sampler.send(Command::SetDecimalComma(comma));
        }
        if pick {
            #[cfg(not(target_arch = "wasm32"))]
            self.speicherort_waehlen();
            #[cfg(target_arch = "wasm32")]
            {
                self.status = Some(tr("Die Demo im Browser hat keinen Speicherort.", "The browser demo has no storage location.").into());
            }
        }
    }

    /// Fragt den Benutzer nach einem neuen Ordner fuer die Messungen.
    #[cfg(not(target_arch = "wasm32"))]
    fn speicherort_waehlen(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(tr("Wohin die Messungen gespeichert werden", "Where the measurements are saved"))
            .pick_folder()
        {
            self.runs_dir = dir.clone();
            // Mitspeichern, sonst gilt nach dem naechsten Start wieder
            // der alte Ort und die Liste ist scheinbar leer.
            // save_config_if_needed schreibt das im naechsten Bild weg.
            self.cfg.runs_dir = dir.to_string_lossy().into_owned();
            self.refresh_runs();
            self.sampler.send(Command::SetRunsDir(dir));
            self.status = Some(tr("Neuer Speicherort gilt ab dem nächsten Lauf", "New storage location applies from the next run").into());
        }
    }

    fn setting_look(&mut self, ui: &mut Ui) {
        let mut light = self.cfg.light_theme;
        let mut acc = self.cfg.accent;
        let mut scale = self.cfg.font_scale;
        let mut rounded = self.cfg.rounded;
        let mut beruehrung = self.cfg.touch;

        Self::section(ui, tr("Aussehen", "Appearance"), tr("Gilt sofort und bleibt gespeichert.", "Applies immediately and is remembered."), |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Thema", "Theme"));
                ui.add_space(8.0);
                if ui.selectable_label(!light, tr("Dunkel", "Dark")).clicked() {
                    light = false;
                }
                if ui.selectable_label(light, tr("Hell", "Light")).clicked() {
                    light = true;
                }
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(tr("Akzentfarbe", "Accent colour"));
                ui.add_space(8.0);
                for a in Accent::ALL {
                    let [r, g, b] = a.rgb();
                    let col = Color32::from_rgb(r, g, b);
                    let chosen = a == acc;
                    let size = egui::Vec2::new(if chosen { 34.0 } else { 26.0 }, 22.0);
                    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                    ui.painter().rect_filled(rect.shrink(2.0), 6, col);
                    if chosen {
                        ui.painter().rect_stroke(
                            rect,
                            6,
                            egui::Stroke::new(2.0, col),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if resp.on_hover_text(a.name()).clicked() {
                        acc = a;
                    }
                }
            });

            ui.add_space(8.0);
            ui.add(
                egui::Slider::new(&mut scale, 0.8..=2.0)
                    .fixed_decimals(2)
                    .text(tr("Oberflächengröße", "Interface size")),
            )
            .on_hover_text(
                tr("Vergrößert Schrift und Bedienelemente zusammen. Nützlich an einem weit \
                 entfernten Bildschirm oder bei hoher Auflösung.", "Enlarges text and controls together. Useful on a distant screen or at high resolution."),
            );

            ui.checkbox(&mut rounded, tr("Abgerundete Ecken", "Rounded corners"));

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.checkbox(&mut beruehrung, tr("Touch-Modus", "Touch mode"));
            ui.label(
                RichText::new(
                    tr("Für einen Bildschirm, der mit dem Finger bedient wird. Größere \
                     Schaltflächen und Zahlen, breitere Bildlaufleisten, je Schacht eine \
                     Zeile weniger. Erklärungen erscheinen dann beim Antippen statt beim \
                     Zeigen mit der Maus -- auf einem Berührungsbildschirm gibt es kein \
                     Schweben, und alles, was nur im Hinweisfeld steht, wäre dort nicht \
                     erreichbar.", "For a screen operated by finger. Larger buttons and numbers, wider scroll bars, one line less per slot. Explanations then appear on tapping instead of hovering -- a touch screen has no hover, and anything that is only in a tooltip would be out of reach there."),
                )
                .color(muted())
                .size(11.0),
            );
            if beruehrung && scale < 1.15 {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        tr("Tipp: Mit der Oberflächengröße oben lässt sich zusätzlich alles \
                         vergrößern. 1,20 bis 1,40 ist an einem Kassenbildschirm meist \
                         angenehm.", "Tip: the interface size above enlarges everything further. 1.20 to 1.40 is usually comfortable on a point-of-sale screen."),
                    )
                    .color(accent())
                    .size(11.0),
                );
            }
        });

        if light != self.cfg.light_theme {
            self.cfg.light_theme = light;
        }
        if acc != self.cfg.accent {
            self.cfg.accent = acc;
        }
        if (scale - self.cfg.font_scale).abs() > 0.001 {
            self.cfg.font_scale = scale;
        }
        if rounded != self.cfg.rounded {
            self.cfg.rounded = rounded;
        }
        if beruehrung != self.cfg.touch {
            self.cfg.touch = beruehrung;
            // Beim ersten Einschalten einmal anheben. Danach gehoert
            // die Groesse dem Benutzer; sie wird nicht wieder
            // angefasst.
            if beruehrung && self.cfg.font_scale < 1.2 {
                self.cfg.font_scale = 1.2;
            }
        }
    }

    fn setting_keys(&mut self, ui: &mut Ui) {
        Self::section(
            ui,
            tr("Tastenkürzel", "Keyboard shortcuts"),
            tr("Gelten, solange kein Eingabefeld den Fokus hat.", "Active as long as no input field has the focus."),
            |ui| {
                egui::Grid::new("keys")
                    .num_columns(2)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        for (key, what) in [
                            (tr("Leertaste", "Space"), tr("Aufzeichnung starten oder beenden", "Start or stop the recording")),
                            ("1 … 5", tr("Zwischen den Reitern wechseln", "Switch between the tabs")),
                            ("F5", tr("Neu mit dem Gerät verbinden", "Reconnect to the device")),
                            (tr("Mausrad über dem Graphen", "Mouse wheel over the graph"), tr("Hinein- und herauszoomen", "Zoom in and out")),
                            (tr("Ziehen im Graphen", "Drag in the graph"), tr("Ausschnitt verschieben", "Pan the view")),
                            (tr("Rechte Maustaste im Graphen", "Right mouse button in the graph"), tr("Bereich einrahmen", "Frame an area")),
                        ] {
                            ui.label(RichText::new(key).strong().size(12.0));
                            ui.label(RichText::new(what).color(muted()).size(12.0));
                            ui.end_row();
                        }
                    });
            },
        );
    }

    fn setting_log(&mut self, ui: &mut Ui) {
        let lines: Vec<String> = {
            let st = self.sampler.state.lock().unwrap();
            st.log.iter().rev().take(200).cloned().collect()
        };
        Self::section(ui, tr("Protokoll", "Log"), tr("Was das Programm zuletzt getan hat.", "What the program did most recently."), |ui| {
            if lines.is_empty() {
                ui.label(RichText::new(tr("Noch nichts.", "Nothing yet.")).color(muted()).size(11.0));
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("log")
                .max_height(220.0)
                .show(ui, |ui| {
                    for line in &lines {
                        ui.label(RichText::new(line).size(11.0).color(muted()));
                    }
                });
        });
    }
}

/// Teilt die Messpunkte eines Schachts in einzelne Durchgaenge.
///
/// In einem Mitschnitt kann derselbe Schacht mehrfach anfangen -- erst
/// entladen, dann laden, oder zweimal dasselbe. Jeder Durchgang zaehlt
/// seine Zeit von vorn, in `messwerte.csv` stehen sie aber
/// untereinander. Wer die Zeilen eines Schachts einfach aneinanderhaengt,
/// bekommt eine Kurve, in der die Zeit zurueckspringt: zwei Entladungen
/// als eine, mit Schwellenwerten ueber beide hinweg und einer Laufzeit,
/// die es nie gab.
///
/// Der Ruecksprung ist zugleich das Trennzeichen -- etwas anderes steht
/// in der Datei nicht, und ein neuer Durchgang faengt immer bei null an.
fn in_durchgaenge_teilen(punkte: Vec<[f64; 4]>) -> Vec<Vec<[f64; 4]>> {
    let mut out: Vec<Vec<[f64; 4]>> = Vec::new();
    for p in punkte {
        let faengt_an = match out.last() {
            None => true,
            // Gleiche Zeitstempel trennen nicht: die entstehen, wenn
            // eine Luecke keine Zeit zaehlt, weil das Geraet stromlos
            // war. Nur ein echter Ruecksprung ist ein neuer Durchgang.
            Some(lauf) => lauf.last().is_some_and(|v| p[0] < v[0]),
        };
        if faengt_an {
            out.push(Vec::new());
        }
        if let Some(lauf) = out.last_mut() {
            lauf.push(p);
        }
    }
    out
}

/// Liest die Kurven eines gespeicherten Laufs aus der Messwertdatei.
///
/// Gibt je Schacht eine Liste aus `[t_s, u_v, mah, mwh]` zurueck. Nur
/// Punkte unter Last -- der Leerlauf davor und danach gehoert nicht zur
/// Kurve.
/// Im Browser liegen die Kurven der Demo-Laeufe fest im Programm.
#[cfg(target_arch = "wasm32")]
fn load_curves(_base: &PathBuf, run_id: &str) -> Vec<(u8, Vec<[f64; 4]>)> {
    crate::demo::lauf_kurven(run_id)
}

#[cfg(not(target_arch = "wasm32"))]
fn load_curves(base: &PathBuf, run_id: &str) -> Vec<(u8, Vec<[f64; 4]>)> {
    let path = base.join(run_id).join("messwerte.csv");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut lines = export::ohne_bom(&text).lines();
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let cols = export::csv_zerlegen(header);
    let idx = |name: &str| cols.iter().position(|c| c == name);
    let (Some(i_slot), Some(i_t), Some(i_u), Some(i_mah), Some(i_mwh), Some(i_i)) = (
        idx("schacht"),
        idx("t_s"),
        idx("spannung_v"),
        idx("mah"),
        idx("mwh"),
        idx("strom_a"),
    ) else {
        return Vec::new();
    };
    let need = i_mah.max(i_mwh).max(i_u).max(i_t).max(i_slot).max(i_i);

    let mut by_slot: std::collections::BTreeMap<u8, Vec<[f64; 4]>> = Default::default();
    for line in lines {
        // Zerlegen und Zahlenlesen gehen ueber export: dort stehen
        // dieselben Regeln, nach denen geschrieben wurde. Vorher stand
        // hier split(';') und parse::<f64>() -- das stolperte ueber
        // maskierte Felder und ueber das Dezimalkomma.
        let f = export::csv_zerlegen(line);
        if f.len() <= need {
            continue;
        }
        let Some(cur) = export::zahl(&f[i_i]) else {
            continue;
        };
        if cur.abs() < 0.02 {
            continue;
        }
        let (Ok(slot), Some(t), Some(u), Some(mah), Some(mwh)) = (
            f[i_slot].trim().parse::<u8>(),
            export::zahl(&f[i_t]),
            export::zahl(&f[i_u]),
            export::zahl(&f[i_mah]),
            export::zahl(&f[i_mwh]),
        ) else {
            continue;
        };
        by_slot.entry(slot).or_default().push([t, u, mah, mwh]);
    }
    // Je Schacht koennen mehrere Durchgaenge herauskommen. Die Liste
    // darf denselben Schacht also mehrfach enthalten, in der
    // Reihenfolge, in der die Durchgaenge liefen.
    by_slot
        .into_iter()
        .flat_map(|(slot, pts)| {
            in_durchgaenge_teilen(pts)
                .into_iter()
                .map(move |lauf| (slot, lauf))
        })
        .collect()
}

/// Beschreibt die Schaechte: Anzahl, und welche Zellen hineingehoeren.
fn describe_slots(model: &str, channels: u8) -> String {
    let mut groups: Vec<(String, &'static str)> = Vec::new();
    for slot in 0..channels {
        let Some(a) = slot_accepts(model, slot) else {
            continue;
        };
        match groups.last_mut() {
            Some((range, kind)) if *kind == a => {
                *range = format!("{}–{}", range.split('–').next().unwrap(), slot + 1);
            }
            _ => groups.push(((slot + 1).to_string(), a)),
        }
    }
    if groups.is_empty() {
        return channels.to_string();
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(range, kind)| format!("{range}: {kind}"))
        .collect();
    format!("{channels}  ({})", parts.join(", "))
}

/// Oeffnet einen Ordner im Dateimanager des jeweiligen Systems.
/// Hoechstzahl der Punkte, die je Kurve ans Zeichnen gehen.
///
/// Bei rund 1200 Pixeln Fensterbreite liegen nach acht Stunden ohnehin
/// zwei Dutzend Messpunkte auf jedem Pixel. Sichtbar ist das nicht --
/// spuerbar schon: gemessen wuchs die Zeichenzeit streng linear mit der
/// Punktzahl, und mit abgeschaltetem "nur bei Aenderung" (fuenf Punkte
/// je Sekunde statt einem) waren es nach acht Stunden 124 ms je Bild.
/// Bei zehn angeforderten Bildern je Sekunde reicht das nicht mehr: das
/// Fenster reagiert nur noch achtmal je Sekunde, die Statuszeile
/// aktualisiert sich entsprechend selten, und das sieht aus, als habe
/// das Programm aufgehoert zu zaehlen. Gezaehlt wird dabei weiter --
/// der Messthread haengt nicht am Zeichnen --, aber der Eindruck
/// genuegt, um einer Messung nicht mehr zu trauen.
const MAX_KURVENPUNKTE: usize = 2000;

/// Duennt eine Punktliste gleichmaessig aus und nimmt den letzten Punkt
/// immer mit.
///
/// Der letzte muss dabei sein, sonst bleibt die mitlaufende Kurve
/// sichtbar hinter dem aktuellen Wert zurueck.
fn ausduennen(pts: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    if pts.len() <= MAX_KURVENPUNKTE {
        return pts;
    }
    // Einen Platz freihalten: der Schlusspunkt kommt gleich noch dazu,
    // und ohne diesen Abzug waeren es 2001.
    let schritt = pts.len().div_ceil(MAX_KURVENPUNKTE - 1);
    let letzter = pts.len() - 1;
    let mut out: Vec<[f64; 2]> = pts
        .iter()
        .step_by(schritt)
        .copied()
        .collect();
    if letzter % schritt != 0 {
        out.push(pts[letzter]);
    }
    out
}

/// Oeffnet den Ordner und sagt Bescheid, wenn das nicht ging.
///
/// Der Rueckgabewert landete dreimal in `let _`: auf einem Linux ohne
/// xdg-utils -- bei einer schlanken Installation der Normalfall --
/// passierte beim Druck auf "Ordner zeigen" gar nichts, ohne jede
/// Erklaerung. Der Pfad geht durch pfad_kurz, damit der Hinweis keinen
/// Benutzernamen in den Raum stellt.
fn ordner_zeigen(status: &mut Option<String>, path: &PathBuf) {
    if let Err(e) = open_folder(path) {
        *status = Some(tf!(
            "Der Ordner liess sich nicht öffnen ({e}). Er liegt unter {}", "The folder could not be opened ({e}). It is at {}",
            export::pfad_kurz(path)
        ));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn open_folder(path: &PathBuf) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";

    std::process::Command::new(program).arg(path).spawn().map(|_| ())
}

/// Im Browser gibt es keinen Dateimanager. Die Knoepfe, die hier landen,
/// sind in der Demo ohnehin ohne Ziel -- der Aufruf tut einfach nichts,
/// statt jede Aufrufstelle mit einer Fallunterscheidung zu versehen.
#[cfg(target_arch = "wasm32")]
fn open_folder(_path: &PathBuf) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schaechte_werden_nach_bauform_zusammengefasst() {
        assert_eq!(
            describe_slots("C4EVO", 6),
            "6  (1–4: AA / AAA, 5–6: 16650 – 26700)"
        );
    }

    #[test]
    fn ohne_bekannte_bauform_bleibt_nur_die_zahl() {
        assert_eq!(describe_slots("C4", 4), "4");
        assert_eq!(describe_slots("", 6), "6");
    }

    #[test]
    fn laufzeit_wird_lesbar_dargestellt() {
        assert_eq!(hms(0.0), "–");
        assert_eq!(hms(-5.0), "–");
        assert_eq!(hms(90.0), "1:30");
        assert_eq!(hms(3661.0), "1:01:01");
    }
}

#[cfg(test)]
mod achsen_tests {
    use super::*;

    /// Datumsrechnung bricht gern an Monats- und Jahreswechseln.
    #[test]
    fn heute_und_gestern_werden_benannt() {
        use chrono::{Duration, Local};
        let heute = Local::now().date_naive();
        let gestern = heute - Duration::days(1);
        assert_eq!(App::tag_text(&heute.format("%Y-%m-%d").to_string()), "Heute");
        assert_eq!(
            App::tag_text(&gestern.format("%Y-%m-%d").to_string()),
            "Gestern"
        );
    }

    #[test]
    fn aeltere_tage_bekommen_ein_datum() {
        assert_eq!(App::tag_text("2026-01-01"), "01.01.2026");
        assert_eq!(App::tag_text("2025-12-31"), "31.12.2025");
    }

    /// Ein Ordnername, der kein Datum ist, darf nicht zum Absturz fuehren.
    #[test]
    fn unlesbare_tage_bleiben_stehen() {
        assert_eq!(App::tag_text("kein-datum"), "kein-datum");
        assert_eq!(App::tag_text(""), "");
    }

    /// `tw` haengt am globalen Schalter. Der Test setzt ihn und raeumt
    /// ihn wieder weg; sonst faerbte er auf andere Tests ab.
    #[test]
    fn tw_waehlt_nach_dem_schalter() {
        let vorher = TOUCH.load(Ordering::Relaxed);
        TOUCH.store(false, Ordering::Relaxed);
        assert_eq!(tw(11.0, 17.0), 11.0);
        assert_eq!(App::kv_label_w(), App::KV_LABEL_W);
        TOUCH.store(true, Ordering::Relaxed);
        assert_eq!(tw(11.0, 17.0), 17.0);
        assert_eq!(App::kv_label_w(), App::KV_LABEL_W_TOUCH);
        TOUCH.store(vorher, Ordering::Relaxed);
    }

    #[test]
    fn entladung_bekommt_ein_minus() {
        assert_eq!(App::mit_vorzeichen(1832.6, true), "-1832.6");
        assert_eq!(App::mit_vorzeichen(1832.6, false), "1832.6");
        // Die Null bekommt keins: "-0.0" sieht nach einem Fehler aus.
        assert_eq!(App::mit_vorzeichen(0.0, true), "0.0");
        assert_eq!(App::mit_vorzeichen(0.04, true), "0.0");
    }

    #[test]
    fn zeit_wird_als_stunden_und_minuten_geschrieben() {
        assert_eq!(App::x_achse(XAxis::Time, 0.0), "0:00");
        assert_eq!(App::x_achse(XAxis::Time, 1.5), "1:30");
        assert_eq!(App::x_achse(XAxis::Time, 90.0), "1:30:00");
        assert_eq!(App::x_achse(XAxis::Time, 427.0), "7:07:00");
    }

    /// Ohne Vorzeichen fielen alle Werte links der Null auf "0:00"
    /// zusammen; die Achse zeigte dann mehrfach dieselbe Beschriftung.
    #[test]
    fn negative_zeiten_behalten_ihr_vorzeichen() {
        assert_eq!(App::x_achse(XAxis::Time, -0.1), "-0:06");
        assert_eq!(App::x_achse(XAxis::Time, -0.4), "-0:24");
        assert_ne!(
            App::x_achse(XAxis::Time, -0.1),
            App::x_achse(XAxis::Time, -0.4)
        );
    }

    #[test]
    fn ladung_und_energie_bekommen_ihre_einheit() {
        assert_eq!(App::x_achse(XAxis::Capacity, 1832.6), "1833 mAh");
        assert_eq!(App::x_achse(XAxis::Energy, 250.0), "250 mWh");
    }
}


#[cfg(test)]
mod kurven_tests {
    use super::*;

    #[test]
    fn ein_schacht_mit_zwei_durchgaengen_wird_getrennt() {
        // So steht es in messwerte.csv, wenn ein Schacht erst entlaedt
        // und das Geraet danach im selben Mitschnitt mit dem Laden
        // anfaengt: die Zeit faengt wieder bei null an.
        let punkte = vec![
            [0.0, 1.30, 0.0, 0.0],
            [10.0, 1.20, 0.6, 0.7],
            [20.0, 1.10, 1.2, 1.4],
            // Zweiter Durchgang.
            [0.0, 1.25, 0.0, 0.0],
            [10.0, 1.35, 0.6, 0.8],
        ];
        let teile = in_durchgaenge_teilen(punkte);
        assert_eq!(teile.len(), 2, "zwei Durchgaenge erwartet");
        assert_eq!(teile[0].len(), 3);
        assert_eq!(teile[1].len(), 2);
        assert_eq!(teile[1][0][1], 1.25, "der zweite faengt beim Ladepunkt an");
        for teil in &teile {
            assert!(
                teil.windows(2).all(|w| w[1][0] >= w[0][0]),
                "in einem Durchgang darf die Zeit nicht zurueckspringen"
            );
        }
    }

    #[test]
    fn gleiche_zeitstempel_trennen_keinen_durchgang() {
        // Die entstehen, wenn eine Luecke keine Zeit zaehlt, weil das
        // Geraet stromlos war -- ein Durchgang bleibt es trotzdem.
        let punkte = vec![
            [0.0, 1.30, 0.0, 0.0],
            [10.0, 1.20, 0.6, 0.7],
            [10.0, 1.19, 0.6, 0.7],
            [20.0, 1.10, 1.2, 1.4],
        ];
        assert_eq!(in_durchgaenge_teilen(punkte).len(), 1);
    }

    #[test]
    fn ein_einzelner_durchgang_bleibt_einer() {
        let punkte: Vec<[f64; 4]> = (0..50)
            .map(|i| [i as f64, 1.3 - i as f64 * 0.005, i as f64, i as f64])
            .collect();
        let teile = in_durchgaenge_teilen(punkte.clone());
        assert_eq!(teile.len(), 1);
        assert_eq!(teile[0], punkte);
    }

    #[test]
    fn keine_punkte_ergeben_keinen_durchgang() {
        assert!(in_durchgaenge_teilen(Vec::new()).is_empty());
    }

    #[test]
    fn kurze_kurven_bleiben_unveraendert() {
        let pts: Vec<[f64; 2]> = (0..500).map(|i| [i as f64, 1.0]).collect();
        assert_eq!(ausduennen(pts.clone()), pts);
    }

    #[test]
    fn lange_kurven_werden_gedeckelt_und_behalten_das_ende() {
        // Acht Stunden bei fuenf Punkten je Sekunde, ein Schacht.
        let n = 144_000usize;
        let pts: Vec<[f64; 2]> = (0..n).map(|i| [i as f64, 1.0]).collect();
        let aus = ausduennen(pts);
        assert!(aus.len() <= MAX_KURVENPUNKTE, "noch {} Punkte", aus.len());
        assert_eq!(aus.first().unwrap()[0], 0.0, "Anfang fehlt");
        assert_eq!(
            aus.last().unwrap()[0],
            (n - 1) as f64,
            "der letzte Punkt muss dabei sein, sonst laeuft die Kurve nach"
        );
    }

    #[test]
    fn auch_knapp_ueber_der_grenze_bleibt_das_ende_erhalten() {
        let n = MAX_KURVENPUNKTE + 1;
        let pts: Vec<[f64; 2]> = (0..n).map(|i| [i as f64, 1.0]).collect();
        let aus = ausduennen(pts);
        assert!(aus.len() <= MAX_KURVENPUNKTE);
        assert_eq!(aus.last().unwrap()[0], (n - 1) as f64);
    }
}
