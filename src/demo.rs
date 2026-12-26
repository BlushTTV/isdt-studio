//! Datenquelle fuer die Demo im Browser.
//!
//! Der Browser kommt an USB-HID nicht heran, ein Ladegeraet ist dort also
//! nicht erreichbar. Statt die Oberflaeche mit leeren Schaechten zu
//! zeigen, spielt diese Datenquelle einen **echten aufgezeichneten Lauf**
//! ab: vier AAA-Zellen, die am 18.12.2026 ueber sieben Stunden entladen
//! wurden. Die Kurven sind also nicht erfunden, sondern gemessen -- nur
//! die Uhr laeuft schneller.
//!
//! Nach aussen sieht diese Datenquelle aus wie [`crate::sampler::Sampler`]:
//! derselbe geteilte Zustand, dasselbe `send`. Die Oberflaeche merkt
//! keinen Unterschied und musste dafuer nicht angefasst werden. Den
//! Fortschritt treibt [`Sampler::tick`], das einmal je Bild aufgerufen
//! wird -- einen Hintergrund-Thread gibt es im Browser nicht.

use crate::lang::tr;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;

use crate::export::SlotResult;
use crate::model::Metrics;
use crate::sampler::{AppState, Command, CurvePoint, Phase, SlotState};

/// Der aufgezeichnete Lauf, fest ins Programm eingebaut.
///
/// Eingebettet statt nachgeladen: so ist die Demo eine einzige Datei,
/// die auch ohne zweiten Netzabruf sofort laeuft.
const AUFZEICHNUNG: &str = include_str!("../demo/lauf.json");

/// Abgeschlossene Laeufe fuer den Reiter "Vergleich".
///
/// Der Browser hat kein Dateisystem, dort liegt also nichts, was sich
/// oeffnen liesse. Vier echte Laeufe von zwei Tagen sind deshalb fest
/// eingebaut, samt ihren Kurven. Die Messungen sind unveraendert; nur
/// die Kuerzel wurden nachtraeglich vergeben, damit die Auswertung je
/// Kuerzel etwas zu gruppieren hat. Jeder Lauf sagt das in seiner
/// Notiz.
const LAEUFE: &str = include_str!("../demo/laeufe.json");

#[derive(Deserialize)]
struct DemoLauf {
    report: crate::export::RunReport,
    /// Je Schacht die Kurve: Sekunde, Volt, mAh, mWh -- dieselbe Form,
    /// die `load_curves` sonst aus `messwerte.csv` liest.
    kurven: BTreeMap<String, Vec<[f64; 4]>>,
}

/// Die eingebetteten Laeufe, einmal entpackt.
fn laeufe() -> &'static BTreeMap<String, DemoLauf> {
    static EINMAL: OnceLock<BTreeMap<String, DemoLauf>> = OnceLock::new();
    EINMAL.get_or_init(|| serde_json::from_str(LAEUFE).unwrap_or_default())
}

/// Die Kennungen der eingebetteten Laeufe, neueste zuerst.
pub fn lauf_kennungen() -> Vec<String> {
    let mut v: Vec<String> = laeufe().keys().cloned().collect();
    v.sort_by(|a, b| b.cmp(a));
    v
}

/// Der Bericht eines eingebetteten Laufs.
pub fn lauf_bericht(id: &str) -> anyhow::Result<crate::export::RunReport> {
    laeufe()
        .get(id)
        .map(|l| {
            let mut r = l.report.clone();
            if crate::lang::englisch() && r.note.starts_with("Demo-Daten") {
                r.note = "Demo data: real measurement, labels added afterwards.".into();
            }
            r
        })
        .ok_or_else(|| anyhow::anyhow!(tf!("{id} gehoert nicht zur Demo", "{id} is not part of the demo")))
}

/// Die Kurven eines eingebetteten Laufs, je Schacht.
pub fn lauf_kurven(id: &str) -> Vec<(u8, Vec<[f64; 4]>)> {
    let Some(l) = laeufe().get(id) else {
        return Vec::new();
    };
    let mut v: Vec<(u8, Vec<[f64; 4]>)> = l
        .kurven
        .iter()
        .filter_map(|(s, k)| s.parse::<u8>().ok().map(|s| (s, k.clone())))
        .collect();
    v.sort_by_key(|(s, _)| *s);
    v
}

/// Wie viel schneller die Demo laeuft als die Wirklichkeit.
///
/// Der laengste Schacht brauchte 7,1 Stunden. Mit diesem Faktor ist er
/// in gut anderthalb Minuten durch -- lang genug, um die Kurve wachsen
/// zu sehen, kurz genug, dass niemand wartet.
const TEMPO: f64 = 280.0;

/// Pause am Ende, bevor von vorn begonnen wird.
const PAUSE_S: f64 = 6.0;

#[derive(Deserialize)]
struct RohSchacht {
    schacht: u8,
    /// Je Punkt: Sekunde, Volt, Ampere, mAh, mWh.
    punkte: Vec<[f64; 5]>,
    chemie: String,
    #[serde(default)]
    groesse: String,
    widerstand_mohm: Option<f64>,
    temperatur_c: Option<f64>,
}

struct Schacht {
    roh: RohSchacht,
    /// Wie viele Punkte bereits abgespielt sind.
    gesetzt: usize,
}

/// Spielt einen aufgezeichneten Lauf ab, als käme er vom Geraet.
pub struct Sampler {
    pub state: Arc<Mutex<AppState>>,
    schaechte: Mutex<Vec<Schacht>>,
    /// Zeitpunkt des Starts, in Millisekunden der Browser-Uhr.
    begonnen: Mutex<f64>,
}

/// Die Uhr des Browsers in Sekunden.
///
/// `std::time::Instant::now()` bricht auf wasm32-unknown-unknown ab --
/// dort gibt es keine Systemuhr, die Rust ansprechen koennte.
fn jetzt_s() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.now() / 1000.0)
        .unwrap_or(0.0)
}

impl Sampler {
    pub fn start(_runs_dir: std::path::PathBuf) -> Self {
        let mut st = AppState::new(std::path::PathBuf::new());
        st.connected = true;
        st.channels = 6;
        st.info.model = "C4EVO".into();
        st.info.name = "ISDT Studio Demo".into();
        st.info.hardware_version = "1.0.0.4".into();
        st.info.app_version = "2.0.0.3".into();
        st.log.push_back(
            tr("Demo im Browser: aufgezeichneter Lauf vom 18.12.2026, kein Gerät angeschlossen.", "Browser demo: recorded run of 2026-12-18, no device connected.")
                .into(),
        );
        st.log_seq += 1;

        let roh: std::collections::BTreeMap<String, RohSchacht> =
            serde_json::from_str(AUFZEICHNUNG).unwrap_or_default();
        let schaechte: Vec<Schacht> = roh
            .into_values()
            .map(|r| Schacht { roh: r, gesetzt: 0 })
            .collect();

        Self {
            state: Arc::new(Mutex::new(st)),
            schaechte: Mutex::new(schaechte),
            begonnen: Mutex::new(jetzt_s()),
        }
    }

    /// Nimmt die Befehle der Oberflaeche entgegen.
    ///
    /// Alles, was ein Geraet braucht -- Aufzeichnung starten, neu
    /// verbinden, umbenennen --, geht in der Demo ins Leere. Was nur den
    /// Zustand setzt, wird uebernommen, damit die Einstellungen sichtbar
    /// wirken.
    pub fn send(&self, cmd: Command) {
        let Ok(mut st) = self.state.lock() else { return };
        match cmd {
            Command::SetLabel { slot, label } => {
                if let Some(s) = st.slots.iter_mut().find(|s| s.slot == slot) {
                    s.label = label;
                }
            }
            Command::SetCutoff(v) => st.cutoff_v = v,
            Command::SetCutoffs(v) => st.cutoffs = v,
            Command::SetDecimalComma(v) => st.decimal_comma = v,
            Command::SetMinRun(v) => st.min_run_mah = v,
            Command::SetSweep(d) => st.sweep = d,
            Command::SetOnlyOnChange(v) => st.only_on_change = v,
            Command::SetRecordIdle(v) => st.record_idle = v,
            Command::SetAutoStart(v) => st.auto_start = v,
            Command::SetAutoStop(v) => st.auto_stop_min = v,
            Command::StartRun { .. } | Command::StopRun => {
                st.log.push_back(tr("In der Demo wird nicht aufgezeichnet.", "Nothing is recorded in the demo.").into());
                st.log_seq += 1;
            }
            _ => {}
        }
    }

    /// Treibt die Wiedergabe. Einmal je Bild aufzurufen.
    pub fn tick(&self) {
        let (Ok(mut st), Ok(mut schaechte), Ok(mut begonnen)) = (
            self.state.lock(),
            self.schaechte.lock(),
            self.begonnen.lock(),
        ) else {
            return;
        };

        let laengster = schaechte
            .iter()
            .filter_map(|s| s.roh.punkte.last().map(|p| p[0]))
            .fold(0.0_f64, f64::max);

        let vergangen = (jetzt_s() - *begonnen) * TEMPO;

        // Am Ende kurz stehen lassen, dann von vorn.
        if laengster > 0.0 && vergangen > laengster + PAUSE_S * TEMPO {
            *begonnen = jetzt_s();
            for s in schaechte.iter_mut() {
                s.gesetzt = 0;
            }
            for slot in st.slots.iter_mut() {
                *slot = SlotState::new(slot.slot);
            }
            return;
        }

        for s in schaechte.iter_mut() {
            let i = s.roh.schacht.saturating_sub(1) as usize;
            let Some(slot) = st.slots.get_mut(i) else {
                continue;
            };

            let fertig = s.gesetzt >= s.roh.punkte.len();
            while s.gesetzt < s.roh.punkte.len() && s.roh.punkte[s.gesetzt][0] <= vergangen {
                let [t, u, strom, mah, mwh] = s.roh.punkte[s.gesetzt];
                slot.curve.push(CurvePoint {
                    t_s: t,
                    u_v: u,
                    i_a: strom,
                    mah,
                    mwh,
                });
                slot.samples.push(crate::analysis::Sample {
                    t_s: t,
                    u_v: u,
                    i_a: strom,
                });
                slot.mah = mah;
                slot.mwh = mwh;
                slot.updates += 1;
                if slot.u_start_v <= 0.0 {
                    slot.u_start_v = u;
                    slot.u_start_load_v = u;
                }
                slot.phase = Phase::Running;
                slot.discharging = true;
                let m = messwert(&s.roh, u, strom, mah, mwh);
                slot.dev_capacity_mah = m.capacity_raw;
                slot.dev_energy_mwh = m.energy_mwh;
                slot.latest = Some(m);
                s.gesetzt += 1;
            }

            // Gerade eben fertig geworden: Ergebnis festhalten, damit der
            // Reiter "Ergebnisse" sich fuellt wie im Betrieb.
            if !fertig && s.gesetzt >= s.roh.punkte.len() && !s.roh.punkte.is_empty() {
                slot.phase = Phase::Done;
                let letzter = s.roh.punkte[s.roh.punkte.len() - 1];
                slot.results.push(ergebnis(&s.roh, slot, letzter));
            }
        }

        st.stats.samples_recorded = st.slots.iter().map(|s| s.updates).sum();
        st.stats.sweeps = st.stats.samples_recorded;
    }
}

/// Baut aus einem Kurvenpunkt einen Messwert, wie ihn das Geraet meldete.
fn messwert(r: &RohSchacht, u: f64, strom: f64, mah: f64, mwh: f64) -> Metrics {
    Metrics {
        channel: r.schacht.saturating_sub(1),
        // 6 ist "entlaedt": die Modustabelle des C4 EVO liegt um eins
        // ueber der von isdttool.
        mode_id: 6,
        chemistry_id: 0,
        size_id: 0,
        temperature_c: r.temperatur_c.unwrap_or(30.0) as u8,
        internal_temperature_c: 30,
        progress_pct: 0,
        voltage_v: u,
        current_a: -strom,
        resistance_mohm: r.widerstand_mohm.unwrap_or(0.0) as u16,
        power_raw: -((u * strom * 1000.0) as i16),
        // Beide Zaehler des Geraets liegen unter der eigenen Rechnung,
        // die Energie staerker als die Ladung -- das Geraet rechnet
        // offenbar mit der Spannung an der Last. Die Faktoren sind an
        // echten Laeufen gemessen. Sie sind nur fuer die Demo
        // nachgebildet; am Geraet kommen die Zahlen uebertragen an.
        energy_mwh: (mwh * 0.8334) as i16,
        capacity_raw: (mah * 0.9103) as i32,
        device_time_s: 0,
    }
}

/// Das Ergebnis eines abgeschlossenen Durchgangs.
fn ergebnis(r: &RohSchacht, slot: &SlotState, letzter: [f64; 5]) -> SlotResult {
    let [t, u_ende, _, mah, mwh] = letzter;
    SlotResult {
        // Die aufgezeichneten Laeufe haben keine Messluecken; waere
        // eine darin, stuende sie in der Datei und muesste von dort
        // kommen.
        skipped_s: 0.0,
        caught_up_s: 0.0,
        begonnen: String::new(),
        reihe: Default::default(),
        slot: r.schacht.saturating_sub(1),
        label: slot.label.clone(),
        discharging: true,
        u_start_v: slot.u_start_v,
        u_start_load_v: slot.u_start_load_v,
        u_end_v: u_ende,
        mah,
        mwh,
        runtime_s: t,
        samples: slot.samples.len(),
        finished_at: "Demo".into(),
        finish_reason: tr("Gerät beendete den Durchgang (Modus 7: entladen fertig)", "Device ended the pass (mode 7: discharged, done)").into(),
        chemistry: r.chemie.clone(),
        size: r.groesse.clone(),
        // Aus dem Schacht, nicht aus den eingebetteten Daten: so
        // stehen auf der Karte und im Ergebnis dieselben Zahlen.
        dev_capacity_mah: slot.dev_capacity_mah,
        dev_energy_mwh: slot.dev_energy_mwh,
        resistance_mohm: r.widerstand_mohm.unwrap_or(0.0) as u16,
        cutoffs: crate::analysis::evaluate_all(&slot.samples, &[1.00, 0.90, 0.80]),
    }
}

impl Default for RohSchacht {
    fn default() -> Self {
        Self {
            schacht: 1,
            punkte: Vec::new(),
            chemie: String::new(),
            groesse: String::new(),
            widerstand_mohm: None,
            temperatur_c: None,
        }
    }
}
