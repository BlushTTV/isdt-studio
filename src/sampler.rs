//! Abfrage im Hintergrund, Integration und Fertig-Erkennung.
//!
//! # Warum nicht so schnell wie moeglich abfragen?
//!
//! Am C4 EVO gemessen: eine einzelne Schachtabfrage dauert 10 ms, ein
//! Durchlauf ueber alle sechs Schaechte 60 ms. Das Geraet aktualisiert
//! seine Messwerte aber nur etwa **alle 989 ms**. Wer zehnmal pro Sekunde
//! fragt, bekommt denselben Wert zehnmal.
//!
//! Deshalb wird haeufig abgefragt, aber ein Messpunkt nur dann
//! aufgezeichnet, wenn sich der Wert tatsaechlich geaendert hat
//! ([`Metrics::signature`]). Das bringt:
//!
//! * den Zeitpunkt jedes neuen Geraetewerts auf eine Abfrageperiode genau,
//! * keine Dubletten in der Datei,
//! * eine Integration ueber die echten Messintervalle.
//!
//! Der Integrationsfehler haeuft sich dabei **nicht** auf: die Fehler
//! benachbarter Intervalle heben sich gegenseitig auf, uebrig bleibt
//! hoechstens eine Abfrageperiode am Anfang und am Ende des Laufs.

#[cfg(not(target_arch = "wasm32"))]
use crate::lang::tr;
use std::collections::VecDeque;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};
use std::time::Duration;
// Im Browser gibt es std::time::Instant nicht -- ein Aufruf von
// now() bricht dort mit "time not implemented on this platform" ab.
// ui.rs schaltet schon um; hier fehlte es, und der erste Pfad, der
// SlotState in der Demo anfasst, waere darueber gestolpert.
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use chrono::Local;

use crate::analysis::{evaluate_all, Sample};
use crate::export::SlotResult;
use crate::model::{DeviceInfo, Metrics};

// Der Motor -- Hintergrund-Thread, Geraeteverkehr, Schreiben der
// Dateien -- faellt im Browser weg. Die Datentypen darueber bleiben,
// denn die Oberflaeche zeigt in der Demo dieselben Karten und Kurven.
#[cfg(not(target_arch = "wasm32"))]
use motor::*;
#[cfg(not(target_arch = "wasm32"))]
mod motor {
    pub(crate) use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
    pub(crate) use std::thread::{self, JoinHandle};

    pub(crate) use crate::device::{channels_for_model, Charger};
    pub(crate) use crate::export::{RunReport, RunWriter};
}

/// Im Browser kommt der Sampler aus [`crate::demo`]: gleiche
/// Schnittstelle, aber statt eines Geraets wird ein aufgezeichneter
/// Lauf abgespielt.
#[cfg(target_arch = "wasm32")]
pub use crate::demo::Sampler;

/// Voreingestellte Dauer eines Abfragedurchlaufs.
pub const DEFAULT_SWEEP: Duration = Duration::from_millis(200);
/// Kuerzeste erlaubte Dauer -- darunter wird der USB-Bus nur belastet.
pub const MIN_SWEEP: Duration = Duration::from_millis(50);
/// Laengste erlaubte Dauer.
pub const MAX_SWEEP: Duration = Duration::from_millis(5000);

/// Wie lange kein Strom fliessen muss, bevor ein Durchgang als beendet
/// gilt.
///
/// Nicht null, weil das Geraet zwischendurch kurz aussetzen kann -- etwa
/// beim Wechsel einer Phase oder waehrend es den Innenwiderstand misst.
/// Beim ersten stromlosen Messwert abzuschliessen wuerde einen einzigen
/// Lauf in mehrere Bruchstuecke zerlegen. Waehrend der Wartezeit wird
/// nichts integriert, der Messwert bleibt davon also unberuehrt.
const FINISH_AFTER: Duration = Duration::from_secs(4);

/// Wie lange ein abgeschlossener Schacht ruhig sein muss, bevor er
/// wieder scharf gestellt wird.
///
/// Die Sperre gegen den Reststrom war vorher 200 ms nach dem Abschluss
/// schon wieder offen: `finish()` setzt `armed = false`, der Abschluss
/// faellt aber selbst in einen stromlosen Messwert, und der naechste
/// Durchlauf stellte ueber "Strom ist versiegt" sofort wieder scharf.
/// Der abklingende Nachladestrom des C4 EVO galt dann als neuer
/// Durchgang: die eben fertige Karte sprang von 1830 mAh auf 0 zurueck,
/// die Kurve war weg, und in ergebnisse.csv stand ein zweiter
/// Durchgang mit ein paar mAh neben dem echten.
const REARM_AFTER: Duration = Duration::from_secs(60);

/// Ab wann ein Geraet als stehengeblieben gilt.
///
/// Der C4 EVO erneuert seine Werte rund jede Sekunde. Eine Minute ohne
/// jede Aenderung an allen Schaechten ist kein Messrauschen mehr.
const STALE_AFTER: Duration = Duration::from_secs(60);

/// Was die Laufzeit des Geraets seit dem letzten Messpunkt aussagt.
enum Geraetezeit {
    /// Sie ist um so viele Sekunden gewachsen.
    Gewachsen(f64),
    /// Sie ist zurueckgesprungen. Das Geraet hat neu angefangen --
    /// Neustart, Stromverlust, neuer Durchgang -- und laeuft seit so
    /// vielen Sekunden. Mehr kann seither nicht geflossen sein.
    Neustart(f64),
    /// Das Geraet meldet keine Laufzeit. Dann bleibt nur die Uhr.
    Unbekannt,
}

/// Ab welcher Zeitluecke zwischen zwei Messpunkten gegengeprueft wird,
/// ob das Geraet ueberhaupt lief.
///
/// Das Geraet erneuert seine Werte etwa im Sekundentakt; in einem
/// echten Lauf ueber sieben Stunden war die groesste Luecke 1,2 s.
/// 5 s liegt weit darueber und greift damit nur bei echten
/// Aussetzern, nicht im Normalbetrieb.
const GAP_S: f64 = 5.0;

/// Zustand eines Schachts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Kein Strom, kein Lauf.
    Idle,
    /// Strom fliesst, es wird aufsummiert.
    Running,
    /// Ergebnis festgehalten.
    Done,
}

/// Ein Punkt der Anzeigekurve.
#[derive(Debug, Clone, Copy)]
pub struct CurvePoint {
    pub t_s: f64,
    pub u_v: f64,
    pub i_a: f64,
    pub mah: f64,
    pub mwh: f64,
}

/// Laufender Zustand eines Schachts.
#[derive(Debug, Clone)]
pub struct SlotState {
    pub slot: u8,
    pub label: String,
    pub phase: Phase,
    /// Erst wenn `true`, darf ein neuer Lauf beginnen.
    ///
    /// Der C4 EVO schaltet an der Endspannung nicht ab, sondern senkt den
    /// Strom und laesst ihn weiterfliessen. Ohne diese Sperre wuerde der
    /// Reststrom als neuer Lauf gewertet und das festgehaltene Ergebnis
    /// ueberschrieben.
    pub armed: bool,
    pub latest: Option<Metrics>,
    pub samples: Vec<Sample>,
    pub curve: Vec<CurvePoint>,
    pub mah: f64,
    pub mwh: f64,
    pub u_start_v: f64,
    pub u_start_load_v: f64,
    pub last_idle_voltage: f64,
    pub dev_capacity_mah: i32,
    pub dev_energy_mwh: i16,
    /// Alle abgeschlossenen Durchgaenge dieses Schachts, aelteste zuerst.
    ///
    /// Eine Liste und kein einzelner Wert, weil ein Schacht waehrend einer
    /// Aufzeichnung mehrere Durchgaenge haben kann -- etwa wenn das Geraet
    /// nach dem Entladen von selbst aufs Laden umschaltet.
    pub results: Vec<SlotResult>,
    /// Wie oft sich der Messwert geaendert hat.
    pub updates: u64,
    /// Die zuletzt gemeldete Laufzeit des Geraets, fuer Messluecken.
    pub last_dev_time_s: Option<u32>,
    /// Die rohe Uhrzeit des vorigen Messpunkts seit Laufbeginn.
    ///
    /// Getrennt von `Sample::t_s`, weil dort die *gezaehlte* Zeit
    /// steht: den Abstand zweier Messpunkte muss die echte Uhr
    /// liefern, sonst waere eine Luecke an der eigenen Achse nicht
    /// mehr zu erkennen.
    last_t_roh_s: f64,
    /// Sekunden, die bei der Integration uebersprungen wurden.
    ///
    /// Nur dann groesser 0, wenn die Uhr eine Luecke zeigt, die
    /// Laufzeit des Geraets aber nicht -- das Geraet stand also still.
    pub skipped_s: f64,
    /// Wie viele Sekunden nach der Laufzeit des Geraets ergaenzt
    /// wurden, weil die Uhr des Rechners sie nicht zeigte.
    pub caught_up_s: f64,
    /// Ob der laufende Durchgang eine Entladung ist.
    pub discharging: bool,
    /// Die Messreihe des laufenden Durchgangs. Laeuft immer mit, auch
    /// ohne Aufzeichnung: beim Export von Hand soll sie dabei sein.
    reihe: crate::messreihe::Sammler,
    /// Wann der laufende Durchgang begann.
    begonnen: String,

    t0: Option<Instant>,
    /// Seit wann kein Strom mehr fliesst; `None`, solange welcher fliesst.
    inactive_since: Option<Instant>,
    last_change: Option<Instant>,
    last_signature: Option<(u8, i32, i32, u32, i32)>,
}

impl SlotState {
    pub(crate) fn new(slot: u8) -> Self {
        Self {
            slot,
            label: String::new(),
            phase: Phase::Idle,
            armed: true,
            latest: None,
            samples: Vec::new(),
            curve: Vec::new(),
            mah: 0.0,
            mwh: 0.0,
            u_start_v: 0.0,
            u_start_load_v: 0.0,
            last_idle_voltage: 0.0,
            dev_capacity_mah: 0,
            dev_energy_mwh: 0,
            results: Vec::new(),
            updates: 0,
            last_dev_time_s: None,
            last_t_roh_s: 0.0,
            skipped_s: 0.0,
            caught_up_s: 0.0,
            discharging: false,
            reihe: Default::default(),
            begonnen: String::new(),
            t0: None,
            inactive_since: None,
            last_change: None,
            last_signature: None,
        }
    }

    /// Setzt alles zurueck, behaelt aber das Kuerzel.
    fn reset(&mut self) {
        let label = std::mem::take(&mut self.label);
        // Die Leerlaufspannung gehoert zur Zelle, nicht zum Lauf, und
        // ueberlebt deshalb den Neuanfang.
        //
        // Ohne sie war die Startspannung bei eingeschalteter
        // Startautomatik wertlos: `start_run` setzt alle Schaechte
        // zurueck, und der Lauf beginnt im selben Durchlauf, in dem der
        // Strom bemerkt wurde. `begin()` fand dann keine
        // Leerlaufspannung mehr vor und nahm ersatzweise die Spannung
        // *unter Last* -- `start_spannung_v` und
        // `start_spannung_last_v` standen also beide auf demselben
        // Wert. Bei 641 mOhm und 0,2 A sind das 0,13 V Unterschied,
        // und genau diese Spalte soll zeigen, wie frisch die Zelle war.
        let leerlauf = self.last_idle_voltage;
        *self = Self::new(self.slot);
        self.label = label;
        self.last_idle_voltage = leerlauf;
    }

    pub fn runtime_s(&self) -> f64 {
        self.samples.last().map(|s| s.t_s).unwrap_or(0.0)
    }

    fn begin(&mut self, m: &Metrics, now: Instant) {
        self.phase = Phase::Running;
        self.samples.clear();
        self.curve.clear();
        self.reihe = Default::default();
        self.begonnen = Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string();
        self.mah = 0.0;
        self.mwh = 0.0;
        self.t0 = Some(now);
        self.last_t_roh_s = 0.0;
        self.inactive_since = None;
        self.discharging = m.is_discharging();
        self.u_start_v = if self.last_idle_voltage > 0.0 {
            self.last_idle_voltage
        } else {
            m.voltage_v
        };
        self.u_start_load_v = m.voltage_v;
        self.dev_capacity_mah = 0;
        self.dev_energy_mwh = 0;
        // Sonst traegt der naechste Durchgang den Warnhinweis des
        // vorigen, obwohl in ihm nichts uebersprungen wurde -- und
        // genau dieser Hinweis soll das Vertrauen in die Zahl tragen.
        self.skipped_s = 0.0;
        self.caught_up_s = 0.0;
    }

    fn integrate(&mut self, m: &Metrics, now: Instant) {
        // Zwei Zeitachsen, und das mit Absicht.
        //
        // `t_roh` ist die Uhr des Rechners seit Laufbeginn. Sie dient
        // nur dazu, den Abstand zum vorigen Messpunkt zu bestimmen.
        //
        // `t_s` im Messpunkt traegt dagegen die *gezaehlte* Zeit:
        // Messluecken, in denen nachweislich nichts floss, fehlen
        // darin. Frueher stand hier die rohe Uhrzeit, und damit
        // widersprachen sich die eigenen Zahlen: `mah` liess eine
        // Luecke aus, waehrend analysis::evaluate dieselbe Luecke ueber
        // dieselben Messpunkte wieder mitrechnete. Nach zehn Minuten
        // Ruhezustand bei 0,2 A stand im selben Bericht "1800 mAh" und
        // darunter "bis 0,90 V: 1833 mAh -- Gemessen". Aus derselben
        // Achse faellt auch die Laufzeit, und damit der daraus
        // ablesbare Mittelstrom.
        let t_roh = match self.t0 {
            Some(t0) => now.duration_since(t0).as_secs_f64(),
            None => 0.0,
        };
        let u_v = m.voltage_v;
        let i_a = m.current_abs_a();

        // Die Werte des Vorgaengers herauskopieren, bevor gerechnet
        // wird: sonst haelt der Verweis auf self.samples die Ausleihe,
        // waehrend self.mah geschrieben werden soll.
        let vorher = self.samples.last().map(|p| (p.t_s, p.u_v, p.i_a));
        let t_s = match vorher {
            None => 0.0,
            Some((p_t, p_u, p_i)) => {
                let dt_uhr = t_roh - self.last_t_roh_s;
            // Ueber eine Luecke hinweg einfach weiterzurechnen erfindet
            // Kapazitaet, wenn das Geraet in der Zeit gar nicht lief --
            // etwa nach einem Ruhezustand des Rechners. Sie zu
            // verwerfen verliert dagegen echte Ladung, wenn nur unsere
            // Abfrage haengenblieb und das Geraet weiterentlud.
            //
            // Das Geraet meldet seine eigene Laufzeit mit, und die
            // unterscheidet die Faelle: ueber 109 915 Messintervalle
            // eines echten Laufs lief sie ausnahmslos mit der Uhr mit
            // (groesste Luecke dort 1,2 s).
            let dt_s = match (self.geraetezeit(m), dt_uhr > GAP_S) {
                // Unsere Uhr zeigt eine Luecke. Lief das Geraet weiter,
                // zaehlt sie voll; stand es, zaehlt sie nicht. Nach
                // einem Neustart begrenzt seine junge Laufzeit, wie
                // viel ueberhaupt geflossen sein kann.
                (Geraetezeit::Gewachsen(dg) | Geraetezeit::Neustart(dg), true) => {
                    let genommen = dt_uhr.min(dg);
                    self.skipped_s += dt_uhr - genommen;
                    genommen
                }
                // Umgekehrter Fall: unsere Uhr zeigt keine Luecke, das
                // Geraet ist aber viel weiter. So sieht ein Ruhezustand
                // unter Linux und macOS aus -- Instant zaehlt die
                // Schlafzeit dort nicht mit, das Geraet am Dauerstrom
                // entlaedt aber weiter. Ohne diesen Zweig fehlte echte
                // Ladung, und zwar lautlos.
                (Geraetezeit::Gewachsen(dg), false) if dg > dt_uhr + GAP_S => {
                    self.caught_up_s += dg - dt_uhr;
                    dg
                }
                    // Meldet das Geraet keine Laufzeit, bleibt nur die Uhr.
                    _ => dt_uhr,
                };
                let dt_h = dt_s / 3600.0;
                if dt_h > 0.0 {
                    let i_avg_ma = (p_i + i_a) / 2.0 * 1000.0;
                    let p_avg_mw = (p_u * p_i + u_v * i_a) / 2.0 * 1000.0;
                    self.mah += i_avg_ma * dt_h;
                    self.mwh += p_avg_mw * dt_h;
                }
                // Die gezaehlte Achse waechst nur um das, was auch
                // gezaehlt wurde.
                p_t + dt_s
            }
        };
        self.last_t_roh_s = t_roh;

        let new = Sample { t_s, u_v, i_a };
        self.samples.push(new);
        self.curve.push(CurvePoint {
            t_s: new.t_s,
            u_v: new.u_v,
            i_a: new.i_a,
            mah: self.mah,
            mwh: self.mwh,
        });

        self.reihe.nimm(crate::messreihe::Messpunkt {
            t_s: new.t_s,
            u_v: new.u_v,
            i_a: new.i_a,
            mah: self.mah,
            mwh: self.mwh,
            temp_c: f64::from(m.temperature_c),
            dev_mah: f64::from(m.capacity_raw),
            dev_mwh: f64::from(m.energy_mwh),
            ri_mohm: f64::from(m.resistance_mohm),
            innen_c: f64::from(m.internal_temperature_c),
        });

        self.last_dev_time_s = Some(m.device_time_s);
        if m.capacity_raw != 0 {
            self.dev_capacity_mah = m.capacity_raw;
        }
        if m.energy_mwh != 0 {
            self.dev_energy_mwh = m.energy_mwh;
        }
    }

    /// Zusatz fuers Protokoll, wenn Zeit uebersprungen wurde.
    ///
    /// Stillschweigend weniger zu zaehlen waere schlimmer als zu viel:
    /// die Zahl saehe richtig aus. Darum steht es in der Zeile.
    /// Ob ein abgeschlossener Schacht wieder scharf gestellt werden
    /// darf.
    ///
    /// Die Zelle herauszunehmen ist das eindeutige Zeichen fuer einen
    /// neuen Versuch; sonst muss erst eine Weile wirklich nichts mehr
    /// geflossen sein.
    fn darf_wieder_scharf(&self, m: &Metrics, at: Instant) -> bool {
        if !m.has_cell() {
            return true;
        }
        match self.inactive_since {
            Some(seit) => at.duration_since(seit) >= REARM_AFTER,
            // Ohne Zeitstempel gibt es nichts abzuwarten.
            None => true,
        }
    }

    fn geraetezeit(&self, m: &Metrics) -> Geraetezeit {
        match self.last_dev_time_s {
            // Absichtlich ohne die Bedingung `m.device_time_s > 0`:
            // Ein Geraet, das gerade neu gestartet ist, meldet genau
            // null Sekunden Laufzeit. Mit jener Bedingung fiel dieser
            // Fall durch und galt als "meldet keine Laufzeit" -- dann
            // blieb nur die Uhr, und die volle Luecke wurde mitsamt
            // Ladung gezaehlt. Beim Kabeltest am 21.12.2026 waren das
            // 26,3 Sekunden und 6,17 mAh, die nie geflossen sind: Das
            // Geraet haengt mit seiner Stromversorgung am selben Kabel,
            // war also stromlos. Dabei ist eine Laufzeit von null nach
            // einem Ruecksprung der deutlichste denkbare Beweis, dass
            // seither nichts floss.
            //
            // Meldet ein Geraet ueberhaupt keine Laufzeit, bleibt auch
            // `vorher` dauerhaft null -- dieser Zweig greift dann gar
            // nicht erst, und es bleibt bei `Unbekannt`.
            Some(vorher) if vorher > 0 => {
                if m.device_time_s >= vorher {
                    Geraetezeit::Gewachsen(f64::from(m.device_time_s - vorher))
                } else {
                    Geraetezeit::Neustart(f64::from(m.device_time_s))
                }
            }
            _ => Geraetezeit::Unbekannt,
        }
    }

    fn luecken_hinweis(&self) -> String {
        let mut teile = Vec::new();
        if self.skipped_s >= 1.0 {
            teile.push(tf!(
                "{:.0} s Messlücke nicht mitgerechnet, das Gerät lief in der Zeit nicht", "{:.0} s gap not counted, the device was not running during that time",
                self.skipped_s
            ));
        }
        if self.caught_up_s >= 1.0 {
            teile.push(tf!(
                "{:.0} s nach der Laufzeit des Geräts ergänzt, die Uhr des Rechners stand", "{:.0} s added from the device's own timer, the computer's clock had stopped",
                self.caught_up_s
            ));
        }
        if teile.is_empty() {
            return String::new();
        }
        tf!(" — Achtung: {}", " — Warning: {}", teile.join("; "))
    }

    /// Schliesst den Durchgang ab. Gibt zurueck, ob ein Ergebnis
    /// entstanden ist -- unterhalb von `min_mah` entsteht keines.
    fn finish(&mut self, reason: String, cutoffs: &[f64], min_mah: f64) -> bool {
        self.phase = Phase::Done;
        self.armed = false;
        if self.mah < min_mah {
            return false;
        }
        let m = self.latest.as_ref();
        self.results.push(SlotResult {
            slot: self.slot,
            label: self.label.clone(),
            discharging: self.discharging,
            u_start_v: self.u_start_v,
            u_start_load_v: self.u_start_load_v,
            u_end_v: self.samples.last().map(|s| s.u_v).unwrap_or(0.0),
            mah: self.mah,
            mwh: self.mwh,
            runtime_s: self.runtime_s(),
            samples: self.samples.len(),
            // Mit Zonenversatz: in der doppelten Stunde der
            // Zeitumstellung ist eine Ortszeit ohne ihn nicht mehr
            // zuzuordnen, und ein Lauf kann scheinbar vor seinem
            // Beginn enden.
            finished_at: Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
            finish_reason: reason,
            chemistry: m.map(|m| m.chemistry_text().0.to_string()).unwrap_or_default(),
            size: m.map(|m| m.size_text().0.to_string()).unwrap_or_default(),
            dev_capacity_mah: self.dev_capacity_mah,
            dev_energy_mwh: self.dev_energy_mwh,
            resistance_mohm: m.map(|m| m.resistance_mohm).unwrap_or(0),
            // Die Luecken gehoeren in die Datei, nicht nur ins
            // Protokoll. Das Protokoll ist weg, sobald das Programm
            // zugeht; die Zahl in ergebnisse.csv wird aber noch in
            // Wochen angesehen -- und ob in einem Lauf zwanzig Minuten
            // fehlen, entscheidet darueber, ob man ihr trauen kann.
            skipped_s: self.skipped_s,
            caught_up_s: self.caught_up_s,
            begonnen: self.begonnen.clone(),
            reihe: std::sync::Arc::new(self.reihe.fertig()),
            cutoffs: evaluate_all(&self.samples, cutoffs),
        });
        true
    }

    /// Das zuletzt abgeschlossene Ergebnis, falls es eines gibt.
    pub fn last_result(&self) -> Option<&SlotResult> {
        self.results.last()
    }
}

/// Zahlen zur Abfrage selbst.
#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub sweeps: u64,
    /// Dauer eines vollen Durchlaufs, gleitender Mittelwert in ms.
    pub sweep_ms: f64,
    /// Dauer einer einzelnen Schachtabfrage, in ms.
    pub roundtrip_ms: f64,
    /// Gemessener Abstand zwischen zwei neuen Geraetewerten, in ms.
    pub device_update_ms: f64,
    /// Wie viele Messpunkte insgesamt aufgezeichnet wurden.
    pub samples_recorded: u64,
    /// Wie viele Abfragen denselben Wert zurueckgaben.
    pub duplicate_polls: u64,
}

/// Angaben zum laufenden Mitschnitt.
#[derive(Debug, Clone)]
pub struct RunInfo {
    pub id: String,
    pub note: String,
    pub started: String,
    pub rows: u64,
}

/// Der gesamte Zustand, den die Oberflaeche liest.
pub struct AppState {
    /// Ob schon gemeldet wurde, dass das Schreiben scheitert. Einmal
    /// reicht: sonst laeuft das Protokoll bei einem abgezogenen Stick
    /// fuenfmal je Sekunde voll.
    pub schreibfehler_gemeldet: bool,
    pub connected: bool,
    pub error: Option<String>,
    pub info: DeviceInfo,
    pub serial: Option<String>,
    /// Seriennummer aus der USB-Beschreibung.
    pub usb_serial: String,
    pub sensors: Option<Vec<u8>>,
    pub channels: u8,
    pub slots: Vec<SlotState>,
    pub run: Option<RunInfo>,
    pub stats: Stats,
    pub log: VecDeque<String>,
    /// Zaehlt jede Protokollzeile mit.
    ///
    /// Die Liste selbst ist gedeckelt, ihre Laenge waechst also irgendwann
    /// nicht mehr. Die Oberflaeche erkennt an dieser Zahl trotzdem, dass
    /// etwas Neues dazugekommen ist, und kann es einblenden.
    pub log_seq: u64,
    pub cutoff_v: f64,
    pub cutoffs: Vec<f64>,
    /// Durchgaenge darunter werden nicht festgehalten; siehe Config.
    pub min_run_mah: f64,
    /// Ob der Rechner waehrend eines Laufs wach gehalten werden soll.
    pub keep_awake: bool,
    /// Ob die Anforderung gerade tatsaechlich gehalten wird. Nur zum
    /// Anzeigen -- auf macOS und Linux bleibt sie falsch.
    pub awake_held: bool,
    /// Ob das Geraet seit einer Weile nichts Neues mehr meldet.
    ///
    /// Waehrend einer Entladung aendert sich jede Sekunde etwas. Kommt
    /// ueber eine Minute kein neuer Wert, steht das Geraet -- und das
    /// sah man der Oberflaeche bisher nicht an: sie meldete weiter
    /// "verbunden", die Karten standen auf dem letzten Wert, und auch
    /// die Statistik verriet nichts, weil lange Abstaende aus ihr
    /// herausgefiltert werden.
    pub geraet_steht: bool,
    /// Nach einem Beenden von Hand: keine Startautomatik, bis einmal
    /// wirklich kein Strom mehr floss.
    ///
    /// Sonst legt die Automatik im selben Durchlauf sofort wieder los,
    /// und die Aufzeichnung laesst sich nicht beenden, solange Strom
    /// fliesst.
    auto_start_gesperrt: bool,
    /// Welcher Sollzustand zuletzt angewandt wurde.
    ///
    /// Getrennt von `awake_held`: wo das System nichts dergleichen
    /// kennt, bleibt `awake_held` dauerhaft falsch. Haenge die
    /// Entscheidung daran, wuerde bei jedem Durchlauf erneut
    /// angefordert und gemeldet -- fuenfmal je Sekunde dieselbe
    /// Warnung, und das Protokoll besteht aus nichts anderem mehr.
    awake_angewandt: bool,
    pub sweep: Duration,
    pub runs_dir: PathBuf,
    /// Nur Messpunkte aufzeichnen, die sich geaendert haben.
    pub only_on_change: bool,
    /// Auch Schaechte ohne Stromfluss in die Datei schreiben.
    ///
    /// Aus gutem Grund voreingestellt aus: eine ruhende Zelle zappelt um
    /// ein paar Millivolt, und jedes Zappeln waere eine Zeile. Ueber
    /// Stunden sind das Zehntausende Zeilen ohne Aussage. Die Ruhespannung
    /// vor dem Lauf wird davon unabhaengig gemerkt.
    pub record_idle: bool,
    /// Aufzeichnung selbsttaetig starten, sobald irgendwo Strom fliesst.
    pub auto_start: bool,
    /// Selbsttaetig beenden nach so vielen stromlosen Minuten; 0 ist aus.
    pub auto_stop_min: u64,
    /// Zahlen in den Dateien mit Komma statt Punkt.
    pub decimal_comma: bool,
}

impl AppState {
    pub(crate) fn new(runs_dir: PathBuf) -> Self {
        Self {
            schreibfehler_gemeldet: false,
            connected: false,
            error: None,
            info: DeviceInfo::default(),
            serial: None,
            usb_serial: String::new(),
            sensors: None,
            channels: 6,
            slots: (0..6).map(SlotState::new).collect(),
            run: None,
            stats: Stats::default(),
            log: VecDeque::new(),
            log_seq: 0,
            cutoff_v: 0.90,
            cutoffs: vec![1.00, 0.90, 0.80],
            min_run_mah: 1.0,
            keep_awake: true,
            awake_held: false,
            awake_angewandt: false,
            geraet_steht: false,
            auto_start_gesperrt: false,
            sweep: DEFAULT_SWEEP,
            runs_dir,
            only_on_change: true,
            record_idle: false,
            auto_start: false,
            auto_stop_min: 5,
            decimal_comma: false,
        }
    }

    /// Die Schwellen, gegen die ausgewertet wird: die Liste plus die
    /// eingestellte Endspannung, absteigend und ohne Dubletten.
    pub fn effective_cutoffs(&self) -> Vec<f64> {
        let mut out = self.cutoffs.clone();
        if !out.iter().any(|c| (c - self.cutoff_v).abs() < 0.001) {
            out.push(self.cutoff_v);
        }
        // Kein unwrap auf Messwerten: Command::SetCutoffs prueft
        // nichts, und ein NaN wuerde hier das Programm beenden.
        out.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    fn log(&mut self, text: impl Into<String>) {
        let line = format!("{}  {}", Local::now().format("%H:%M:%S"), text.into());
        self.log_seq += 1;
        self.log.push_back(line);
        while self.log.len() > 500 {
            self.log.pop_front();
        }
    }
}

/// Befehle von der Oberflaeche an den Sampler.
pub enum Command {
    StartRun { note: String },
    StopRun,
    SetLabel { slot: u8, label: String },
    SetSweep(Duration),
    SetCutoff(f64),
    SetOnlyOnChange(bool),
    SetRecordIdle(bool),
    SetCutoffs(Vec<f64>),
    SetAutoStart(bool),
    SetAutoStop(u64),
    SetDecimalComma(bool),
    SetMinRun(f64),
    SetKeepAwake(bool),
    /// Anderer Speicherort; gilt ab dem naechsten Lauf.
    SetRunsDir(PathBuf),
    ResetSlot(u8),
    Reconnect,
    /// Benennt das Geraet um. Es startet danach sofort neu.
    Rename(String),
    Shutdown,
}

#[cfg(not(target_arch = "wasm32"))]
/// Der Hintergrund-Sampler.
pub struct Sampler {
    pub state: Arc<Mutex<AppState>>,
    tx: Sender<Command>,
    handle: Option<JoinHandle<()>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Sampler {
    /// Startet den Hintergrund-Thread.
    pub fn start(runs_dir: PathBuf) -> Self {
        let state = Arc::new(Mutex::new(AppState::new(runs_dir)));
        let (tx, rx) = mpsc::channel();
        let worker_state = Arc::clone(&state);
        let handle = thread::Builder::new()
            .name("isdt-sampler".into())
            .spawn(move || run_loop(worker_state, rx))
            .expect(tr("Sampler-Thread liess sich nicht starten", "Could not start the sampler thread"));
        Self {
            state,
            tx,
            handle: Some(handle),
        }
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Sampler {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Gleitender Mittelwert.
#[cfg(not(target_arch = "wasm32"))]
fn smooth(old: f64, new: f64) -> f64 {
    if old <= 0.0 {
        new
    } else {
        old * 0.9 + new * 0.1
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run_loop(state: Arc<Mutex<AppState>>, rx: Receiver<Command>) {
    let mut charger: Option<Charger> = None;
    let mut writer: Option<RunWriter> = None;
    // Seit wann nirgends mehr Strom fliesst; fuer das automatische Ende.
    let mut idle_since: Option<Instant> = None;

    loop {
        // -- Befehle abarbeiten --
        loop {
            match rx.try_recv() {
                Ok(Command::Shutdown) | Err(TryRecvError::Disconnected) => {
                    // Nur zu leeren reicht nicht: ein Durchgang, der
                    // noch laeuft, bekommt dann kein finish() und
                    // damit keine Auswertung. Nach sieben Stunden
                    // Entladen, am Ende per Fensterkreuz beendet,
                    // blieben nur die Rohwerte uebrig -- mAh, mWh und
                    // die Schwellen stehen nirgends sonst.
                    stop_run(&state, &mut writer, false);
                    return;
                }
                Ok(cmd) => handle_command(cmd, &state, &mut charger, &mut writer),
                Err(TryRecvError::Empty) => break,
            }
        }

        // -- Verbindung sicherstellen --
        if charger.is_none() {
            match Charger::open_first() {
                Ok(mut c) => {
                    let label = c.label.clone();
                    let usb_serial = c.usb_serial.clone();
                    let info = c.device_info().unwrap_or_default();
                    let serial = c.serial_number().ok().flatten();
                    let sensors = c.sensors().ok().flatten();
                    let channels = if info.model.is_empty() {
                        channels_for_model("")
                    } else {
                        c.detect_channel_count(&info.model, 16)
                    };
                    let mut st = state.lock().unwrap();
                    st.connected = true;
                    st.error = None;
                    st.log(tf!(
                        "Verbunden mit {} als {} ({} Schächte, FW {})", "Connected to {} as {} ({} slots, FW {})",
                        label,
                        if info.model.is_empty() {
                            tr("Ladegerät", "charger")
                        } else {
                            &info.model
                        },
                        channels,
                        info.app_version
                    ));
                    st.info = info;
                    st.serial = serial;
                    st.usb_serial = usb_serial;
                    st.sensors = sensors;
                    if st.channels != channels {
                        // Die Schaechte NICHT neu anlegen: in ihnen
                        // stecken die bereits festgehaltenen Ergebnisse
                        // des laufenden Mitschnitts, und die stehen
                        // nirgends sonst. Die Erkennung haengt an einem
                        // einzigen Byte -- eine unplausible Antwort
                        // beim Wiederverbinden hat frueher gereicht,
                        // um Stunden Arbeit zu verwerfen.
                        st.channels = channels;
                        let soll = usize::from(channels);
                        while st.slots.len() < soll {
                            let n = st.slots.len() as u8;
                            st.slots.push(SlotState::new(n));
                        }
                        // Kuerzen nur, wenn dabei nichts verlorengeht.
                        let behalten = st.run.is_some()
                            || st.slots.iter().skip(soll).any(|s| {
                                !s.results.is_empty() || s.phase == Phase::Running
                            });
                        if st.slots.len() > soll && !behalten {
                            st.slots.truncate(soll);
                        }
                    }
                    drop(st);
                    charger = Some(c);
                }
                Err(e) => {
                    let mut st = state.lock().unwrap();
                    if st.connected || st.error.is_none() {
                        st.log(tf!("Nicht verbunden: {e}", "Not connected: {e}"));
                    }
                    st.connected = false;
                    st.error = Some(e.to_string());
                    drop(st);
                    thread::sleep(Duration::from_millis(1500));
                    continue;
                }
            }
        }

        // -- Ein Durchlauf ueber alle Schaechte --
        //
        // Den Wachzustand bei jedem Durchlauf nachfuehren statt an
        // jeder Stelle, die einen Lauf startet oder beendet. Es gibt
        // davon mehrere (Knopf, Automatik, Geraeteumschaltung,
        // Programmende), und eine vergessene haette genau das zur
        // Folge, was hier verhindert werden soll. Der Aufruf kostet
        // nichts, solange sich nichts aendert.
        wachzustand_nachfuehren(&state);

        let sweep_started = Instant::now();
        let (channels, sweep, cutoffs, only_on_change, record_idle, min_run_mah) = {
            let st = state.lock().unwrap();
            (
                st.channels,
                st.sweep,
                st.effective_cutoffs(),
                st.only_on_change,
                st.record_idle,
                st.min_run_mah,
            )
        };

        let mut failed = None;
        let mut readings: Vec<(u8, Metrics, Instant)> = Vec::with_capacity(channels as usize);

        if let Some(c) = charger.as_mut() {
            for ch in 0..channels {
                match c.metrics(ch) {
                    Ok(Some(m)) => readings.push((ch, m, Instant::now())),
                    Ok(None) => {}
                    Err(e) => {
                        failed = Some(e.to_string());
                        break;
                    }
                }
            }
        }

        if let Some(err) = failed {
            charger = None;
            let mut st = state.lock().unwrap();
            st.connected = false;
            st.error = Some(err.clone());
            st.log(tf!("Verbindung verloren: {err}", "Connection lost: {err}"));
            drop(st);
            thread::sleep(Duration::from_millis(1000));
            continue;
        }

        let roundtrip = charger
            .as_ref()
            .map(|c| c.last_roundtrip.as_secs_f64() * 1000.0)
            .unwrap_or(0.0);

        // -- Wachhund: meldet das Geraet ueberhaupt noch etwas? --
        //
        // Byte-gleiche Pakete (eingefrorene Firmware, Selective
        // Suspend ohne Fehlermeldung) laufen durch die
        // Wiederholungserkennung und loesen nirgends etwas aus: kein
        // Fehler, kein Abschluss, keine Abschaltautomatik. Die
        // Oberflaeche sah dabei kerngesund aus, waehrend nichts mehr
        // passierte.
        {
            let mut st = state.lock().unwrap();
            let neuster = st.slots.iter().filter_map(|s| s.last_change).max();
            let steht = st.run.is_some()
                && neuster.is_some_and(|t| sweep_started.duration_since(t) >= STALE_AFTER);
            if steht != st.geraet_steht {
                st.geraet_steht = steht;
                if steht {
                    st.log(
                        tr("Achtung: Das Gerät meldet seit über einer Minute keinen neuen \
                         Wert. Aufzeichnung läuft weiter, es kommt aber nichts an.", "Warning: the device has not reported a new value for over a minute. The recording continues, but nothing is arriving.")
                            .to_string(),
                    );
                } else {
                    st.log(tr("Das Gerät meldet wieder neue Werte.", "The device is reporting new values again.").to_string());
                }
            }
        }

        // -- Automatik, bevor die Messwerte verrechnet werden --
        //
        // Hier und nicht danach: der Start setzt die Schaechte zurueck,
        // und ein gerade begonnener Durchgang soll nicht im selben
        // Atemzug wieder verworfen werden.
        {
            let any_active = readings.iter().any(|(_, m, _)| m.is_active());
            let (auto_start, auto_stop_min, running, gesperrt) = {
                let mut st = state.lock().unwrap();
                // Die Sperre faellt, sobald einmal wirklich nichts mehr
                // floss -- dann ist der naechste Strom ein neuer
                // Vorgang und nicht die Fortsetzung des beendeten.
                if !any_active {
                    st.auto_start_gesperrt = false;
                }
                (
                    st.auto_start,
                    st.auto_stop_min,
                    st.run.is_some(),
                    st.auto_start_gesperrt,
                )
            };

            if any_active {
                idle_since = None;
                if auto_start && !running && !gesperrt {
                    start_run(&state, &mut writer, String::new(), true);
                }
            } else if running && auto_stop_min > 0 {
                let since = *idle_since.get_or_insert(Instant::now());
                if since.elapsed() >= Duration::from_secs(auto_stop_min * 60) {
                    stop_run(&state, &mut writer, true);
                    idle_since = None;
                }
            }
        }

        process_readings(
            &state,
            &mut writer,
            readings,
            &cutoffs,
            only_on_change,
            record_idle,
            min_run_mah,
        );

        {
            let mut st = state.lock().unwrap();
            st.stats.sweeps += 1;
            st.stats.sweep_ms = smooth(
                st.stats.sweep_ms,
                sweep_started.elapsed().as_secs_f64() * 1000.0,
            );
            st.stats.roundtrip_ms = smooth(st.stats.roundtrip_ms, roundtrip);
            if let (Some(run), Some(w)) = (st.run.as_mut(), writer.as_ref()) {
                run.rows = w.rows;
            }
        }

        // -- Takt halten --
        let spent = sweep_started.elapsed();
        if spent < sweep {
            thread::sleep(sweep - spent);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn process_readings(
    state: &Arc<Mutex<AppState>>,
    writer: &mut Option<RunWriter>,
    readings: Vec<(u8, Metrics, Instant)>,
    cutoffs: &[f64],
    only_on_change: bool,
    record_idle: bool,
    min_run_mah: f64,
) {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut messages: Vec<String> = Vec::new();
    let mut results_changed = false;
    // Abstaende zwischen zwei neuen Geraetewerten. Werden erst nach der
    // Schleife verrechnet, weil dort `st.slots` ausgeliehen ist.
    let mut update_gaps: Vec<f64> = Vec::new();
    let mut duplicates: u64 = 0;

    {
        let mut st = state.lock().unwrap();
        let run_id = st.run.as_ref().map(|r| r.id.clone());

        for (ch, m, at) in readings {
            let Some(slot) = st.slots.iter_mut().find(|s| s.slot == ch) else {
                continue;
            };

            let sig = m.signature();
            let changed = slot.last_signature != Some(sig);
            slot.last_signature = Some(sig);
            slot.latest = Some(m.clone());

            if !changed {
                duplicates += 1;
                if only_on_change {
                    // Derselbe Messwert wie zuvor: nichts aufzeichnen, aber
                    // `latest` ist oben schon aktualisiert, damit die
                    // Anzeige lebendig bleibt.
                    continue;
                }
            } else {
                slot.updates += 1;
                if let Some(prev) = slot.last_change {
                    let gap = at.duration_since(prev).as_secs_f64() * 1000.0;
                    // Nur plausible Abstaende verrechnen; Ausreisser beim
                    // Starten oder nach einem Verbindungsabriss verfaelschen
                    // den Mittelwert sonst.
                    if (100.0..5000.0).contains(&gap) {
                        update_gaps.push(gap);
                    }
                }
                slot.last_change = Some(at);
            }

            if m.is_active() {
                // Ein Durchgang endet nicht bei einer Spannung, sondern wenn
                // das Geraet selbst umschaltet. Der C4 EVO haelt an der
                // eingestellten Endspannung noch eine Weile Strom; wer bei
                // der Spannung abbricht, verschenkt diesen Rest. Die
                // Endspannung ist deshalb nur noch eine Auswerteschwelle.
                //
                // Diese Sperre verhindert, dass der abklingende Reststrom
                // nach dem Umschalten als neuer Durchgang gilt.
                if slot.phase == Phase::Done && !slot.armed {
                    // Ein Richtungswechsel ist kein Reststrom, sondern
                    // ein neuer Durchgang: nach dem Entladen laedt der
                    // C4 EVO dieselbe Zelle oft gleich wieder auf. Den
                    // duerfen wir nicht verschlucken, waehrend wir auf
                    // Ruhe warten -- sonst fehlte der Anfang der
                    // Ladekurve.
                    if slot.discharging == m.is_discharging() {
                        continue;
                    }
                }

                // Wechselt die Richtung mitten im Durchgang -- etwa vom
                // Entladen aufs Laden --, ist der alte Durchgang zu Ende und
                // ein neuer faengt an. Beide bleiben erhalten.
                if slot.phase == Phase::Running && slot.discharging != m.is_discharging() {
                    let auf = if m.is_discharging() {
                        tr("Entladen", "discharging")
                    } else {
                        tr("Laden", "charging")
                    };
                    let gezaehlt =
                        slot.finish(tf!("Gerät schaltete auf {auf} um", "Device switched to {auf}"), cutoffs, min_run_mah);
                    messages.push(if gezaehlt {
                        tf!(
                            "Schacht {} fertig: {:.0} mAh / {:.0} mWh — Gerät schaltete auf {auf} um{}", "Slot {} done: {:.0} mAh / {:.0} mWh — device switched to {auf}{}",
                            ch + 1,
                            slot.mah,
                            slot.mwh,
                            slot.luecken_hinweis()
                        )
                    } else {
                        tf!(
                            "Schacht {} verworfen: nur {:.1} mAh, das war das Einlegen", "Slot {} discarded: only {:.1} mAh, that was the cell being inserted",
                            ch + 1,
                            slot.mah
                        )
                    });
                    results_changed |= gezaehlt;
                    // Der Wechsel ist selbst der Startschuss fuer den naechsten.
                    slot.armed = true;
                }

                slot.inactive_since = None;

                if slot.phase != Phase::Running {
                    slot.begin(&m, at);
                    messages.push(tf!(
                        "Schacht {} {}", "Slot {} is {}",
                        ch + 1,
                        if m.is_discharging() {
                            tr("entlädt", "discharging")
                        } else {
                            tr("lädt", "charging")
                        }
                    ));
                }
                slot.integrate(&m, at);
            } else {
                if slot.phase == Phase::Running {
                    // Kurze Aussetzer sind kein Ende. Erst wenn der Strom
                    // eine Weile wegbleibt, ist der Durchgang vorbei.
                    let since = *slot.inactive_since.get_or_insert(at);
                    if at.duration_since(since) >= FINISH_AFTER {
                        let gezaehlt = slot.finish(
                            crate::lang::modus_ende(m.mode_id),
                            cutoffs,
                            min_run_mah,
                        );
                        messages.push(if gezaehlt {
                            tf!(
                                "Schacht {} fertig: {:.0} mAh / {:.0} mWh{}", "Slot {} done: {:.0} mAh / {:.0} mWh{}",
                                ch + 1,
                                slot.mah,
                                slot.mwh,
                                slot.luecken_hinweis()
                            )
                        } else {
                            tf!(
                                "Schacht {} verworfen: nur {:.1} mAh, das war das Einlegen", "Slot {} discarded: only {:.1} mAh, that was the cell being inserted",
                                ch + 1,
                                slot.mah
                            )
                        });
                        results_changed |= gezaehlt;
                    }
                } else if !slot.armed && slot.darf_wieder_scharf(&m, at) {
                    // Strom ist versiegt und bleibt es: der naechste
                    // Durchgang darf beginnen.
                    slot.armed = true;
                }
                if m.voltage_v > 0.05 {
                    slot.last_idle_voltage = m.voltage_v;
                }
            }

            // Ohne Stromfluss steht nur Rauschen in der Zeile, es sei
            // denn, der Benutzer will es ausdruecklich.
            if run_id.is_some() && (record_idle || m.is_active()) {
                rows.push(build_row(run_id.as_deref().unwrap_or(""), slot, &m));
            }
        }

        for msg in messages {
            st.log(msg);
        }
        st.stats.duplicate_polls += duplicates;
        for gap in update_gaps {
            st.stats.device_update_ms = smooth(st.stats.device_update_ms, gap);
        }
    }

    // Erst schreiben, dann zaehlen -- und einen Fehler nicht
    // verschlucken. Frueher stand der Zaehler vor dem Schreiben und
    // der Fehler ging in `let _`: auf einem abgezogenen Stick oder
    // einer vollen Platte meldete die Statuszeile dann munter
    // Messpunkte, die nirgends lagen. Ein verdeckter Verlust ist
    // schlimmer als ein lauter.
    let mut geschrieben = 0u64;
    let mut schreibfehler: Option<String> = None;
    if let Some(w) = writer.as_mut() {
        for row in &rows {
            match w.write_row(row) {
                Ok(()) => geschrieben += 1,
                Err(e) => {
                    if schreibfehler.is_none() {
                        schreibfehler = Some(e.to_string());
                    }
                }
            }
        }
    }
    if geschrieben > 0 || schreibfehler.is_some() {
        let mut st = state.lock().unwrap();
        st.stats.samples_recorded += geschrieben;
        if let Some(e) = schreibfehler {
            // Nur beim ersten Mal, sonst steht das Protokoll voll.
            if !st.schreibfehler_gemeldet {
                st.schreibfehler_gemeldet = true;
                st.log(tf!(
                    "Achtung: Messwerte liessen sich nicht schreiben — {e}. \
                     Die Aufzeichnung ist ab hier lückenhaft.", "Warning: samples could not be written — {e}. The recording has gaps from here on."
                ));
            }
        }
    }

    if results_changed {
        // Zu einem fertigen Ergebnis gehoeren seine Messwerte
        // vollstaendig auf die Platte. Bei zwei echten Laeufen vom
        // 18. und 19.12.2026 fehlten in messwerte.csv die letzten
        // Sekunden, weil sie beim Schliessen des Programms noch im
        // Puffer standen.
        if let Some(w) = writer.as_mut() {
            let _ = w.flush();
        }
        save_report(state, writer);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn build_row(run_id: &str, slot: &SlotState, m: &Metrics) -> Vec<String> {
    let (mode, _) = m.mode_text();
    let (chem, _) = m.chemistry_text();
    let (size, _) = m.size_text();
    vec![
        run_id.to_string(),
        Local::now().format("%Y-%m-%dT%H:%M:%S%.3f%:z").to_string(),
        format!("{:.3}", slot.runtime_s()),
        (slot.slot + 1).to_string(),
        slot.label.clone(),
        m.mode_id.to_string(),
        mode.to_string(),
        chem.to_string(),
        size.to_string(),
        format!("{:.3}", m.voltage_v),
        format!("{:.3}", m.current_a),
        format!("{:.3}", slot.mah),
        format!("{:.3}", slot.mwh),
        format!("{:.1}", m.power_mw()),
        m.power_raw.to_string(),
        m.capacity_raw.to_string(),
        m.energy_mwh.to_string(),
        m.device_time_s.to_string(),
        m.temperature_c.to_string(),
        m.internal_temperature_c.to_string(),
        m.resistance_mohm.to_string(),
        m.progress_pct.to_string(),
    ]
}

#[cfg(not(target_arch = "wasm32"))]
fn save_report(state: &Arc<Mutex<AppState>>, writer: &Option<RunWriter>) {
    let Some(w) = writer else { return };
    let st = state.lock().unwrap();
    let Some(run) = st.run.as_ref() else { return };
    let report = RunReport {
        run_id: run.id.clone(),
        note: run.note.clone(),
        started: run.started.clone(),
        device_model: st.info.model.clone(),
        device_name: st.info.name.clone(),
        app_version: st.info.app_version.clone(),
        studio_version: crate::export::STUDIO_VERSION.to_string(),
        cutoff_v: st.cutoff_v,
        cutoffs: st.effective_cutoffs(),
        results: st
            .slots
            .iter()
            .flat_map(|s| s.results.iter().cloned())
            .collect(),
    };
    let dir = w.dir.clone();
    let comma = st.decimal_comma;
    drop(st);
    if let Err(e) = crate::export::write_report(&dir, &report, comma) {
        state
            .lock()
            .unwrap()
            .log(tf!("Achtung: Ergebnisse unvollständig gespeichert — {e}", "Warning: results not completely saved — {e}"));
    }
}

/// Eine Laufkennung, unter der noch nichts liegt.
///
/// Die Kennung ist der Zeitstempel auf die Sekunde. Werden zwei
/// Aufzeichnungen in derselben Sekunde begonnen -- von Hand schnell
/// hintereinander, oder weil die Automatik gleich wieder anspringt --,
/// zeigen beide auf denselben Ordner, und die zweite loescht die
/// Messwerte der ersten: `File::create` kuerzt eine vorhandene Datei
/// auf null. Deshalb wird hier weitergezaehlt, bis ein freier Name
/// gefunden ist.
#[cfg(not(target_arch = "wasm32"))]
fn freie_kennung(base: &std::path::Path) -> String {
    let stempel = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    if !base.join(&stempel).exists() {
        return stempel;
    }
    for n in 2..100 {
        let kandidat = format!("{stempel}_{n}");
        if !base.join(&kandidat).exists() {
            return kandidat;
        }
    }
    // Hundert Laeufe in derselben Sekunde gibt es nicht; falls doch,
    // lieber eine ungewoehnliche Kennung als eine ueberschriebene Datei.
    format!("{stempel}_{}", Local::now().format("%f"))
}

/// Fordert an, dass der Rechner nicht einschlaeft, solange ein Lauf
/// laeuft -- und gibt die Anforderung wieder frei, sobald keiner mehr
/// laeuft.
///
/// Darf nur aus dem Messthread gerufen werden: Windows fuehrt die
/// Anforderung je Thread (siehe power::wach_halten).
#[cfg(not(target_arch = "wasm32"))]
fn wachzustand_nachfuehren(state: &Arc<Mutex<AppState>>) {
    let mut st = state.lock().unwrap();
    let soll = st.keep_awake && st.run.is_some();
    if soll == st.awake_angewandt {
        return;
    }
    st.awake_angewandt = soll;
    let geklappt = crate::power::wach_halten(soll);
    if soll {
        if geklappt {
            st.log(tf!(
                "Der Rechner wird bis zum Ende der Aufzeichnung am Einschlafen {}", "The computer is kept awake until the recording ends. {}",
                tr("gehindert. Der Bildschirm darf ausgehen.", "The display may turn off.")
            ));
        } else {
            // Nicht verschweigen: sonst verlaesst sich jemand darauf.
            st.log(tf!(
                "Achtung: Der Rechner liess sich nicht am Einschlafen hindern. {}{}", "Warning: the computer could not be kept awake. {}{}",
                tr("Schläft er während der Aufzeichnung ein, wird nicht gezählt. ", "If it falls asleep during the recording, nothing is counted. "),
                tr("Ruhezustand bitte von Hand abschalten.", "Please disable sleep by hand.")
            ));
        }
    } else if st.awake_held {
        st.log(tr("Der Rechner darf wieder einschlafen.", "The computer may fall asleep again.").to_string());
    }
    st.awake_held = soll && geklappt;
}

/// Legt einen neuen Lauf an.
///
/// `automatic` steuert nur, was im Protokoll steht. Laeuft schon einer,
/// wird er vorher sauber geschlossen, statt die offene Datei zu verlieren.
#[cfg(not(target_arch = "wasm32"))]
fn start_run(
    state: &Arc<Mutex<AppState>>,
    writer: &mut Option<RunWriter>,
    note: String,
    automatic: bool,
) {
    if state.lock().unwrap().run.is_some() {
        stop_run(state, writer, automatic);
    }

    let (base, comma) = {
        let st = state.lock().unwrap();
        (st.runs_dir.clone(), st.decimal_comma)
    };
    let id = freie_kennung(&base);

    match RunWriter::create(&base, &id, comma) {
        Ok(w) => {
            let mut st = state.lock().unwrap();
            for s in st.slots.iter_mut() {
                s.reset();
            }
            st.schreibfehler_gemeldet = false;
            st.run = Some(RunInfo {
                id: id.clone(),
                note,
                started: Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
                rows: 0,
            });
            st.stats.samples_recorded = 0;
            st.log(if automatic {
                tf!("Aufzeichnung {id} startete von selbst: ein Schacht zieht Strom", "Recording {id} started by itself: a slot is drawing current")
            } else {
                tf!("Aufzeichnung {id} gestartet", "Recording {id} started")
            });
            drop(st);
            *writer = Some(w);
        }
        Err(e) => {
            let mut st = state.lock().unwrap();
            st.log(tf!("Aufzeichnung ließ sich nicht anlegen: {e}", "Could not create the recording: {e}"));
        }
    }
}

/// Schliesst den laufenden Durchgang ab und schreibt die Ergebnisse.
#[cfg(not(target_arch = "wasm32"))]
fn stop_run(state: &Arc<Mutex<AppState>>, writer: &mut Option<RunWriter>, automatic: bool) {
    {
        let mut st = state.lock().unwrap();
        let cutoffs = st.effective_cutoffs();
        // Beim Beenden von Hand nichts verwerfen: wer selbst auf Stop
        // drueckt, will das Ergebnis sehen, auch ein winziges. Die
        // Untergrenze ist gegen das Zucken beim Einlegen gedacht, nicht
        // gegen kurze Messungen mit Absicht.
        let min_mah = if automatic { st.min_run_mah } else { 0.0 };
        let grund = if automatic {
            crate::lang::LIEF_AUS.text()
        } else {
            crate::lang::VON_HAND.text()
        };
        for s in st.slots.iter_mut() {
            if s.phase == Phase::Running {
                s.finish(grund.into(), &cutoffs, min_mah);
            }
        }
    }
    save_report(state, writer);
    if let Some(mut w) = writer.take() {
        let _ = w.flush();
    }
    let mut st = state.lock().unwrap();
    if let Some(run) = st.run.take() {
        st.log(if automatic {
            tf!("Aufzeichnung {} endete von selbst: nirgends floss noch Strom", "Recording {} ended by itself: no current was flowing anywhere", run.id)
        } else {
            tf!("Aufzeichnung {} beendet", "Recording {} stopped", run.id)
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn handle_command(
    cmd: Command,
    state: &Arc<Mutex<AppState>>,
    charger: &mut Option<Charger>,
    writer: &mut Option<RunWriter>,
) {
    match cmd {
        Command::StartRun { note } => start_run(state, writer, note, false),
        Command::StopRun => {
            stop_run(state, writer, false);
            // Wer von Hand beendet, meint es. Ohne diese Sperre legte
            // die Startautomatik im naechsten Durchlauf -- also nach
            // 200 ms -- sofort einen neuen Lauf an, solange noch Strom
            // floss: der Knopf stand wieder auf "beenden", im Ordner lag
            // ein zweiter, fast leerer Lauf, und die Schaechte waren
            // zurueckgesetzt.
            state.lock().unwrap().auto_start_gesperrt = true;
        }
        Command::SetCutoffs(list) => {
            let mut st = state.lock().unwrap();
            st.cutoffs = list;
        }
        Command::SetAutoStart(v) => {
            let mut st = state.lock().unwrap();
            st.auto_start = v;
        }
        Command::SetAutoStop(min) => {
            let mut st = state.lock().unwrap();
            st.auto_stop_min = min;
        }
        Command::SetDecimalComma(v) => {
            let mut st = state.lock().unwrap();
            st.decimal_comma = v;
        }
        Command::SetMinRun(v) => {
            let mut st = state.lock().unwrap();
            st.min_run_mah = v.clamp(0.0, 100.0);
        }
        Command::SetKeepAwake(v) => {
            state.lock().unwrap().keep_awake = v;
            // Sofort wirksam, auch mitten in einem Lauf: wer das
            // waehrend einer Entladung einschaltet, will nicht bis zum
            // naechsten Durchlauf warten.
            wachzustand_nachfuehren(state);
        }
        Command::SetRunsDir(dir) => {
            // Der laufende Durchgang schreibt in seinen Ordner weiter;
            // mitten im Lauf die Datei zu wechseln wuerde die Messung
            // zerreissen.
            let mut st = state.lock().unwrap();
            // Das Protokoll laeuft als Einblendung ueber den Schirm
            // und landet in Bildschirmfotos. Der volle Pfad traegt
            // den Benutzernamen -- genau dafuer gibt es pfad_kurz.
            st.log(tf!("Speicherort: {}", "Storage location: {}", crate::export::pfad_kurz(&dir)));
            st.runs_dir = dir;
        }
        Command::SetLabel { slot, label } => {
            {
                let mut st = state.lock().unwrap();
                if let Some(s) = st.slots.iter_mut().find(|s| s.slot == slot) {
                    s.label = label.chars().take(crate::config::MAX_KUERZEL).collect();
                    let l = s.label.clone();
                    // Auch die schon festgehaltenen Ergebnisse umbenennen,
                    // sonst steht in der Tabelle das alte Kuerzel.
                    for r in s.results.iter_mut() {
                        r.label = l.clone();
                    }
                }
            }
            save_report(state, writer);
        }
        Command::SetSweep(d) => {
            let mut st = state.lock().unwrap();
            st.sweep = d.clamp(MIN_SWEEP, MAX_SWEEP);
        }
        Command::SetCutoff(v) => {
            let mut st = state.lock().unwrap();
            st.cutoff_v = v.clamp(0.1, 4.5);
        }
        Command::SetOnlyOnChange(b) => {
            let mut st = state.lock().unwrap();
            st.only_on_change = b;
        }
        Command::SetRecordIdle(b) => {
            let mut st = state.lock().unwrap();
            st.record_idle = b;
        }
        Command::ResetSlot(slot) => {
            let mut st = state.lock().unwrap();
            if let Some(s) = st.slots.iter_mut().find(|s| s.slot == slot) {
                s.reset();
            }
        }
        Command::Reconnect => {
            *charger = None;
            let mut st = state.lock().unwrap();
            st.connected = false;
            st.log(tr("Verbindung wird neu aufgebaut", "Reconnecting"));
        }
        Command::Rename(name) => {
            if let Some(c) = charger.as_mut() {
                let r = c.rename(&name);
                let mut st = state.lock().unwrap();
                match r {
                    Ok(()) => st.log(tf!(
                        "Gerät in \"{name}\" umbenannt — es startet jetzt neu", "Device renamed to \"{name}\" — it is restarting now"
                    )),
                    Err(e) => st.log(tf!("Umbenennen schlug fehl: {e}", "Renaming failed: {e}")),
                }
                st.connected = false;
                drop(st);
                *charger = None;
            }
        }
        Command::Shutdown => {}
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// Ein Zucken beim Einlegen soll keine Ergebniszeile werden.
    ///
    /// Beobachtet am 18.12.2026: beim Einlegen einer Zelle entstand ein
    /// "Durchgang" von 0,6 mAh und 17 Sekunden, der danach in der
    /// Ergebnistabelle stand.
    #[test]
    fn ein_zucken_beim_einlegen_wird_verworfen() {
        let mut winzig = SlotState::new(0);
        winzig.phase = Phase::Running;
        winzig.mah = 0.6;
        assert!(
            !winzig.finish("Einlegen".into(), &[0.90], 1.0),
            "0,6 mAh liegen unter der Grenze"
        );
        assert!(winzig.results.is_empty(), "kein Ergebnis festgehalten");
        assert_eq!(winzig.phase, Phase::Done, "der Durchgang ist trotzdem zu");

        let mut echt = SlotState::new(0);
        echt.phase = Phase::Running;
        echt.mah = 50.1;
        assert!(echt.finish("Fertig".into(), &[0.90], 1.0), "50 mAh zaehlen");
        assert_eq!(echt.results.len(), 1);

        // Grenze 0 behaelt alles.
        let mut alles = SlotState::new(0);
        alles.phase = Phase::Running;
        alles.mah = 0.6;
        assert!(alles.finish("Von Hand".into(), &[0.90], 0.0));
        assert_eq!(alles.results.len(), 1);
    }

    /// Kopfzeile und Datenzeile muessen gleich lang sein.
    ///
    /// Spalte und Wert stehen in zwei verschiedenen Dateien. Wer eine
    /// Spalte ergaenzt und den Wert vergisst, verschiebt ab dort jede
    /// Spalte um eins -- ohne Fehlermeldung, und in einer Datei, die
    /// erst Wochen spaeter jemand anschaut.
    #[test]
    fn kopfzeile_und_datenzeile_passen_zusammen() {
        let m = Metrics {
            channel: 0,
            mode_id: 6,
            chemistry_id: 4,
            size_id: 0,
            temperature_c: 30,
            internal_temperature_c: 31,
            progress_pct: 10,
            voltage_v: 1.280,
            current_a: -0.193,
            resistance_mohm: 284,
            power_raw: -247,
            energy_mwh: 342,
            capacity_raw: 259,
            device_time_s: 5336,
        };
        let slot = SlotState::new(0);
        let row = build_row("testlauf", &slot, &m);
        assert_eq!(
            row.len(),
            crate::export::SAMPLE_COLUMNS.len(),
            "Datenzeile {} Felder, Kopfzeile {} Spalten",
            row.len(),
            crate::export::SAMPLE_COLUMNS.len()
        );

        // Und der Wert muss unter der richtigen Ueberschrift stehen.
        let spalte = crate::export::SAMPLE_COLUMNS
            .iter()
            .position(|c| *c == "dev_leistung_roh")
            .expect("Spalte fehlt");
        assert_eq!(row[spalte], "-247");
    }
    use crate::model::parse_metrics;

    /// Ein eigener Ordner je Testlauf, damit sich zwei Tests nicht in die
    /// Quere kommen.
    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "isdt-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Ein Lauf legt seine Dateien an und hinterlaesst beim Beenden einen
    /// vollstaendigen Satz, auch wenn kein einziger Messwert ankam.
    #[test]
    fn ein_lauf_legt_dateien_an_und_schliesst_sauber() {
        let dir = temp_dir("lauf");
        let state = Arc::new(Mutex::new(AppState::new(dir.clone())));
        let mut writer = None;

        start_run(&state, &mut writer, "Notiz".into(), false);
        assert!(writer.is_some(), "Schreiber angelegt");
        let id = state
            .lock()
            .unwrap()
            .run
            .as_ref()
            .expect("Lauf laeuft")
            .id
            .clone();

        stop_run(&state, &mut writer, true);
        assert!(writer.is_none(), "Schreiber geschlossen");
        assert!(state.lock().unwrap().run.is_none(), "kein Lauf mehr");

        for datei in ["messwerte.csv", "ergebnisse.csv", "ergebnisse.json"] {
            assert!(
                dir.join(&id).join(datei).exists(),
                "{datei} fehlt"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ein zweiter Start schliesst den ersten Lauf ab, statt die offene
    /// Datei einfach fallen zu lassen.
    #[test]
    fn ein_zweiter_start_schliesst_den_ersten_lauf() {
        let dir = temp_dir("zweitstart");
        let state = Arc::new(Mutex::new(AppState::new(dir.clone())));
        let mut writer = None;

        start_run(&state, &mut writer, String::new(), false);
        let erster = state.lock().unwrap().run.as_ref().unwrap().id.clone();

        // Der Ordnername kommt aus der Uhrzeit auf die Sekunde genau.
        std::thread::sleep(Duration::from_millis(1100));
        start_run(&state, &mut writer, String::new(), true);
        let zweiter = state.lock().unwrap().run.as_ref().unwrap().id.clone();

        assert_ne!(erster, zweiter, "zwei verschiedene Laeufe");
        assert!(
            dir.join(&erster).join("ergebnisse.json").exists(),
            "der erste Lauf wurde abgeschlossen"
        );
        stop_run(&state, &mut writer, false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ein laufender Durchgang wird beim Beenden festgehalten und traegt
    /// den Grund, der zum Anlass passt.
    #[test]
    fn das_beenden_haelt_laufende_schaechte_fest() {
        let dir = temp_dir("festhalten");
        let state = Arc::new(Mutex::new(AppState::new(dir.clone())));
        let mut writer = None;
        start_run(&state, &mut writer, String::new(), false);

        {
            let mut st = state.lock().unwrap();
            // Hier geht es darum, dass das Beenden laufende Schaechte
            // festhaelt. Der Schacht kommt in diesem Aufbau auf 0 mAh,
            // weil keine Zeit vergeht -- die Untergrenze wuerde ihn
            // sonst verwerfen. Die hat ihren eigenen Test.
            st.min_run_mah = 0.0;
            let t0 = Instant::now();
            let m = metrics(1.5, -0.2);
            st.slots[0].begin(&m, t0);
            st.slots[0].integrate(&m, t0);
        }

        stop_run(&state, &mut writer, true);

        let st = state.lock().unwrap();
        let r = st.slots[0].last_result().expect("Ergebnis festgehalten");
        assert!(r.discharging);
        assert_eq!(r.finish_reason, "Aufzeichnung lief automatisch aus");
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Baut einen Messwert mit Spannung und Strom, sonst aus einem echten
    /// Mitschnitt vom Geraet.
    fn metrics(u_v: f64, i_a: f64) -> Metrics {
        const PAYLOAD: &str = "df000204001c1c00f9040000750100005200300000000e010000";
        let bytes: Vec<u8> = (0..PAYLOAD.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&PAYLOAD[i..i + 2], 16).unwrap())
            .collect();
        let mut m = parse_metrics(&bytes).unwrap();
        m.voltage_v = u_v;
        m.current_a = i_a;
        m
    }

    /// Wie [`metrics`], aber mit mitlaufender Geraetelaufzeit.
    ///
    /// Ein echtes Geraet zaehlt seine Laufzeit hoch; die Vorlage oben
    /// liefert immer dieselbe Zahl. Wo ein Test ueber eine groessere
    /// Zeitluecke integriert, muss sie mitwandern, sonst liest der
    /// Waechter in `integrate` das zu Recht als stillstehendes Geraet.
    fn metrics_t(u_v: f64, i_a: f64, dev_t_s: u32) -> Metrics {
        let mut m = metrics(u_v, i_a);
        m.device_time_s = dev_t_s;
        m
    }

    fn state() -> AppState {
        AppState::new(PathBuf::from("."))
    }

    #[test]
    fn schwellen_enthalten_die_eingestellte_endspannung() {
        let mut st = state();
        st.cutoff_v = 0.95;
        // Absteigend, ohne Dubletten, mit der eingestellten Schwelle drin.
        assert_eq!(st.effective_cutoffs(), vec![1.00, 0.95, 0.90, 0.80]);
    }

    #[test]
    fn eine_schwelle_die_schon_dabei_ist_kommt_nicht_doppelt() {
        let mut st = state();
        st.cutoff_v = 0.90;
        assert_eq!(st.effective_cutoffs(), vec![1.00, 0.90, 0.80]);
    }

    #[test]
    fn integration_ueber_eine_stunde_ergibt_den_strom_in_mah() {
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.5, -0.2, 0), t0);
        s.integrate(&metrics_t(1.5, -0.2, 0), t0);
        // Eine Stunde bei 0,2 A sind 200 mAh und bei 1,5 V 300 mWh.
        s.integrate(&metrics_t(1.5, -0.2, 3600), t0 + Duration::from_secs(3600));

        assert!((s.mah - 200.0).abs() < 0.01, "mAh: {}", s.mah);
        assert!((s.mwh - 300.0).abs() < 0.01, "mWh: {}", s.mwh);
        assert_eq!(s.samples.len(), 2);
    }

    #[test]
    fn der_erste_messpunkt_zaehlt_noch_nichts() {
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics(1.5, -0.2), t0);
        s.integrate(&metrics(1.5, -0.2), t0);
        // Ohne ein zweites Intervall gibt es nichts zu integrieren.
        assert_eq!(s.mah, 0.0);
        assert_eq!(s.mwh, 0.0);
    }

    #[test]
    fn zwei_laeufe_in_derselben_sekunde_teilen_sich_keinen_ordner() {
        // Sonst kuerzt File::create die messwerte.csv des ersten Laufs
        // auf null, und seine Messung ist weg.
        let basis = std::env::temp_dir().join("isdt-test-kennung");
        let _ = std::fs::remove_dir_all(&basis);
        std::fs::create_dir_all(&basis).unwrap();

        let erste = freie_kennung(&basis);
        std::fs::create_dir_all(basis.join(&erste)).unwrap();
        let zweite = freie_kennung(&basis);
        std::fs::create_dir_all(basis.join(&zweite)).unwrap();
        let dritte = freie_kennung(&basis);

        assert_ne!(erste, zweite);
        assert_ne!(zweite, dritte);
        assert_ne!(erste, dritte);
        assert!(zweite.starts_with(&erste), "{zweite} soll auf {erste} aufbauen");
        let _ = std::fs::remove_dir_all(&basis);
    }

    #[test]
    fn eine_luecke_mit_laufendem_geraet_zaehlt_voll() {
        // Unsere Abfrage haengt zehn Minuten, das Geraet entlaedt
        // weiter -- seine Laufzeit waechst mit. Die Ladung ist echt
        // geflossen und gehoert gezaehlt.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.5, -0.2, 0), t0);
        s.integrate(&metrics_t(1.5, -0.2, 0), t0);
        s.integrate(&metrics_t(1.5, -0.2, 600), t0 + Duration::from_secs(600));

        // Zehn Minuten bei 0,2 A sind 33,3 mAh.
        assert!((s.mah - 33.333).abs() < 0.01, "mAh: {}", s.mah);
        assert_eq!(s.skipped_s, 0.0);
    }

    #[test]
    fn ein_geraeteneustart_in_einer_luecke_zaehlt_nicht_voll() {
        // Das Geraet wurde abgezogen und nach zehn Minuten wieder
        // angesteckt; seine Laufzeit faengt dann von vorn an. Frueher
        // fiel das durch die Pruefung "Laufzeit gewachsen?" und die
        // volle Uhrzeit-Luecke wurde gezaehlt -- 83 mAh bei 0,5 A, die
        // nie geflossen sind, und ohne jeden Hinweis.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.5, -0.5, 5000), t0);
        s.integrate(&metrics_t(1.5, -0.5, 5000), t0);
        // Zurueck, und seit 12 s wieder am Laufen.
        s.integrate(&metrics_t(1.5, -0.5, 12), t0 + Duration::from_secs(600));

        // Hoechstens die 12 s, die das Geraet seit dem Neustart laeuft.
        let hoechstens = 0.5 * 1000.0 * 12.0 / 3600.0;
        assert!(s.mah <= hoechstens + 0.01, "mAh = {}", s.mah);
        assert!((s.skipped_s - 588.0).abs() < 0.01, "{}", s.skipped_s);
    }

    #[test]
    fn eine_stehende_uhr_holt_die_geraetezeit_nach() {
        // Unter Linux und macOS zaehlt Instant die Schlafzeit des
        // Rechners nicht mit. Das Geraet am Dauerstrom entlaedt aber
        // weiter. Ohne Gegenprobe fehlten hier 33 mAh -- der gleiche
        // Fehler wie die erfundene Luecke, nur andersherum, und darum
        // genauso still.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.5, -0.2, 100), t0);
        s.integrate(&metrics_t(1.5, -0.2, 100), t0);
        // Die Uhr zeigt 0,2 s, das Geraet ist 600 s weiter.
        s.integrate(
            &metrics_t(1.5, -0.2, 700),
            t0 + Duration::from_millis(200),
        );

        let erwartet = 0.2 * 1000.0 * 600.0 / 3600.0;
        assert!((s.mah - erwartet).abs() < 0.1, "mAh = {}", s.mah);
        assert!((s.caught_up_s - 599.8).abs() < 0.01, "{}", s.caught_up_s);
        assert!(
            s.luecken_hinweis().contains("Uhr des Rechners stand"),
            "{}",
            s.luecken_hinweis()
        );
    }

    #[test]
    fn der_warnhinweis_gilt_nur_fuer_den_eigenen_durchgang() {
        // Der erste Durchgang hatte eine echte Luecke. Der zweite lief
        // sauber -- und trug trotzdem denselben Warnhinweis, weil begin
        // den Zaehler nicht zuruecksetzte.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.5, -0.2, 100), t0);
        s.integrate(&metrics_t(1.5, -0.2, 100), t0);
        s.integrate(&metrics_t(1.5, -0.2, 100), t0 + Duration::from_secs(600));
        assert!(!s.luecken_hinweis().is_empty(), "erster Durchgang warnt");

        let t1 = t0 + Duration::from_secs(900);
        s.begin(&metrics_t(1.5, -0.2, 0), t1);
        s.integrate(&metrics_t(1.5, -0.2, 0), t1);
        s.integrate(&metrics_t(1.5, -0.2, 1), t1 + Duration::from_secs(1));

        assert!(
            s.luecken_hinweis().is_empty(),
            "zweiter Durchgang warnt zu Unrecht: {}",
            s.luecken_hinweis()
        );
    }

    #[test]
    fn ein_stromloses_geraet_bekommt_die_luecke_nicht_gutgeschrieben() {
        // Nachgestellt aus einer echten Messung: Kabel gezogen,
        // 26,3 Sekunden spaeter wieder dran. Das Geraet war stromlos
        // und faengt bei null an. Vorher zaehlte es 629 Sekunden.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.412, 1.111, 606), t0);
        s.integrate(&metrics_t(1.412, 1.111, 629), t0 + Duration::from_millis(22_431));
        let vor_der_luecke = s.mah;

        // Wiederverbunden: Geraetelaufzeit zurueck auf null.
        s.integrate(
            &metrics_t(1.382, 0.579, 0),
            t0 + Duration::from_millis(48_717),
        );

        assert!(
            (s.mah - vor_der_luecke).abs() < 1e-9,
            "die Luecke hat {:.3} mAh gutgeschrieben, die nie geflossen sind",
            s.mah - vor_der_luecke
        );
        assert!(
            s.skipped_s > 25.0,
            "die uebersprungene Zeit muss festgehalten werden, war {:.1} s",
            s.skipped_s
        );
        assert!(
            s.samples.last().unwrap().t_s <= 22.5,
            "die gezaehlte Zeit darf nicht ueber die Luecke springen, war {:.1} s",
            s.samples.last().unwrap().t_s
        );
    }

    #[test]
    fn die_schwellenwerte_rechnen_dieselbe_luecke_nicht_wieder_mit() {
        // Der eigentliche Fallstrick an der Lueckenrechnung: `mah`
        // laesst die Luecke aus, aber analysis::evaluate integriert
        // noch einmal ueber dieselben Messpunkte. Stand dort die rohe
        // Uhrzeit, kamen 0,2 A x 600 s = 33 mAh wieder herein -- im
        // selben Bericht stand dann "1800 mAh" und darunter
        // "bis 0,90 V: 1833 mAh, Gemessen". Die gezaehlte Zeitachse
        // haelt beide Zahlen zusammen.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.2, -0.2, 100), t0);
        s.integrate(&metrics_t(1.2, -0.2, 100), t0);
        // Eine Viertelstunde echte Messung ...
        s.integrate(&metrics_t(1.0, -0.2, 1000), t0 + Duration::from_secs(900));
        // ... dann zehn Minuten Schlaf, in denen auch das Geraet stand
        // (seine Laufzeit bleibt bei 1000) ...
        s.integrate(&metrics_t(1.0, -0.2, 1000), t0 + Duration::from_secs(1500));
        // ... und danach zehn Minuten, die beide mitgingen.
        s.integrate(&metrics_t(0.90, -0.2, 1600), t0 + Duration::from_secs(2100));

        // Gezaehlt wurden 1500 s, nicht 2100.
        let gezaehlt = s.samples.last().unwrap().t_s;
        assert!((gezaehlt - 1500.0).abs() < 0.5, "gezaehlte Achse: {gezaehlt}");
        assert!((s.mah - 83.3).abs() < 0.5, "Zaehler: {}", s.mah);

        // Die Auswertung laeuft ueber dieselben Messpunkte bis zur
        // Schwelle, die der letzte Messpunkt genau trifft -- sie muss
        // also auf dieselbe Ladung kommen wie der laufende Zaehler.
        let aus = crate::analysis::evaluate(&s.samples, 0.90).expect("Schwelle wird getroffen");
        assert!(
            (aus.mah - s.mah).abs() < 0.5,
            "Zaehler {} gegen Auswertung {}",
            s.mah,
            aus.mah
        );
        // Gegenprobe: ueber die rohe Uhrzeit waeren es 116,7 mAh
        // gewesen, also 33 erfundene.
        assert!(aus.mah < 90.0, "Luecke wieder mitgerechnet: {}", aus.mah);
    }

    #[test]
    fn eine_luecke_mit_stehendem_geraet_zaehlt_nicht() {
        // Der Rechner schlief zehn Minuten, das Geraet stand mit ihm:
        // seine Laufzeit blieb stehen. Wuerde hier weitergerechnet,
        // stuenden 33 mAh in der Datei, die nie geflossen sind.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.5, -0.2, 100), t0);
        s.integrate(&metrics_t(1.5, -0.2, 100), t0);
        s.integrate(&metrics_t(1.5, -0.2, 100), t0 + Duration::from_secs(600));

        assert_eq!(s.mah, 0.0, "nichts erfinden");
        assert!((s.skipped_s - 600.0).abs() < 0.01, "{}", s.skipped_s);
        assert!(
            s.luecken_hinweis().contains("600 s Messlücke"),
            "{}",
            s.luecken_hinweis()
        );
    }

    #[test]
    fn kleine_luecken_bleiben_unberuehrt() {
        // Der Normalfall: das Geraet meldet etwa im Sekundentakt, und
        // seine Laufzeit ist nur sekundengenau. Dort darf der Waechter
        // nicht eingreifen, sonst verschwinden staendig Bruchteile.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.5, -0.2, 100), t0);
        s.integrate(&metrics_t(1.5, -0.2, 100), t0);
        s.integrate(&metrics_t(1.5, -0.2, 100), t0 + Duration::from_secs(4));

        assert!(s.mah > 0.0, "vier Sekunden gehoeren gezaehlt");
        assert_eq!(s.skipped_s, 0.0);
    }

    #[test]
    fn die_sperre_oeffnet_sich_nicht_schon_im_naechsten_durchlauf() {
        // Der eigentliche Fehler lag nicht in finish(), sondern darin,
        // dass der naechste stromlose Messwert 200 ms spaeter sofort
        // wieder scharf stellte -- mit eingelegter Zelle.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.inactive_since = Some(t0);
        let mit_zelle = metrics_t(1.25, 0.0, 100);
        assert!(mit_zelle.has_cell(), "Testannahme: Zelle steckt");

        assert!(
            !s.darf_wieder_scharf(&mit_zelle, t0 + Duration::from_millis(200)),
            "200 ms Ruhe reichen nicht"
        );
        assert!(
            !s.darf_wieder_scharf(&mit_zelle, t0 + Duration::from_secs(30)),
            "auch 30 s noch nicht"
        );
        assert!(
            s.darf_wieder_scharf(&mit_zelle, t0 + Duration::from_secs(60)),
            "nach einer Minute Ruhe aber schon"
        );
    }

    #[test]
    fn eine_herausgenommene_zelle_gibt_den_schacht_sofort_frei() {
        // Wer die Zelle wechselt, will nicht eine Minute warten.
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.inactive_since = Some(t0);
        let leer = metrics_t(0.0, 0.0, 0);
        assert!(!leer.has_cell(), "Testannahme: Schacht ist leer");
        assert!(s.darf_wieder_scharf(&leer, t0 + Duration::from_millis(200)));
    }

    /// Der uebliche Ablauf ohne Aufzeichnung: Zelle einlegen, Programm
    /// am Geraet starten, fertig werden lassen, Ergebnisse speichern.
    #[test]
    fn ohne_aufzeichnung_landet_die_ganze_kurve_beim_ergebnis() {
        let dir = temp_dir("ohne-aufzeichnung");
        let mut st = AppState::new(dir.clone());
        st.slots = vec![SlotState::new(0), SlotState::new(1)];
        st.slots[0].label = "GG".into();
        let state = Arc::new(Mutex::new(st));
        let mut writer = None;
        let t0 = Instant::now();
        let mut messe = |u: f64, i: f64, s: u32| {
            let mut m = metrics_t(u, i, s + 1);
            m.channel = 0;
            // Damit sich jeder Messwert vom vorigen unterscheidet.
            m.capacity_raw = s as i32;
            process_readings(
                &state,
                &mut writer,
                vec![(0, m, t0 + Duration::from_secs(u64::from(s)))],
                &[1.00, 0.90],
                true,
                false,
                1.0,
            );
        };
        for s in 0..=600 {
            messe(1.40 - f64::from(s) * 0.0008, -0.2, s);
        }
        for s in 601..=606 {
            messe(1.10, 0.0, s);
        }
        assert!(writer.is_none(), "es lief keine Aufzeichnung");

        let st = state.lock().unwrap();
        assert!(st.run.is_none());
        let results = st.slots[0].results.clone();
        assert_eq!(results.len(), 1);
        let bericht = RunReport {
            run_id: String::new(),
            note: String::new(),
            started: String::new(),
            device_model: String::new(),
            device_name: String::new(),
            app_version: String::new(),
            studio_version: String::new(),
            cutoff_v: 0.9,
            cutoffs: vec![1.00, 0.90],
            results,
        };
        crate::export::write_report(&dir, &bericht, false).unwrap();
        let name = crate::messreihe::dateiname(&bericht.results[0]).unwrap();
        assert!(name.starts_with("messreihe_GG_Schacht1_"), "{name}");
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(text.lines().count(), 1 + 61, "0 bis 600 s in Zehnerschritten");
        assert!(text.lines().nth(1).unwrap().starts_with("0.0;1.400;0.200;"));
        assert!(text.lines().last().unwrap().starts_with("600.0;0.920;0.200;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn die_messreihe_entsteht_auch_ohne_aufzeichnung() {
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.39, 0.2, 1), t0);
        for i in 0..=35u32 {
            s.integrate(
                &metrics_t(1.39, 0.2, i + 1),
                t0 + Duration::from_secs(u64::from(i)),
            );
        }
        assert!(s.finish("Test".into(), &[0.90], 0.0));
        let r = s.last_result().unwrap();
        let t: Vec<f64> = r.reihe.iter().map(|p| p.t_s).collect();
        assert_eq!(t, [0.0, 10.0, 20.0, 30.0, 35.0]);
        // Reihe und Ergebnis enden auf derselben Zahl.
        assert_eq!(r.reihe.last().unwrap().mah, r.mah);
        assert!(crate::messreihe::dateiname(r).is_some());

        // Der naechste Durchgang faengt leer an.
        s.begin(&metrics_t(1.39, 0.2, 1), t0 + Duration::from_secs(100));
        assert!(s.reihe.fertig().is_empty());
    }

    #[test]
    fn die_leerlaufspannung_ueberlebt_den_neuanfang() {
        // Genau der Ablauf bei eingeschalteter Startautomatik: Der
        // Schacht hat die Leerlaufspannung gesehen, dann setzt
        // start_run alle Schaechte zurueck, und im selben Durchlauf
        // faengt der Lauf an.
        let mut s = SlotState::new(0);
        s.last_idle_voltage = 1.52;
        s.reset();
        assert_eq!(
            s.last_idle_voltage, 1.52,
            "die Leerlaufspannung gehoert zur Zelle, nicht zum Lauf"
        );

        // Unter Last liegt die Zelle tiefer -- und genau dieser
        // Unterschied soll in der Datei stehen.
        s.begin(&metrics_t(1.39, 0.2, 0), Instant::now());
        assert_eq!(s.u_start_v, 1.52, "Startspannung ohne Last");
        assert_eq!(s.u_start_load_v, 1.39, "Startspannung unter Last");
        assert!(
            (s.u_start_v - s.u_start_load_v).abs() > 0.1,
            "vorher standen beide Spalten auf demselben Wert"
        );
    }

    #[test]
    fn ein_abschluss_sperrt_den_schacht_gegen_den_reststrom() {
        let mut s = SlotState::new(0);
        let t0 = Instant::now();
        s.begin(&metrics_t(1.5, -0.2, 0), t0);
        s.integrate(&metrics_t(1.5, -0.2, 0), t0);
        s.integrate(&metrics_t(0.9, -0.2, 3600), t0 + Duration::from_secs(3600));
        s.finish("Test".into(), &[0.90], 0.0);

        assert_eq!(s.phase, Phase::Done);
        // Genau das verhindert, dass der abklingende Reststrom des C4 EVO
        // als neuer Durchgang gilt und das Ergebnis ueberschreibt.
        assert!(!s.armed, "nach dem Abschluss muss der Schacht gesperrt sein");
        assert_eq!(s.results.len(), 1);
        assert!(s.results[0].mah > 199.0);
    }

    #[test]
    fn ein_zweiter_durchgang_loescht_den_ersten_nicht() {
        let mut s = SlotState::new(0);
        let t0 = Instant::now();

        s.begin(&metrics_t(1.5, -0.2, 0), t0);
        s.integrate(&metrics_t(1.5, -0.2, 0), t0);
        s.integrate(&metrics_t(0.9, -0.2, 3600), t0 + Duration::from_secs(3600));
        s.finish("Entladen beendet".into(), &[0.90], 0.0);

        // Das Geraet schaltet aufs Laden um: neuer Durchgang, alter bleibt.
        s.armed = true;
        let t1 = t0 + Duration::from_secs(3700);
        s.begin(&metrics_t(1.2, 0.5, 0), t1);
        s.integrate(&metrics_t(1.2, 0.5, 0), t1);
        s.integrate(&metrics_t(1.45, 0.5, 3600), t1 + Duration::from_secs(3600));
        s.finish("Laden beendet".into(), &[0.90], 0.0);

        assert_eq!(s.results.len(), 2);
        assert_eq!(s.results[0].finish_reason, "Entladen beendet");
        assert_eq!(s.results[1].finish_reason, "Laden beendet");
        // Der zweite Durchgang faengt bei null an, nicht beim alten Stand.
        assert!((s.results[1].mah - 500.0).abs() < 0.01, "{}", s.results[1].mah);
    }

    #[test]
    fn die_richtung_steht_im_ergebnis() {
        let t0 = Instant::now();

        let mut entladen = SlotState::new(0);
        entladen.begin(&metrics(1.5, -0.2), t0);
        entladen.integrate(&metrics(1.5, -0.2), t0);
        entladen.finish("Test".into(), &[0.90], 0.0);
        assert!(entladen.results[0].discharging);

        let mut laden = SlotState::new(1);
        laden.begin(&metrics(1.2, 0.5), t0);
        laden.integrate(&metrics(1.2, 0.5), t0);
        laden.finish("Test".into(), &[0.90], 0.0);
        assert!(!laden.results[0].discharging);
        // Eine steigende Kurve liefert keine Schwellenwerte.
        assert!(laden.results[0].cutoffs.is_empty());
    }

    #[test]
    fn zuruecksetzen_behaelt_das_kuerzel() {
        let mut s = SlotState::new(2);
        s.label = "GG".into();
        let t0 = Instant::now();
        s.begin(&metrics(1.5, -0.2), t0);
        s.integrate(&metrics(1.5, -0.2), t0);
        s.finish("Test".into(), &[0.90], 0.0);

        s.reset();
        assert_eq!(s.label, "GG");
        assert_eq!(s.slot, 2);
        assert!(s.results.is_empty());
        assert_eq!(s.phase, Phase::Idle);
        assert!(s.armed);
    }

    #[test]
    fn stromrichtung_entscheidet_ueber_laden_und_entladen() {
        assert!(metrics(1.5, -0.2).is_discharging());
        assert!(metrics(1.5, 0.5).is_charging());
        // Unterhalb der Schwelle gilt der Schacht als ruhend.
        assert!(!metrics(1.5, -0.01).is_active());
    }
}
