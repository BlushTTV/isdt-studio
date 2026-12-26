//! Speichern und Ausgeben der Messdaten.
//!
//! Je Lauf entsteht ein Ordner mit drei Dateien:
//!
//! * `messwerte.csv`   -- jeder aufgezeichnete Messpunkt
//! * `ergebnisse.csv`  -- Endergebnisse je Schacht, inklusive der Schwellen
//! * `ergebnisse.json` -- dasselbe strukturiert, mit den Begruendungstexten
//!
//! Dazu kommt je Durchgang eine `messreihe_…csv`, siehe `messreihe`.
//!
//! Trennzeichen ist `;`, Dezimaltrennzeichen `.`. Das importiert Excel mit
//! deutschen Einstellungen ohne Nachfrage.

use crate::lang::tr;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::analysis::CutoffResult;

/// Eingefrorenes Endergebnis eines Schachts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlotResult {
    pub slot: u8,
    pub label: String,
    /// `true`, wenn entladen wurde, `false` beim Laden.
    ///
    /// Ohne diese Angabe sind ein Lade- und ein Entladedurchgang in der
    /// Tabelle nicht zu unterscheiden, und die Schwellenauswertung ergibt
    /// nur beim Entladen einen Sinn.
    #[serde(default = "wahr")]
    pub discharging: bool,
    /// Ruhespannung kurz vor dem Anlegen der Last.
    pub u_start_v: f64,
    /// Erste Spannung unter Last.
    pub u_start_load_v: f64,
    pub u_end_v: f64,
    pub mah: f64,
    pub mwh: f64,
    pub runtime_s: f64,
    pub samples: usize,
    pub finished_at: String,
    pub finish_reason: String,
    pub chemistry: String,
    pub size: String,
    /// Letzter Kapazitaetszaehler des Geraets, zum Vergleich.
    pub dev_capacity_mah: i32,
    /// Letzter Energiezaehler des Geraets, zum Vergleich.
    pub dev_energy_mwh: i16,
    /// Innenwiderstand am Ende des Laufs, wie ihn das Geraet meldet.
    #[serde(default)]
    pub resistance_mohm: u16,
    /// Sekunden, die als Messluecke **nicht** mitgerechnet wurden --
    /// das Geraet lief in der Zeit nicht.
    ///
    /// `serde(default)`, damit Laeufe von vor dieser Fassung weiter
    /// lesbar bleiben: ein fehlendes Feld liesse sonst den ganzen
    /// Bericht als beschaedigt gelten.
    #[serde(default)]
    pub skipped_s: f64,
    /// Sekunden, die nach der Laufzeit des Geraets ergaenzt wurden --
    /// die Uhr des Rechners stand, das Geraet lief weiter.
    #[serde(default)]
    pub caught_up_s: f64,
    /// Wann der Durchgang begann, mit Zonenversatz. Leer bei Laeufen
    /// von vor dieser Angabe.
    #[serde(default)]
    pub begonnen: String,
    pub cutoffs: Vec<CutoffResult>,
    /// Die Messreihe, ein Punkt je zehn Sekunden.
    ///
    /// Haengt am Ergebnis, damit sie jeden Weg mitgeht, den das
    /// Ergebnis nimmt. Nicht im JSON: dafuer gibt es die eigene CSV.
    /// Nach dem Laden eines gespeicherten Laufs ist sie leer. `Arc`,
    /// weil die Oberflaeche die Ergebnisse je Bild kopiert.
    #[serde(skip)]
    pub reihe: std::sync::Arc<Vec<crate::messreihe::Messpunkt>>,
}

fn wahr() -> bool {
    true
}

impl SlotResult {
    /// Laufzeit als `h:mm:ss`.
    pub fn runtime_hms(&self) -> String {
        let s = self.runtime_s.round() as i64;
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    }

    pub fn cutoff(&self, v: f64) -> Option<&CutoffResult> {
        self.cutoffs.iter().find(|c| (c.cutoff_v - v).abs() < 0.001)
    }
}

/// Kopfzeile der Messwertdatei.
pub const SAMPLE_COLUMNS: &[&str] = &[
    "lauf",
    "zeit_iso",
    "t_s",
    "schacht",
    "kuerzel",
    "modus_id",
    "modus_text",
    "chemie",
    "groesse",
    "spannung_v",
    "strom_a",
    "mah",
    "mwh",
    "leistung_mw",
    // Die Leistung, die das Geraet selbst meldet -- im Gegensatz zu
    // leistung_mw, das aus Spannung mal Strom gerechnet ist. Beide
    // nebeneinander zeigen, ob der gemeldete Strom zu den uebrigen
    // Angaben des Geraets passt.
    "dev_leistung_roh",
    "dev_kapazitaet_mah",
    "dev_energie_mwh",
    "dev_zeit_s",
    "temperatur_c",
    "innentemperatur_c",
    "widerstand_mohm",
    "fortschritt_pct",
];

/// Schreibt die Messwerte eines Laufs fortlaufend mit.
/// Macht aus einem Zahlenfeld eines mit Dezimalkomma.
///
/// Nur rein numerische Felder werden angefasst. Ein Zeitstempel wie
/// `2026-12-16T13:37:14.445` enthaelt Buchstaben und Doppelpunkte und
/// bleibt damit unberuehrt -- sonst waere er hinterher unlesbar.
pub fn decimal_comma(field: &str) -> String {
    let numeric = !field.is_empty()
        && field.chars().any(|c| c.is_ascii_digit())
        && field
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == '+');
    if numeric {
        field.replace('.', ",")
    } else {
        field.to_string()
    }
}

/// Maskiert ein Feld, wenn es das Trennzeichen enthaelt.
///
/// Ohne das zerlegt ein Kuerzel wie `Varta;AAA` die Zeile in eine
/// Spalte zu viel, und alles dahinter rutscht: die Spannung landet in
/// der Stromspalte. Das Kuerzel tippt der Benutzer ein, ein Semikolon
/// darin ist also jederzeit moeglich. Regel wie in RFC 4180: in
/// Anfuehrungszeichen setzen, innenliegende verdoppeln.
pub fn csv_feld(f: &str) -> String {
    if f.contains(';') || f.contains('"') || f.contains('\n') || f.contains('\r') {
        format!("\"{}\"", f.replace('"', "\"\""))
    } else {
        f.to_string()
    }
}

/// Zerlegt eine CSV-Zeile und achtet dabei auf Anfuehrungszeichen.
///
/// Das Gegenstueck zu [`csv_feld`]. Ein schlichtes `split(';')` wuerde
/// ein maskiertes Feld wieder auseinanderreissen.
pub fn csv_zerlegen(zeile: &str) -> Vec<String> {
    let mut felder = Vec::new();
    let mut feld = String::new();
    let mut in_zitat = false;
    let mut zeichen = zeile.chars().peekable();
    while let Some(c) = zeichen.next() {
        match c {
            '"' if in_zitat => {
                // Zwei hintereinander sind ein echtes Anfuehrungszeichen.
                if zeichen.peek() == Some(&'"') {
                    zeichen.next();
                    feld.push('"');
                } else {
                    in_zitat = false;
                }
            }
            '"' if feld.is_empty() => in_zitat = true,
            ';' if !in_zitat => felder.push(std::mem::take(&mut feld)),
            _ => feld.push(c),
        }
    }
    felder.push(feld);
    felder
}

/// Liest eine Zahl, mit Punkt oder Komma als Dezimaltrenner.
///
/// Geschrieben wird auf Wunsch mit Komma; gelesen wurde bisher nur mit
/// Punkt. Wer das Komma eingeschaltet hatte, bekam im Vergleich leere
/// Kurven, weil jeder Messpunkt beim Einlesen durchfiel.
pub fn zahl(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.contains(',') {
        s.replace(',', ".").parse().ok()
    } else {
        s.parse().ok()
    }
}

/// Setzt eine Zeile zusammen, auf Wunsch mit Dezimalkomma.
/// Spalten mit Text, die kein Dezimalkomma bekommen duerfen.
///
/// `decimal_comma` kann einem Feld nicht ansehen, ob es eine Zahl
/// sein soll: ein Kuerzel wie "1.2" besteht nur aus Ziffern und
/// Punkt und wurde frueher zu "1,2" -- in der CSV stand dann ein
/// anderes Kuerzel als im JSON und in den Einstellungen.
const SAMPLE_TEXT: &[usize] = &[4]; // kuerzel
const ERGEBNIS_TEXT: &[usize] = &[0, 11]; // kuerzel, grund

/// Die Kennzeichnung, an der Excel unter Windows UTF-8 erkennt.
///
/// Ohne sie liest es eine CSV nach der Landes-Codepage, und aus
/// "entlädt" wird "entlÃ¤dt". Geschrieben wird sie nur zusammen mit
/// dem Dezimalkomma: wer das einschaltet, zielt auf genau dieses
/// Excel. Wer Punkt behaelt, will die Datei meist weiterverarbeiten,
/// und dort stoert eine BOM mehr als sie hilft.
pub const BOM: &str = "\u{feff}";

/// Nimmt eine fuehrende BOM weg, falls eine da ist.
///
/// Noetig fuer die eigenen Dateien, seit sie mit Dezimalkomma eine
/// bekommen -- und ebenso fuer von Hand bearbeitete: der Windows-
/// Editor setzt beim Speichern als "UTF-8" eine davor. Ohne das
/// klebt sie am ersten Spaltennamen, und beim JSON scheitert schon
/// das Einlesen.
pub fn ohne_bom(s: &str) -> &str {
    s.strip_prefix(BOM).unwrap_or(s)
}

fn join_row(fields: &[String], comma: bool, text_spalten: &[usize]) -> String {
    fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let f = if comma && !text_spalten.contains(&i) {
                decimal_comma(f)
            } else {
                f.clone()
            };
            csv_feld(&f)
        })
        .collect::<Vec<_>>()
        .join(";")
}

pub struct RunWriter {
    pub dir: PathBuf,
    sink: BufWriter<File>,
    pub rows: u64,
    /// Zahlen mit Komma statt Punkt schreiben.
    comma: bool,
}

impl RunWriter {
    /// Legt den Ordner an und schreibt die Kopfzeile.
    pub fn create(base: &Path, run_id: &str, comma: bool) -> Result<Self> {
        let dir = base.join(run_id);
        fs::create_dir_all(&dir)
            .with_context(|| tf!("Ordner {} liess sich nicht anlegen", "Could not create folder {}", pfad_kurz(&dir)))?;
        let path = dir.join("messwerte.csv");
        let file = File::create(&path)
            .with_context(|| tf!("{} liess sich nicht anlegen", "Could not create {}", pfad_kurz(&path)))?;
        let mut sink = BufWriter::new(file);
        if comma {
            write!(sink, "{BOM}")?;
        }
        writeln!(sink, "{}", SAMPLE_COLUMNS.join(";"))?;
        Ok(Self {
            dir,
            sink,
            rows: 0,
            comma,
        })
    }

    /// Haengt eine Zeile an.
    pub fn write_row(&mut self, fields: &[String]) -> Result<()> {
        writeln!(
            self.sink,
            "{}",
            join_row(fields, self.comma, SAMPLE_TEXT)
        )?;
        self.rows += 1;
        // Alle 20 Zeilen auf die Platte durchreichen, damit ein Absturz
        // nicht Stunden an Messung mitnimmt.
        if self.rows % 20 == 0 {
            self.sink.flush()?;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        self.sink.flush()?;
        Ok(())
    }
}

/// Die Fassung dieses Programms, wie sie in Cargo.toml steht.
pub const STUDIO_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Kopf einer Ergebnisdatei.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub run_id: String,
    pub note: String,
    pub started: String,
    pub device_model: String,
    pub device_name: String,
    /// Fassung der **Geraete**-Firmware, etwa "2.0.0.3".
    ///
    /// Nicht die des Programms -- die steht in `studio_version`. Der
    /// Name bleibt, weil ihn die bereits geschriebenen Dateien tragen.
    pub app_version: String,
    /// Fassung von ISDT Studio, die diesen Lauf geschrieben hat.
    ///
    /// Seit es mehr als eine Fassung gibt, laesst sich ohne diesen
    /// Eintrag nicht mehr sagen, mit welchem Stand ein alter Lauf
    /// aufgenommen wurde -- und damit auch nicht, ob eine Aenderung an
    /// der Rechnung ihn betrifft.
    ///
    /// `serde(default)` ist Pflicht: ohne das waeren alle vor dieser
    /// Fassung geschriebenen `ergebnisse.json` nicht mehr lesbar und
    /// alle gespeicherten Laeufe auf einen Schlag "unvollstaendig".
    /// Dort bleibt das Feld leer, und das ist die ehrliche Antwort --
    /// es ist nicht bekannt.
    #[serde(default)]
    pub studio_version: String,
    pub cutoff_v: f64,
    pub cutoffs: Vec<f64>,
    pub results: Vec<SlotResult>,
}

/// Schreibt `ergebnisse.json`, `ergebnisse.csv` und die Messreihen.
pub fn write_report(dir: &Path, report: &RunReport, comma: bool) -> Result<()> {
    fs::create_dir_all(dir)?;

    let json = serde_json::to_string_pretty(report).context(tr("JSON liess sich nicht bauen", "Could not build the JSON"))?;
    schreibe_atomar(&dir.join("ergebnisse.json"), json.as_bytes())
        .context(tr("ergebnisse.json liess sich nicht schreiben", "Could not write ergebnisse.json"))?;

    // Ein Fehler hier haelt die Ergebnisse nicht auf -- die sind
    // wichtiger. Gemeldet wird er am Ende trotzdem.
    let mut reihenfehler = None;
    let reihen: Vec<String> = report
        .results
        .iter()
        .map(|r| match crate::messreihe::schreiben(dir, r, comma) {
            Ok(name) => name.unwrap_or_default(),
            Err(e) => {
                reihenfehler.get_or_insert(e);
                String::new()
            }
        })
        .collect();

    let mut head: Vec<String> = vec![
        "kuerzel".into(),
        "schacht".into(),
        "art".into(),
        "start_spannung_v".into(),
        "start_spannung_last_v".into(),
        "end_spannung_v".into(),
        "mah".into(),
        "mwh".into(),
        "laufzeit_s".into(),
        "laufzeit_hms".into(),
        "messpunkte".into(),
        "grund".into(),
        "dev_kapazitaet_mah".into(),
        "dev_energie_mwh".into(),
        "widerstand_mohm".into(),
        "luecke_s".into(),
        "nachgetragen_s".into(),
    ];
    for c in &report.cutoffs {
        head.push(format!("mah_{c:.2}V"));
        head.push(format!("mwh_{c:.2}V"));
        head.push(format!("geschaetzt_{c:.2}V"));
    }
    // Ganz hinten, damit sich in vorhandenen Tabellen nichts verschiebt.
    head.push("messreihe".into());

    let mut out = String::new();
    if comma {
        out.push_str(BOM);
    }
    out.push_str(&head.join(";"));
    out.push('\n');

    for (r, reihe) in report.results.iter().zip(reihen) {
        let mut row = vec![
            r.label.clone(),
            (r.slot + 1).to_string(),
            if r.discharging { "entladen" } else { "geladen" }.to_string(),
            format!("{:.3}", r.u_start_v),
            format!("{:.3}", r.u_start_load_v),
            format!("{:.3}", r.u_end_v),
            format!("{:.1}", r.mah),
            format!("{:.1}", r.mwh),
            format!("{:.1}", r.runtime_s),
            r.runtime_hms(),
            r.samples.to_string(),
            r.finish_reason.clone(),
            r.dev_capacity_mah.to_string(),
            r.dev_energy_mwh.to_string(),
            r.resistance_mohm.to_string(),
            format!("{:.0}", r.skipped_s),
            format!("{:.0}", r.caught_up_s),
        ];
        for c in &report.cutoffs {
            match r.cutoff(*c) {
                Some(cr) => {
                    row.push(format!("{:.1}", cr.mah));
                    row.push(format!("{:.1}", cr.mwh));
                    row.push(if cr.extrapolated { "ja" } else { "nein" }.into());
                }
                None => {
                    row.push(String::new());
                    row.push(String::new());
                    row.push(String::new());
                }
            }
        }
        row.push(reihe);
        out.push_str(&join_row(&row, comma, ERGEBNIS_TEXT));
        out.push('\n');
    }

    schreibe_atomar(&dir.join("ergebnisse.csv"), out.as_bytes())
        .context(tr("ergebnisse.csv liess sich nicht schreiben", "Could not write ergebnisse.csv"))?;
    match reihenfehler {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Listet die gespeicherten Laeufe, neueste zuerst.
///
/// Im Browser gibt es kein Dateisystem; dort kommen die fest
/// eingebauten Demo-Laeufe. Weil `run_overview` nur ueber diese
/// Funktion und `load_report` geht, stimmt die Uebersicht damit von
/// selbst -- die Ansicht musste nicht angefasst werden.
#[cfg(target_arch = "wasm32")]
pub fn list_runs(_base: &Path) -> Vec<String> {
    crate::demo::lauf_kennungen()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn list_runs(base: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(base) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort_by(|a, b| b.cmp(a));
    out
}

/// Kuerzt einen Pfad fuer die Anzeige.
///
/// In einer Meldung, die auf dem Bildschirm steht, hat der Heimatordner
/// nichts verloren: er enthaelt den Benutzernamen. Wer ein Bildschirmfoto
/// weitergibt -- in einem Fehlerbericht, in einem Forum --, gibt ihn sonst
/// mit weiter, ohne es zu merken. Angezeigt wird deshalb nur der Teil ab
/// dem Datenordner, mit der Umgebungsvariablen davor.
/// Schreibt eine Datei so, dass sie entweder vollstaendig alt oder
/// vollstaendig neu ist.
///
/// `fs::write` kuerzt die vorhandene Datei erst auf null und schreibt
/// dann. Trifft ein Absturz, ein Stromausfall oder ein volles
/// Laufwerk dieses Fenster, bleibt eine halbe Datei zurueck. Bei
/// `ergebnisse.json` waere das schwer: sie wird nach jedem fertigen
/// Schacht neu geschrieben und ist der einzige Ort, an dem die
/// ausgewerteten Ergebnisse stehen -- die Messwerte retten sie nicht.
///
/// Darum erst daneben schreiben, dann hinueberschieben. `rename` ist
/// innerhalb eines Ordners auf allen drei Systemen unteilbar genug.
///
/// Steht auch in der Browser-Fassung, weil `write_report` dort
/// mituebersetzt wird; aufgerufen wird es im Browser nicht.
pub fn schreibe_atomar(ziel: &Path, inhalt: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let Some(ordner) = ziel.parent() else {
        return fs::write(ziel, inhalt);
    };
    let name = ziel.file_name().unwrap_or_default().to_string_lossy();
    let neben = ordner.join(format!(".{name}.neu"));

    {
        let mut f = fs::File::create(&neben)?;
        f.write_all(inhalt)?;
        // Ohne das Durchreichen steht nach einem Stromausfall zwar der
        // Name richtig, aber der Inhalt noch im Zwischenspeicher.
        f.sync_all()?;
    }
    match fs::rename(&neben, ziel) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&neben);
            Err(e)
        }
    }
}

pub fn pfad_kurz(p: &Path) -> String {
    let voll = p.to_string_lossy().replace('\\', "/");

    // Zuerst der Datenordner: daraus wird %APPDATA% bzw. ~.
    let (marke, basis) = if cfg!(target_os = "windows") {
        ("%APPDATA%", std::env::var_os("APPDATA"))
    } else {
        ("~", std::env::var_os("HOME"))
    };
    if let Some(b) = basis {
        let b = b.to_string_lossy().replace('\\', "/");
        if !b.is_empty() {
            if let Some(rest) = voll.strip_prefix(&b) {
                return format!("{marke}{}", rest.replace('/', std::path::MAIN_SEPARATOR_STR));
            }
        }
    }

    // Sonst wenigstens den Heimatordner selbst.
    for schluessel in ["USERPROFILE", "HOME"] {
        if let Some(h) = std::env::var_os(schluessel) {
            let h = h.to_string_lossy().replace('\\', "/");
            if !h.is_empty() {
                if let Some(rest) = voll.strip_prefix(&h) {
                    return format!("~{}", rest.replace('/', std::path::MAIN_SEPARATOR_STR));
                }
            }
        }
    }

    // Liegt der Pfad ausserhalb, bleibt nur der Dateiname. Ein selbst
    // gewaehltes Ausgabeziel kann genauso einen Namen enthalten.
    p.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| tr("(Pfad)", "(path)").to_string())
}

/// Was in der Liste der Laeufe ueber einen Lauf steht.
#[derive(Clone, Debug)]
pub struct RunKurz {
    pub id: String,
    /// Tag als `2026-12-19`, zum Gruppieren.
    pub tag: String,
    /// Uhrzeit als `12:40`.
    pub zeit: String,
    /// Wie viele Schaechte ein Ergebnis beigesteuert haben.
    pub schaechte: usize,
    pub mah_gesamt: f64,
    pub notiz: String,
    /// Mit welcher Fassung von ISDT Studio der Lauf geschrieben wurde.
    ///
    /// Leer bei Laeufen aus der Zeit, bevor das mitgeschrieben wurde.
    pub studio_version: String,
    /// `false`, wenn `ergebnisse.json` fehlt oder unlesbar ist.
    ///
    /// Das passiert, wenn ein Lauf nie zu Ende kam -- etwa weil das
    /// Programm dazwischen beendet wurde. Frueher stand dafuer eine rote
    /// Fehlermeldung quer ueber der Ansicht; es ist aber kein Fehler,
    /// sondern ein Zustand, und gehoert an den Lauf geschrieben.
    pub vollstaendig: bool,
}

/// Liest zu jedem Lauf die Kurzangaben fuer die Liste.
pub fn run_overview(base: &Path) -> Vec<RunKurz> {
    list_runs(base)
        .into_iter()
        .map(|id| {
            let (tag, zeit) = match id.split_once('_') {
                Some((t, z)) => (t.to_string(), z.replace('-', ":")),
                None => (id.clone(), String::new()),
            };
            // Die Sekunden interessieren in der Liste nicht.
            let zeit = zeit.rsplit_once(':').map_or(zeit.clone(), |(v, _)| v.to_string());
            match load_report(base, &id) {
                Ok(r) => RunKurz {
                    schaechte: r.results.len(),
                    // Nur eine Richtung summieren. Vorher stand in der
                    // Laufliste bei einem Lauf mit 1800 mAh Entladung
                    // und 1900 mAh Ladung "3700 mAh" -- eine Zahl, die
                    // nichts bedeutet. Entladen zaehlt vor, weil danach
                    // gesucht wird; gab es keine Entladung, steht die
                    // geladene Menge da.
                    mah_gesamt: {
                        let entladen: f64 = r
                            .results
                            .iter()
                            .filter(|x| x.discharging)
                            .map(|x| x.mah)
                            .sum();
                        if entladen > 0.0 {
                            entladen
                        } else {
                            r.results.iter().map(|x| x.mah).sum()
                        }
                    },
                    notiz: r.note.clone(),
                    studio_version: r.studio_version.clone(),
                    vollstaendig: true,
                    id,
                    tag,
                    zeit,
                },
                Err(_) => RunKurz {
                    id,
                    tag,
                    zeit,
                    schaechte: 0,
                    mah_gesamt: 0.0,
                    notiz: String::new(),
                    studio_version: String::new(),
                    vollstaendig: false,
                },
            }
        })
        .collect()
}

/// Aendert Kuerzel und Notiz eines gespeicherten Laufs.
///
/// Bis hierher war das Kuerzel endgueltig: wer vor dem Start vergass, es
/// einzutippen, hatte einen namenlosen Lauf -- bei einem siebenstuendigen
/// Durchgang aergerlich. Geaendert werden `ergebnisse.json` und
/// `ergebnisse.csv`; `messwerte.csv` bleibt, dort steht kein Kuerzel.
///
/// `labels` ordnet jedem Ergebnis ueber seine **Stelle in der Liste**
/// ein neues Kuerzel zu, nicht ueber die Schachtnummer: ein Schacht kann
/// in einem Lauf mehrere Durchgaenge haben -- etwa wenn das Geraet nach
/// dem Entladen von selbst auf Laden umschaltet. Nach Schachtnummer
/// zugeordnet bekaemen beide dasselbe Kuerzel. Stellen, die nicht
/// genannt sind, bleiben unveraendert.
#[cfg(target_arch = "wasm32")]
pub fn rename_run(
    _base: &Path,
    _run_id: &str,
    _labels: &[(usize, String)],
    _note: Option<&str>,
    _comma: bool,
) -> Result<()> {
    anyhow::bail!(tf!("Die Demo im Browser kann nichts ändern: die Läufe sind fest eingebaut.", "The browser demo cannot change anything: the runs are built in."))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn rename_run(
    base: &Path,
    run_id: &str,
    labels: &[(usize, String)],
    note: Option<&str>,
    comma: bool,
) -> Result<()> {
    let mut report = load_report(base, run_id)?;
    for (i, neu) in labels {
        if let Some(r) = report.results.get_mut(*i) {
            r.label = neu.trim().to_string();
        }
    }
    if let Some(n) = note {
        report.note = n.trim().to_string();
    }
    write_report(&base.join(run_id), &report, comma)
}

/// Loescht den Ordner eines Laufs samt Inhalt.
///
/// Geloescht wird nur, was wirklich ein Laufordner unterhalb von `base`
/// ist. Die Kennung kommt zwar aus der eigenen Liste, aber ein Wert, der
/// am Ende in `remove_dir_all` landet, wird geprueft und nicht geglaubt:
/// keine Trennzeichen, kein `..`, kein leerer Name, und der fertige Pfad
/// muss unterhalb des Datenordners liegen.
#[cfg(target_arch = "wasm32")]
pub fn delete_run(_base: &Path, _run_id: &str) -> Result<()> {
    anyhow::bail!(tf!("Die Demo im Browser kann nichts löschen: die Läufe sind fest eingebaut.", "The browser demo cannot delete anything: the runs are built in."))
}

/// Loescht mehrere Laeufe. Zurueck kommt, welche es wurden, und was
/// schiefging.
///
/// Ein Fehlschlag haelt die anderen nicht auf. Sonst bliebe bei einem
/// einzigen gesperrten Ordner der ganze Rest liegen, und der Benutzer
/// saehe nicht, was nun geloescht ist und was nicht.
pub fn delete_runs(base: &Path, ids: &[String]) -> (Vec<String>, Vec<String>) {
    let mut geloescht = Vec::new();
    let mut fehler = Vec::new();
    for id in ids {
        match delete_run(base, id) {
            Ok(()) => geloescht.push(id.clone()),
            Err(e) => fehler.push(format!("{id}: {e}")),
        }
    }
    (geloescht, fehler)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn delete_run(base: &Path, run_id: &str) -> Result<()> {
    // `components()` behaelt einen fuehrenden Punkt als CurDir, "."
    // hat also genau einen Bestandteil und kaeme sonst durch -- und
    // `basis.join(".")` ist der Datenordner selbst, den remove_dir_all
    // dann ganz abraeumen wuerde. Deshalb muss der eine Bestandteil
    // ein gewoehnlicher Name sein; das faengt ".", "..", Wurzel- und
    // Laufwerksformen in einem ab.
    let einfacher_name = matches!(
        Path::new(run_id).components().next(),
        Some(std::path::Component::Normal(_))
    );
    if run_id.is_empty()
        || run_id.contains(['/', '\\', ':'])
        || run_id.contains("..")
        || !einfacher_name
        || Path::new(run_id).components().count() != 1
    {
        anyhow::bail!(tf!("{run_id} ist keine gueltige Laufkennung", "{run_id} is not a valid run ID"));
    }
    // Der Datenordner wird einmal aufgeloest, und die oben geprüfte
    // Kennung wird daran gehaengt.
    //
    // Frueher standen hier zwei getrennte canonicalize-Aufrufe, deren
    // Ergebnisse verglichen wurden. Das sieht sicherer aus, ist aber
    // zerbrechlich: wo Pfade umgeleitet werden -- Ordnerumleitung,
    // Verbindungspunkt, Netzlaufwerk, virtualisiertes AppData -- loesen
    // Ordner und Unterordner verschieden auf, und dann scheitert das
    // Loeschen an der Pruefung statt an einem echten Problem. Genau das
    // ist vorgekommen: der Datenordner loeste nach AppData\Roaming auf,
    // der Lauf darin nach einem umgeleiteten Zwischenspeicher.
    //
    // Sicher ist es trotzdem: die Kennung hat keinen Trenner, kein ".."
    // und genau einen Bestandteil, liegt also zwingend direkt im
    // Datenordner.
    let basis = base
        .canonicalize()
        .with_context(|| tf!("{} ist nicht erreichbar", "{} is not reachable", pfad_kurz(base)))?;
    let ziel = basis.join(run_id);
    // Was den Weg aus dem Ordner herausfuehren koennte, ist eine
    // Verknuepfung. Die wird nicht verfolgt und nicht geloescht.
    let art = fs::symlink_metadata(&ziel)
        .with_context(|| tf!("{run_id} ist nicht im Datenordner", "{run_id} is not in the data folder"))?
        .file_type();
    if art.is_symlink() {
        anyhow::bail!(tf!("{run_id} ist eine Verknuepfung und wird nicht geloescht", "{run_id} is a link and will not be deleted"));
    }
    if !art.is_dir() {
        anyhow::bail!(tf!("{run_id} ist kein Ordner", "{run_id} is not a folder"));
    }
    fs::remove_dir_all(&ziel)
        .with_context(|| tf!("{} liess sich nicht loeschen", "Could not delete {}", pfad_kurz(&ziel)))?;
    Ok(())
}

/// Laedt den Bericht eines gespeicherten Laufs.
#[cfg(target_arch = "wasm32")]
pub fn load_report(_base: &Path, run_id: &str) -> Result<RunReport> {
    crate::demo::lauf_bericht(run_id)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_report(base: &Path, run_id: &str) -> Result<RunReport> {
    let path = base.join(run_id).join("ergebnisse.json");
    let text = fs::read_to_string(&path)
        .with_context(|| tf!("{} liess sich nicht lesen", "Could not read {}", pfad_kurz(&path)))?;
    serde_json::from_str(ohne_bom(&text)).context(tr("ergebnisse.json ist beschaedigt", "ergebnisse.json is damaged"))
}

#[cfg(test)]
mod csv_tests {
    use super::*;

    #[test]
    fn semikolon_im_kuerzel_zerlegt_die_zeile_nicht() {
        // Vorher zerriss "Varta;AAA" die Zeile in eine Spalte zu viel,
        // und alles dahinter rutschte um eins.
        let zeile = join_row(
            &["Varta;AAA".into(), "1".into(), "1.234".into()],
            false,
            &[],
        );
        let f = csv_zerlegen(&zeile);
        assert_eq!(f.len(), 3, "Zeile: {zeile}");
        assert_eq!(f[0], "Varta;AAA");
        assert_eq!(f[2], "1.234");
    }

    #[test]
    fn anfuehrungszeichen_im_kuerzel_ueberleben() {
        let zeile = join_row(&[r#"Zelle "A""#.into(), "2".into()], false, &[]);
        let f = csv_zerlegen(&zeile);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0], r#"Zelle "A""#);
    }

    #[test]
    fn zeilenumbruch_im_kuerzel_bleibt_ein_feld() {
        let zeile = join_row(&["oben\nunten".into(), "3".into()], false, &[]);
        assert_eq!(csv_zerlegen(&zeile).len(), 2);
    }

    #[test]
    fn dezimalkomma_laesst_sich_wieder_lesen() {
        // Der Fehler, der die Vergleichskurven leer liess: geschrieben
        // mit Komma, gelesen mit parse::<f64>() -- jeder Punkt fiel durch.
        let zeile = join_row(&["1".into(), "0.792".into(), "-1.5".into()], true, &[]);
        assert!(zeile.contains("0,792"), "Zeile: {zeile}");
        let f = csv_zerlegen(&zeile);
        assert_eq!(zahl(&f[1]), Some(0.792));
        assert_eq!(zahl(&f[2]), Some(-1.5));
    }

    #[test]
    fn zahl_liest_beide_schreibweisen() {
        assert_eq!(zahl("0.792"), Some(0.792));
        assert_eq!(zahl("0,792"), Some(0.792));
        assert_eq!(zahl(" 12 "), Some(12.0));
        assert_eq!(zahl("keine"), None);
        assert_eq!(zahl(""), None);
    }

    #[test]
    fn eine_echte_alte_zeile_wird_unveraendert_zerlegt() {
        // Rueckwaertsgang: die Dateien, die es schon gibt, sind
        // unmaskiert und mit Punkt geschrieben. Der neue Leser darf
        // daran nichts anders machen als das alte split(';').
        let zeile = "2026-12-18_11-42-44;2026-12-18T11:42:44.519;0.000;1;;6;entlädt;\
                     Typ 4;AAA;1.418;-0.023;0.000;0.000;32.6;-31;0;0;1;26;25;;";
        let f = csv_zerlegen(zeile);
        let alt: Vec<&str> = zeile.split(';').collect();
        assert_eq!(f.len(), alt.len(), "gleiche Spaltenzahl wie frueher");
        assert_eq!(f, alt, "gleiche Felder wie frueher");
        assert_eq!(zahl(&f[9]), Some(1.418));
        assert_eq!(zahl(&f[10]), Some(-0.023));
        // Das Kuerzel ist leer -- das muss ein leeres Feld bleiben und
        // darf die Spalten nicht verschieben.
        assert_eq!(f[4], "");
    }

    #[test]
    fn gewoehnliche_zeilen_bleiben_unveraendert() {
        // Maskiert wird nur, wo noetig: alte Dateien und fremde
        // Werkzeuge sollen nichts Neues zu sehen bekommen.
        let zeile = join_row(&["GG".into(), "1".into(), "1.234".into()], false, &[]);
        assert_eq!(zeile, "GG;1;1.234");
    }
}

#[cfg(test)]
mod loeschen_tests {
    use super::*;

    fn tempbasis(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("isdt-test-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn ein_kuerzel_das_wie_eine_zahl_aussieht_bleibt_unangetastet() {
        // "1.2" besteht nur aus Ziffern und Punkt. Frueher stand in
        // der CSV "1,2" und im JSON "1.2" -- dieselbe Zelle unter zwei
        // Namen.
        let felder: Vec<String> = vec!["1.2".into(), "3".into(), "0.792".into()];
        let zeile = join_row(&felder, true, &[0]);
        assert_eq!(zeile, "1.2;3;0,792");
    }

    #[test]
    fn eine_bom_am_anfang_stoert_das_lesen_nicht() {
        assert_eq!(ohne_bom("\u{feff}lauf;zeit"), "lauf;zeit");
        assert_eq!(ohne_bom("lauf;zeit"), "lauf;zeit", "ohne BOM unveraendert");
    }

    #[test]
    fn ein_bericht_mit_bom_laesst_sich_lesen() {
        // So speichert der Windows-Editor, wenn jemand ein Kuerzel von
        // Hand ausbessert. Frueher galt der Lauf danach als
        // unvollstaendig und liess sich nicht mehr bearbeiten.
        let basis = tempbasis("bom");
        let dir = basis.join("2026-12-19_12-00-00");
        fs::create_dir_all(&dir).unwrap();
        // Von Hand gebaut statt ueber den Schreiber: hier geht es nur
        // um das Zeichen am Anfang.
        let json = r#"{"run_id":"2026-12-19_12-00-00","note":"","started":"",
            "device_model":"","device_name":"","app_version":"","studio_version":"",
            "cutoff_v":0.9,"cutoffs":[],"results":[]}"#;
        fs::write(dir.join("ergebnisse.json"), format!("{BOM}{json}")).unwrap();

        let gelesen = load_report(&basis, "2026-12-19_12-00-00").expect("mit BOM lesbar");
        assert_eq!(gelesen.run_id, "2026-12-19_12-00-00");
        let _ = fs::remove_dir_all(&basis);
    }

    #[test]
    fn kopfzeile_und_datenzeilen_haben_gleich_viele_spalten() {
        // Zwei neue Spalten sind schnell an einer Stelle eingetragen
        // und an der anderen vergessen. Faellt das nicht auf, stehen
        // in der Tabellenkalkulation alle folgenden Werte unter der
        // falschen Ueberschrift -- und niemand merkt es, weil die
        // Zahlen fuer sich plausibel aussehen.
        let basis = tempbasis("spalten");
        for (komma, name) in [(false, "Punkt"), (true, "Komma")] {
            let dir = basis.join(format!("lauf-{name}"));
            fs::create_dir_all(&dir).unwrap();
            let bericht = RunReport {
                run_id: format!("lauf-{name}"),
                note: "Notiz; mit Semikolon\nund Zeilenumbruch".into(),
                started: String::new(),
                device_model: String::new(),
                device_name: String::new(),
                app_version: String::new(),
                studio_version: STUDIO_VERSION.to_string(),
                cutoff_v: 0.9,
                cutoffs: vec![1.00, 0.90, 0.80],
                results: vec![SlotResult {
                    slot: 0,
                    label: "Varta;AAA \"gut\"".into(),
                    discharging: true,
                    u_start_v: 1.5,
                    u_start_load_v: 1.4,
                    u_end_v: 0.9,
                    mah: 1832.6,
                    mwh: 2100.0,
                    runtime_s: 25637.0,
                    samples: 9001,
                    finished_at: String::new(),
                    finish_reason: "Gerät beendete; den Durchgang".into(),
                    chemistry: String::new(),
                    size: "AAA".into(),
                    resistance_mohm: 641,
                    skipped_s: 1234.0,
                    caught_up_s: 7.0,
                    begonnen: String::new(),
                    reihe: Default::default(),
                    dev_capacity_mah: -1670,
                    dev_energy_mwh: 0,
                    cutoffs: Vec::new(),
                }],
            };
            write_report(&dir, &bericht, komma).unwrap();
            let csv = fs::read_to_string(dir.join("ergebnisse.csv")).unwrap();
            let text = ohne_bom(&csv);
            let mut zeilen = text.lines();
            let kopf = csv_zerlegen(zeilen.next().expect("Kopfzeile"));
            let mut gezaehlt = 0;
            for zeile in zeilen {
                if zeile.trim().is_empty() {
                    continue;
                }
                let f = csv_zerlegen(zeile);
                assert_eq!(
                    f.len(),
                    kopf.len(),
                    "{name}: Kopfzeile hat {} Spalten, die Datenzeile {}",
                    kopf.len(),
                    f.len()
                );
                gezaehlt += 1;
            }
            assert!(gezaehlt > 0, "{name}: keine Datenzeile geprueft");
            assert!(
                kopf.iter().any(|k| k == "luecke_s"),
                "{name}: die Spalte fuer die Messluecke fehlt"
            );
        }
        let _ = fs::remove_dir_all(&basis);
    }

    #[test]
    fn ein_lauf_von_vor_den_lueckenfeldern_bleibt_lesbar() {
        // Die zwei neuen Felder duerfen alte Laeufe nicht unlesbar
        // machen. Ohne `serde(default)` scheitert nicht nur das eine
        // Feld, sondern der ganze Bericht gilt als beschaedigt und
        // verschwindet aus der Uebersicht -- bei einem Nutzer waeren
        // das seine gesammelten Messungen.
        let json = r#"{"run_id":"2026-12-18_11-42-44","note":"","started":"",
            "device_model":"C4EVO","device_name":"","app_version":"","studio_version":"",
            "cutoff_v":0.9,"cutoffs":[0.9],"results":[
              {"slot":0,"label":"GG","discharging":true,"u_start_v":1.52,
               "u_start_load_v":1.39,"u_end_v":0.9,"mah":1832.6,"mwh":2100.0,
               "runtime_s":25637.0,"samples":9001,"finished_at":"","finish_reason":"",
               "chemistry":"","size":"AAA","dev_capacity_mah":-1670,
               "dev_energie_mwh":0,"dev_energy_mwh":0,"resistance_mohm":641,"cutoffs":[]}
            ]}"#;
        let bericht: RunReport = serde_json::from_str(json).expect("alte Fassung lesbar");
        let r = &bericht.results[0];
        assert_eq!(r.label, "GG");
        assert_eq!(r.skipped_s, 0.0, "ohne Angabe heisst: keine Luecke");
        assert_eq!(r.caught_up_s, 0.0);
    }

    #[test]
    fn atomar_schreiben_ersetzt_und_laesst_nichts_liegen() {
        let basis = tempbasis("atomar");
        let ziel = basis.join("ergebnisse.json");
        schreibe_atomar(&ziel, b"{\"a\":1}").unwrap();
        assert_eq!(fs::read_to_string(&ziel).unwrap(), "{\"a\":1}");

        // Zweites Schreiben ersetzt vollstaendig, auch wenn es kuerzer
        // ist -- kein Rest der alten Fassung bleibt stehen.
        schreibe_atomar(&ziel, b"{}").unwrap();
        assert_eq!(fs::read_to_string(&ziel).unwrap(), "{}");

        // Und die Nebendatei ist wieder weg; sonst taucht sie als
        // vermeintlicher Lauf in der Liste auf.
        let uebrig: Vec<String> = fs::read_dir(&basis)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(uebrig, vec!["ergebnisse.json".to_string()], "{uebrig:?}");
        let _ = fs::remove_dir_all(&basis);
    }

    #[test]
    fn loescht_genau_den_angegebenen_lauf() {
        let basis = tempbasis("loeschen");
        fs::create_dir_all(basis.join("2026-12-19_12-00-00")).unwrap();
        fs::create_dir_all(basis.join("2026-12-19_13-00-00")).unwrap();
        fs::write(basis.join("2026-12-19_12-00-00/messwerte.csv"), "x").unwrap();

        delete_run(&basis, "2026-12-19_12-00-00").unwrap();

        assert!(!basis.join("2026-12-19_12-00-00").exists());
        assert!(basis.join("2026-12-19_13-00-00").exists(), "der andere Lauf bleibt");
        let _ = fs::remove_dir_all(&basis);
    }

    /// Ein gesperrter oder fehlender Lauf darf die anderen nicht
    /// aufhalten -- sonst bleibt beim Loeschen einer Auswahl der Rest
    /// unangetastet liegen.
    #[test]
    fn ein_fehlschlag_haelt_die_anderen_nicht_auf() {
        let basis = tempbasis("mehrere");
        for t in ["12-00-00", "13-00-00", "14-00-00"] {
            fs::create_dir_all(basis.join(format!("2026-12-19_{t}"))).unwrap();
        }
        let ids = vec![
            "2026-12-19_12-00-00".to_string(),
            "gibt-es-nicht".to_string(),
            "2026-12-19_14-00-00".to_string(),
        ];

        let (geloescht, fehler) = delete_runs(&basis, &ids);

        assert_eq!(geloescht.len(), 2, "die beiden echten Laeufe sind weg");
        assert!(!geloescht.contains(&"gibt-es-nicht".to_string()));
        assert_eq!(fehler.len(), 1, "einer bleibt als Fehler uebrig");
        assert!(fehler[0].starts_with("gibt-es-nicht"), "{:?}", fehler);
        assert!(!basis.join("2026-12-19_12-00-00").exists());
        assert!(!basis.join("2026-12-19_14-00-00").exists());
        assert!(
            basis.join("2026-12-19_13-00-00").exists(),
            "was nicht in der Auswahl war, bleibt"
        );
        let _ = fs::remove_dir_all(&basis);
    }

    /// Legt eine Ordnerverknuepfung an. Windows erlaubt das nur mit
    /// Entwicklermodus oder erhoehten Rechten; sonst wird der Test
    /// uebersprungen statt falsch zu melden.
    fn verknuepfe(ziel: &Path, link: &Path) -> bool {
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_dir(ziel, link).is_ok()
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(ziel, link).is_ok()
        }
    }

    /// Der Datenordner darf ueber eine Verknuepfung erreicht werden.
    ///
    /// Genau hier lag der Fehler: zwei getrennt aufgeloeste Pfade
    /// wurden verglichen, und wo etwas umgeleitet ist, gehen die
    /// auseinander. Dann liess sich ein voellig gewoehnlicher Lauf
    /// nicht mehr loeschen.
    #[test]
    fn der_datenordner_darf_umgeleitet_sein() {
        let wurzel = tempbasis("umgeleitet");
        let echt = wurzel.join("echt");
        fs::create_dir_all(echt.join("laeufe/2026-12-19_12-00-00")).unwrap();
        fs::write(echt.join("laeufe/2026-12-19_12-00-00/messwerte.csv"), "x").unwrap();

        let link = wurzel.join("zeiger");
        if !verknuepfe(&echt, &link) {
            eprintln!("uebersprungen: keine Verknuepfungen erlaubt");
            return;
        }

        delete_run(&link.join("laeufe"), "2026-12-19_12-00-00").unwrap();
        assert!(!echt.join("laeufe/2026-12-19_12-00-00").exists());
        let _ = fs::remove_dir_all(&wurzel);
    }

    /// Eine Verknuepfung im Datenordner wird nicht verfolgt.
    ///
    /// Sie ist der einzige Weg, mit einer gueltigen Kennung aus dem
    /// Ordner herauszuzeigen -- `remove_dir_all` darf dem nicht folgen.
    #[test]
    fn eine_verknuepfung_wird_nicht_geloescht() {
        let wurzel = tempbasis("verknuepfung");
        let basis = wurzel.join("laeufe");
        let fremd = wurzel.join("fremd");
        fs::create_dir_all(&basis).unwrap();
        fs::create_dir_all(&fremd).unwrap();
        fs::write(fremd.join("wichtig.txt"), "nicht anfassen").unwrap();

        let link = basis.join("2026-12-19_12-00-00");
        if !verknuepfe(&fremd, &link) {
            eprintln!("uebersprungen: keine Verknuepfungen erlaubt");
            return;
        }

        assert!(delete_run(&basis, "2026-12-19_12-00-00").is_err());
        assert!(fremd.join("wichtig.txt").exists(), "der fremde Ordner bleibt");
        let _ = fs::remove_dir_all(&wurzel);
    }

    /// Die Kennung kommt zwar aus der eigenen Liste, landet aber in
    /// `remove_dir_all`. Ein Wert an so einer Stelle wird geprueft.
    #[test]
    fn nichts_ausserhalb_des_datenordners() {
        let basis = tempbasis("ausbruch");
        let nachbar = basis.parent().unwrap().join("isdt-test-nachbar");
        let _ = fs::create_dir_all(&nachbar);
        fs::write(nachbar.join("wichtig.txt"), "bitte behalten").unwrap();

        // "." sah lange harmlos aus: genau ein Bestandteil, kein
        // Trenner, kein "..". Es ist aber der Datenordner selbst.
        for boese in [
            "..",
            "../isdt-test-nachbar",
            "..\\isdt-test-nachbar",
            "",
            ".",
            "/etc",
            "C:\\Windows",
        ] {
            assert!(
                delete_run(&basis, boese).is_err(),
                "{boese} haette abgelehnt werden muessen"
            );
        }
        assert!(nachbar.join("wichtig.txt").exists(), "der Nachbarordner ist unberuehrt");
        assert!(basis.is_dir(), "der Datenordner selbst steht noch");
        let _ = fs::remove_dir_all(&basis);
        let _ = fs::remove_dir_all(&nachbar);
    }

    #[test]
    fn ein_lauf_ohne_bericht_gilt_als_unvollstaendig() {
        let basis = tempbasis("unvollstaendig");
        fs::create_dir_all(basis.join("2026-12-19_12-40-11")).unwrap();
        fs::write(basis.join("2026-12-19_12-40-11/messwerte.csv"), "x").unwrap();

        let liste = run_overview(&basis);
        assert_eq!(liste.len(), 1);
        assert!(!liste[0].vollstaendig);
        assert_eq!(liste[0].tag, "2026-12-19");
        assert_eq!(liste[0].zeit, "12:40", "Sekunden gehoeren nicht in die Liste");
        let _ = fs::remove_dir_all(&basis);
    }

    /// Ein vergessenes Kuerzel war bis dahin endgueltig.
    #[test]
    fn kuerzel_laesst_sich_nachtragen() {
        let basis = tempbasis("umbenennen");
        let dir = basis.join("2026-12-19_10-00-00");
        let mut r = RunReport {
            run_id: "2026-12-19_10-00-00".into(),
            note: "alt".into(),
            started: String::new(),
            device_model: "C4EVO".into(),
            device_name: String::new(),
            app_version: "0.1.0".into(),
            studio_version: STUDIO_VERSION.to_string(),
            cutoff_v: 0.9,
            cutoffs: vec![0.9],
            results: Vec::new(),
        };
        for slot in [0u8, 3u8] {
            r.results.push(SlotResult {
                slot,
                label: String::new(),
                discharging: true,
                u_start_v: 1.5,
                u_start_load_v: 1.4,
                u_end_v: 0.9,
                mah: 1800.0,
                mwh: 2100.0,
                runtime_s: 3600.0,
                samples: 10,
                finished_at: String::new(),
                finish_reason: String::new(),
                chemistry: "Alkaline".into(),
                size: "AAA".into(),
                resistance_mohm: 0,
                skipped_s: 0.0,
                caught_up_s: 0.0,
                begonnen: String::new(),
                reihe: Default::default(),
                dev_capacity_mah: 0,
                dev_energy_mwh: 0,
                cutoffs: Vec::new(),
            });
        }
        write_report(&dir, &r, false).unwrap();

        rename_run(
            &basis,
            "2026-12-19_10-00-00",
            &[(0, "  GG  ".into())],
            Some("  frische Packung  "),
            false,
        )
        .unwrap();

        let neu = load_report(&basis, "2026-12-19_10-00-00").unwrap();
        assert_eq!(neu.results[0].label, "GG", "Leerraum wird abgeschnitten");
        assert_eq!(neu.results[1].label, "", "eine nicht genannte Stelle bleibt");
        assert_eq!(neu.note, "frische Packung");
        assert!((neu.results[0].mah - 1800.0).abs() < 1e-9, "die Messwerte bleiben");
        assert!(
            dir.join("ergebnisse.csv").exists(),
            "die Tabelle wird mitgeschrieben"
        );
        let _ = fs::remove_dir_all(&basis);
    }

    /// Die 22 vor dieser Fassung geschriebenen Laeufe muessen lesbar
    /// bleiben. Ohne `serde(default)` waeren sie auf einen Schlag alle
    /// "unvollstaendig" -- und das waere ein stiller Datenverlust in
    /// der Anzeige, nicht bloss ein fehlendes Feld.
    #[test]
    fn ein_alter_bericht_ohne_programmfassung_bleibt_lesbar() {
        let basis = tempbasis("alterbericht");
        let dir = basis.join("2026-12-18_11-42-44");
        fs::create_dir_all(&dir).unwrap();
        // So sah eine ergebnisse.json vor 0.3.0 aus: kein
        // studio_version, dafuer app_version mit der Firmware.
        let alt = r#"{
          "run_id": "2026-12-18_11-42-44",
          "note": "",
          "started": "2026-12-18T11:42:44+01:00",
          "device_model": "C4EVO",
          "device_name": "",
          "app_version": "2.0.0.3",
          "cutoff_v": 0.9,
          "cutoffs": [1.0, 0.9, 0.8],
          "results": []
        }"#;
        fs::write(dir.join("ergebnisse.json"), alt).unwrap();

        let r = load_report(&basis, "2026-12-18_11-42-44")
            .expect("eine Datei aus einer aelteren Fassung muss laden");
        assert_eq!(r.app_version, "2.0.0.3", "die Firmware steht weiter da");
        assert_eq!(
            r.studio_version, "",
            "unbekannt bleibt leer statt eine Fassung zu erfinden"
        );
        assert_eq!(r.cutoffs.len(), 3);
        let _ = fs::remove_dir_all(&basis);
    }

    /// Ein neu geschriebener Lauf traegt die Fassung aus Cargo.toml.
    #[test]
    fn ein_neuer_bericht_traegt_die_programmfassung() {
        let basis = tempbasis("neuerbericht");
        let dir = basis.join("2026-12-19_18-00-00");
        let r = RunReport {
            run_id: "2026-12-19_18-00-00".into(),
            note: String::new(),
            started: String::new(),
            device_model: "C4EVO".into(),
            device_name: String::new(),
            app_version: "2.0.0.3".into(),
            studio_version: STUDIO_VERSION.to_string(),
            cutoff_v: 0.9,
            cutoffs: vec![0.9],
            results: Vec::new(),
        };
        write_report(&dir, &r, false).unwrap();
        let zurueck = load_report(&basis, "2026-12-19_18-00-00").unwrap();
        assert_eq!(zurueck.studio_version, STUDIO_VERSION);
        assert!(
            !zurueck.studio_version.is_empty(),
            "die Fassung darf nicht leer sein"
        );
        assert_ne!(
            zurueck.studio_version, zurueck.app_version,
            "Programm- und Geraetefassung sind zwei verschiedene Dinge"
        );
        let _ = fs::remove_dir_all(&basis);
    }

    /// Ein Schacht kann in einem Lauf mehrere Durchgaenge haben. Nach
    /// Schachtnummer zugeordnet bekaemen die alle dasselbe Kuerzel.
    #[test]
    fn zwei_durchgaenge_im_selben_schacht_bleiben_unterscheidbar() {
        let basis = tempbasis("doppelschacht");
        let dir = basis.join("2026-12-19_11-00-00");
        let mach = |slot: u8, mah: f64| SlotResult {
            slot,
            label: String::new(),
            discharging: true,
            u_start_v: 1.5,
            u_start_load_v: 1.4,
            u_end_v: 0.9,
            mah,
            mwh: mah,
            runtime_s: 60.0,
            samples: 5,
            finished_at: String::new(),
            finish_reason: String::new(),
            chemistry: String::new(),
            size: String::new(),
            resistance_mohm: 0,
            skipped_s: 0.0,
            caught_up_s: 0.0,
            begonnen: String::new(),
            reihe: Default::default(),
            dev_capacity_mah: 0,
            dev_energy_mwh: 0,
            cutoffs: Vec::new(),
        };
        let r = RunReport {
            run_id: "2026-12-19_11-00-00".into(),
            note: String::new(),
            started: String::new(),
            device_model: String::new(),
            device_name: String::new(),
            app_version: String::new(),
            studio_version: STUDIO_VERSION.to_string(),
            cutoff_v: 0.9,
            cutoffs: vec![0.9],
            // Zweimal Schacht 2, einmal Schacht 3.
            results: vec![mach(1, 0.6), mach(1, 50.1), mach(2, 6.7)],
        };
        write_report(&dir, &r, false).unwrap();

        rename_run(
            &basis,
            "2026-12-19_11-00-00",
            &[(1, "VMP".into())],
            None,
            false,
        )
        .unwrap();

        let neu = load_report(&basis, "2026-12-19_11-00-00").unwrap();
        assert_eq!(neu.results[0].label, "", "der erste Durchgang bleibt namenlos");
        assert_eq!(neu.results[1].label, "VMP", "nur der zweite bekommt das Kuerzel");
        assert_eq!(neu.results[2].label, "");
        let _ = fs::remove_dir_all(&basis);
    }

    /// Der Benutzername darf in keiner angezeigten Meldung stehen.
    #[test]
    fn der_heimatordner_wird_nicht_angezeigt() {
        let schluessel = if cfg!(windows) { "APPDATA" } else { "HOME" };
        let Some(basis) = std::env::var_os(schluessel) else {
            return;
        };
        let p = PathBuf::from(&basis).join("isdt-studio").join("laeufe").join("x");
        let kurz = pfad_kurz(&p);
        let roh = basis.to_string_lossy().to_string();
        assert!(!kurz.contains(&roh), "der volle Pfad steht noch drin: {kurz}");
        assert!(kurz.contains("isdt-studio"), "der nuetzliche Teil fehlt: {kurz}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nur Zahlen bekommen ein Komma. Ein Zeitstempel bleibt lesbar,
    /// sonst waere die Zeitspalte hinterher Unsinn.
    #[test]
    fn das_dezimalkomma_trifft_nur_zahlen() {
        assert_eq!(decimal_comma("1.398"), "1,398");
        assert_eq!(decimal_comma("-0.195"), "-0,195");
        assert_eq!(decimal_comma("42"), "42");
        assert_eq!(decimal_comma("2026-12-16T13:37:14.445"), "2026-12-16T13:37:14.445");
        assert_eq!(decimal_comma("2026-12-16_13-37-14"), "2026-12-16_13-37-14");
        assert_eq!(decimal_comma("entladen"), "entladen");
        assert_eq!(decimal_comma(""), "");
    }

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("isdt-studio-test-{name}"));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn sample_result() -> SlotResult {
        SlotResult {
            slot: 0,
            label: "GG".into(),
            discharging: true,
            u_start_v: 1.52,
            u_start_load_v: 1.41,
            u_end_v: 0.90,
            mah: 1183.4,
            mwh: 1402.7,
            runtime_s: 21300.0,
            samples: 21300,
            finished_at: "2026-12-16T12:00:00".into(),
            finish_reason: "Endspannung 0.90 V erreicht".into(),
            chemistry: "NiMH".into(),
            size: "AAA".into(),
            dev_capacity_mah: 1180,
            dev_energy_mwh: 1399,
            resistance_mohm: 312,
            skipped_s: 0.0,
            caught_up_s: 0.0,
            begonnen: String::new(),
            reihe: Default::default(),
            cutoffs: vec![CutoffResult {
                cutoff_v: 0.80,
                mah: 1310.0,
                mwh: 1510.0,
                runtime_s: 23580.0,
                extrapolated: true,
                note: "Geschätzt.".into(),
            }],
        }
    }

    #[test]
    fn laufzeit_als_stunden_minuten_sekunden() {
        let r = sample_result();
        assert_eq!(r.runtime_hms(), "5:55:00");
    }

    #[test]
    fn schreibt_messwerte_mit_kopfzeile() {
        let base = tmpdir("writer");
        let mut w = RunWriter::create(&base, "lauf1", false).unwrap();
        w.write_row(&["a".into(), "b".into()]).unwrap();
        w.flush().unwrap();
        let text = fs::read_to_string(base.join("lauf1").join("messwerte.csv")).unwrap();
        assert!(text.starts_with("lauf;zeit_iso;t_s;schacht;kuerzel"));
        assert!(text.trim_end().ends_with("a;b"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn bericht_laesst_sich_schreiben_und_wieder_lesen() {
        let base = tmpdir("report");
        let report = RunReport {
            run_id: "lauf1".into(),
            note: "Test".into(),
            started: "2026-12-16T11:00:00".into(),
            device_model: "C4EVO".into(),
            device_name: "C4EVO".into(),
            app_version: "2.0.0.3".into(),
            studio_version: STUDIO_VERSION.to_string(),
            cutoff_v: 0.90,
            cutoffs: vec![0.80],
            results: vec![sample_result()],
        };
        write_report(&base.join("lauf1"), &report, false).unwrap();

        let csv = fs::read_to_string(base.join("lauf1").join("ergebnisse.csv")).unwrap();
        assert!(csv.contains("mah_0.80V;mwh_0.80V;geschaetzt_0.80V"));
        assert!(csv.contains(";ja"), "Schaetzung muss als solche markiert sein");

        let back = load_report(&base, "lauf1").unwrap();
        assert_eq!(back.results.len(), 1);
        assert_eq!(back.results[0].label, "GG");
        assert!(back.results[0].cutoffs[0].extrapolated);

        assert_eq!(list_runs(&base), vec!["lauf1".to_string()]);
        let _ = fs::remove_dir_all(&base);
    }
}

