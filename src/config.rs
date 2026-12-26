//! Einstellungen, die einen Neustart ueberdauern.
//!
//! Liegt als lesbare JSON-Datei neben dem Messordner. Wer sie von Hand
//! aendern oder loeschen will, kann das: fehlende Felder fallen auf den
//! Vorgabewert zurueck, eine kaputte Datei wird kommentarlos durch die
//! Vorgaben ersetzt. Eine Einstellung, die beim naechsten Start wieder
//! weg waere, ist keine Einstellung.

use crate::lang::tr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Hoechstzahl der Schaechte, fuer die Kuerzel vorgehalten werden.
pub const MAX_SLOTS: usize = 24;

/// Auswahl an Akzentfarben.
///
/// Als Namen statt als Zahlenwerte, damit die Datei lesbar bleibt und
/// eine spaetere Umsortierung niemandem die Farbe verstellt.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    Blau,
    Gruen,
    Bernstein,
    Violett,
    Tuerkis,
    Rosa,
}

impl Accent {
    /// Alle Farben in der Reihenfolge, in der sie zur Auswahl stehen.
    pub const ALL: [Accent; 6] = [
        Accent::Blau,
        Accent::Gruen,
        Accent::Bernstein,
        Accent::Violett,
        Accent::Tuerkis,
        Accent::Rosa,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Accent::Blau => tr("Blau", "Blue"),
            Accent::Gruen => tr("Grün", "Green"),
            Accent::Bernstein => tr("Bernstein", "Amber"),
            Accent::Violett => tr("Violett", "Purple"),
            Accent::Tuerkis => tr("Türkis", "Turquoise"),
            Accent::Rosa => tr("Rosa", "Pink"),
        }
    }

    /// Der Farbwert als RGB.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Accent::Blau => [0x4a, 0xa8, 0xff],
            Accent::Gruen => [0x3d, 0xdc, 0x84],
            Accent::Bernstein => [0xff, 0xb0, 0x20],
            Accent::Violett => [0xc0, 0x84, 0xfc],
            Accent::Tuerkis => [0x2d, 0xd4, 0xbf],
            Accent::Rosa => [0xf4, 0x72, 0xb6],
        }
    }
}

/// Hoechstlaenge eines Kuerzels, in Zeichen.
///
/// Dieselbe Zahl galt vorher an drei Stellen verschieden: die
/// Oberflaeche nahm beliebig viel, der Messthread kuerzte bei 24, die
/// Einstellungen bei 16. Wer 20 Zeichen eintippte, fand sie im
/// geschriebenen Lauf wieder, nach dem naechsten Programmstart aber
/// nur noch 16 -- derselbe Lauf trug dann zwei Kuerzel, und beim
/// Vergleichen zaehlten sie als zwei verschiedene Zellen.
pub const MAX_KUERZEL: usize = 16;

/// Alles, was die Oberflaeche sich merkt.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    // -- Messung --
    /// Abstand zwischen zwei vollen Durchlaeufen, in Millisekunden.
    pub sweep_ms: u64,
    /// Endspannung, gegen die ausgewertet wird. Beendet nichts.
    pub cutoff_v: f64,
    /// Weitere Schwellen fuer die Ergebnistabelle.
    pub cutoffs: Vec<f64>,
    /// Nur aufzeichnen, wenn sich der Messwert geaendert hat.
    pub only_on_change: bool,
    /// Auch Schaechte ohne Stromfluss mitschreiben.
    pub record_idle: bool,

    // -- Automatik --
    /// Aufzeichnung selbsttaetig starten, sobald ein Schacht Strom zieht.
    pub auto_start: bool,
    /// Aufzeichnung selbsttaetig beenden, wenn so viele Minuten lang
    /// nirgends Strom geflossen ist. 0 schaltet das ab.
    pub auto_stop_min: u64,

    // -- Dateien --
    /// Zahlen mit Komma statt Punkt schreiben.
    ///
    /// Deutsches Excel liest eine Spalte mit Dezimalpunkt als Text und
    /// rechnet dann nicht damit. Zeitstempel bleiben unberuehrt.
    pub decimal_comma: bool,

    // -- Aussehen --
    /// Sprache der Oberflaeche.
    pub sprache: crate::lang::Sprache,
    pub light_theme: bool,
    pub accent: Accent,
    /// Schriftgroesse als Faktor, 1.0 ist die Vorgabe.
    pub font_scale: f32,
    /// Abgerundete Ecken und weiche Uebergaenge.
    pub rounded: bool,
    /// Bedienung mit dem Finger statt mit der Maus.
    ///
    /// Gedacht fuer einen Kassenrechner oder ein anderes Geraet mit
    /// Beruehrungsbildschirm: groessere Trefferflaechen, weniger und
    /// groessere Zahlen je Schacht, breitere Bildlaufleisten. Vor allem
    /// aber kommen die Erklaerungen ohne Mauszeiger aus -- auf einem
    /// Beruehrungsbildschirm gibt es kein Schweben, und alles, was nur
    /// im Hinweisfeld steht, waere dort unerreichbar.
    pub touch: bool,

    /// Zusaetzlich zum eigenen Wert den Zaehler des Geraets anzeigen.
    ///
    /// Das Geraet zaehlt selbst mit und kommt dabei auf rund 9 % weniger
    /// als die Integration der Stroeme, die es selbst meldet. Wer die
    /// Zahl vom Display wiederfinden will, schaltet das hier ein. Es ist
    /// keine Umrechnung: angezeigt wird, was das Geraet uebertraegt.
    ///
    /// Aus als Vorgabe -- die meisten brauchen nur eine Zahl, und zwei
    /// nebeneinander laden zur Verwechslung ein.
    pub show_device_counter: bool,

    // -- Oberflaeche --
    pub show_voltage: bool,
    pub show_current: bool,
    /// Kuerzel je Schacht, Reihenfolge wie die Schaechte.
    pub labels: Vec<String>,

    /// Durchgaenge unterhalb dieser Kapazitaet gar nicht erst festhalten.
    ///
    /// Beim Einlegen einer Zelle zuckt kurz Strom, bevor das Geraet seinen
    /// Durchgang wirklich beginnt. Ohne Untergrenze steht dafuer eine
    /// Zeile von 0,6 mAh und 17 Sekunden in der Ergebnistabelle, die
    /// niemand haben will. 0 heisst: alles behalten.
    pub min_run_mah: f64,

    // -- Fenster --
    /// Zuletzt benutzte Fenstergroesse in Punkten.
    ///
    /// Nur die Groesse, nicht die Position: ein Platz auf einem zweiten
    /// Bildschirm, den es beim naechsten Start nicht mehr gibt, waere ein
    /// Fenster, das niemand mehr sieht.
    pub window_size: Option<[f32; 2]>,
    /// Ob das Fenster maximiert war.
    pub maximized: bool,
    /// Ob der Rechner waehrend einer Aufzeichnung wach gehalten wird.
    ///
    /// Vorgabe an, und das mit Absicht: eine Entladung laeuft Stunden,
    /// niemand sitzt daneben, und ein eingeschlafener Rechner zaehlt
    /// nicht weiter. Wer das nicht will, schaltet es ab.
    pub keep_awake: bool,
    /// Der selbst gewaehlte Ordner fuer die Messungen, leer fuer den
    /// Vorgabeort.
    ///
    /// Vorher merkte sich das Programm ihn nicht: wer in den
    /// Einstellungen einen anderen Ordner aussuchte, fand nach dem
    /// naechsten Start wieder den alten vor -- und darin keinen
    /// einzigen seiner Laeufe. Dass sie noch da waren, nur woanders,
    /// stand nirgends.
    pub runs_dir: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sweep_ms: 200,
            cutoff_v: 0.90,
            cutoffs: vec![1.00, 0.90, 0.80],
            only_on_change: true,
            record_idle: false,
            auto_start: false,
            auto_stop_min: 5,
            decimal_comma: false,
            sprache: Default::default(),
            light_theme: false,
            accent: Accent::Blau,
            font_scale: 1.0,
            touch: false,
            show_device_counter: false,
            rounded: true,
            show_voltage: true,
            show_current: false,
            labels: vec![String::new(); MAX_SLOTS],
            min_run_mah: 1.0,
            window_size: None,
            maximized: false,
            keep_awake: true,
            runs_dir: String::new(),
        }
    }
}

impl Config {
    /// Wo die Datei liegt.
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("einstellungen.json")
    }

    /// Laedt die Einstellungen; bei jedem Fehler die Vorgaben.
    ///
    /// Eine unlesbare Datei ist kein Grund, den Start zu verweigern --
    /// wer die Oberflaeche aufmacht, will messen, nicht JSON reparieren.
    pub fn load(dir: &Path) -> Self {
        let mut cfg: Config = std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|s| serde_json::from_str(crate::export::ohne_bom(&s)).ok())
            .unwrap_or_default();
        cfg.repair();
        cfg
    }

    /// Bringt Werte in den erlaubten Bereich.
    ///
    /// Die Datei ist von Hand aenderbar, also muss ein Tippfehler darin
    /// glimpflich ausgehen statt die Oberflaeche unbrauchbar zu machen.
    pub fn repair(&mut self) {
        self.sweep_ms = self.sweep_ms.clamp(50, 5000);
        // Auf zwei Stellen runden, denn mit zwei Stellen werden die
        // Spalten auch benannt. Vorher konnten 0,9034 und 0,90
        // nebeneinander bestehen -- die Entdopplung unten greift erst
        // ab einem Millivolt Unterschied -- und `ergebnisse.csv` bekam
        // zweimal die Spalte `mah_0.90V` mit verschiedenen Zahlen
        // darunter. In einer Tabellenkalkulation ist das nicht mehr
        // auseinanderzuhalten.
        self.cutoff_v = (self.cutoff_v.clamp(0.1, 4.5) * 100.0).round() / 100.0;
        self.font_scale = self.font_scale.clamp(0.8, 2.0);
        self.auto_stop_min = self.auto_stop_min.min(600);

        self.cutoffs.retain(|c| (0.1..=4.5).contains(c));
        for c in self.cutoffs.iter_mut() {
            *c = (*c * 100.0).round() / 100.0;
        }
        self.cutoffs
            .sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        self.cutoffs.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        self.cutoffs.truncate(8);

        if self.labels.len() < MAX_SLOTS {
            self.labels.resize(MAX_SLOTS, String::new());
        }
        self.labels.truncate(MAX_SLOTS);

        if !self.min_run_mah.is_finite() || self.min_run_mah < 0.0 {
            self.min_run_mah = 0.0;
        }
        self.min_run_mah = self.min_run_mah.min(100.0);

        // Ein Fenster kleiner als das Mindestmass oder groesser als jeder
        // Bildschirm waere nicht mehr zu bedienen.
        if let Some([w, h]) = self.window_size {
            if !w.is_finite() || !h.is_finite() || w < 640.0 || h < 420.0 || w > 20000.0 || h > 20000.0
            {
                self.window_size = None;
            }
        }
        for l in self.labels.iter_mut() {
            if l.chars().count() > MAX_KUERZEL {
                *l = l.chars().take(MAX_KUERZEL).collect();
            }
        }
    }

    /// Schreibt die Einstellungen.
    /// Im Browser gibt es nichts zu schreiben.
    ///
    /// `std::fs` laesst sich fuer wasm uebersetzen, scheitert aber zur
    /// Laufzeit -- und zwar mit "operation not supported on this
    /// platform", das dann als englische Systemmeldung quer durch die
    /// deutsche Oberflaeche lief. In der Demo soll ohnehin nichts
    /// gespeichert werden, also ist das kein Fehler, sondern der
    /// Normalfall.
    #[cfg(target_arch = "wasm32")]
    pub fn save(&self, _dir: &Path) -> std::io::Result<()> {
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        // Geschrieben wird bis zu einmal je Sekunde, auch beim Ziehen
        // eines Reglers. Ein Absturz genau dort darf nicht alle
        // Einstellungen kosten -- eine halbe Datei faellt beim naechsten
        // Start stillschweigend auf die Vorgaben zurueck.
        crate::export::schreibe_atomar(&Self::path(dir), text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vorgaben_sind_in_sich_stimmig() {
        let c = Config::default();
        assert_eq!(c.labels.len(), MAX_SLOTS);
        assert!(c.cutoffs.contains(&c.cutoff_v));
        assert!(c.cutoffs.windows(2).all(|w| w[0] > w[1]), "absteigend");
    }

    /// Eine Einstellungsdatei aus einer aelteren Fassung kennt den
    /// Touch-Modus nicht. Sie muss trotzdem laden.
    #[test]
    fn eine_alte_datei_laedt_ohne_touch_eintrag() {
        let alt = r#"{"sweep_ms":200,"cutoff_v":0.9,"light_theme":false}"#;
        let c: Config = serde_json::from_str(alt).expect("alte Datei muss laden");
        assert!(!c.touch, "ohne Eintrag bleibt der Touch-Modus aus");
        assert_eq!(c.sweep_ms, 200, "was dasteht, wird gelesen");
        // Und was fehlt, kommt aus den Vorgaben.
        assert_eq!(c.labels.len(), MAX_SLOTS);
    }

    #[test]
    fn der_touch_modus_ueberlebt_das_schreiben_und_lesen() {
        let mut c = Config::default();
        c.touch = true;
        c.font_scale = 1.35;
        let text = serde_json::to_string(&c).unwrap();
        let zurueck: Config = serde_json::from_str(&text).unwrap();
        assert!(zurueck.touch);
        assert!((zurueck.font_scale - 1.35).abs() < 1e-6);
    }

    #[test]
    fn unsinn_in_der_datei_wird_eingefangen() {
        let mut c = Config {
            sweep_ms: 10,
            cutoff_v: 99.0,
            cutoffs: vec![0.8, 9.9, 0.8, 1.0, -3.0],
            font_scale: 40.0,
            labels: vec!["x".repeat(99)],
            ..Default::default()
        };
        c.repair();

        assert_eq!(c.sweep_ms, 50, "auf den kleinsten Takt begrenzt");
        assert_eq!(c.cutoff_v, 4.5, "auf den groessten Wert begrenzt");
        assert_eq!(c.cutoffs, vec![1.0, 0.8], "sortiert, ohne Dubletten");
        assert_eq!(c.font_scale, 2.0);
        assert_eq!(c.labels.len(), MAX_SLOTS, "aufgefuellt");
        assert_eq!(c.labels[0].chars().count(), 16, "gekuerzt");
    }

    /// Eine unbrauchbare Fenstergroesse wird verworfen, statt ein Fenster
    /// zu erzeugen, das niemand mehr greifen kann.
    #[test]
    fn unbrauchbare_fenstergroessen_werden_verworfen() {
        for groesse in [[10.0, 10.0], [f32::NAN, 800.0], [99999.0, 800.0]] {
            let mut c = Config {
                window_size: Some(groesse),
                ..Default::default()
            };
            c.repair();
            assert_eq!(c.window_size, None, "{groesse:?}");
        }

        let mut gut = Config {
            window_size: Some([1180.0, 820.0]),
            ..Default::default()
        };
        gut.repair();
        assert_eq!(gut.window_size, Some([1180.0, 820.0]));
    }

    #[test]
    fn eine_kaputte_datei_liefert_die_vorgaben() {
        let dir = std::env::temp_dir().join(format!("isdt-cfg-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(Config::path(&dir), "{kein json").unwrap();

        assert_eq!(Config::load(&dir), Config::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn einstellungen_ohne_sprache_bleiben_deutsch_und_vollstaendig() {
        // So sieht die Datei jedes Nutzers vor dieser Fassung aus.
        let c: Config = serde_json::from_str(r#"{"cutoff_v":1.1,"auto_start":true}"#).unwrap();
        assert_eq!(c.sprache, crate::lang::Sprache::De);
        assert!(c.auto_start && c.cutoff_v == 1.1);
        let json = serde_json::to_string(&Config {
            sprache: crate::lang::Sprache::En,
            ..Default::default()
        })
        .unwrap();
        assert!(json.contains(r#""sprache":"en""#), "{json}");
    }

    #[test]
    fn gespeichertes_kommt_unveraendert_zurueck() {
        let dir = std::env::temp_dir().join(format!("isdt-cfg-rt-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        let mut c = Config {
            auto_start: true,
            auto_stop_min: 12,
            decimal_comma: true,
            accent: Accent::Tuerkis,
            light_theme: true,
            sprache: crate::lang::Sprache::En,
            ..Default::default()
        };
        c.labels[2] = "VMP".into();
        c.save(&dir).unwrap();

        assert_eq!(Config::load(&dir), c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
