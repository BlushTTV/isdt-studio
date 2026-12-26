//! Datentypen und das Auswerten der Antwortpakete.
//!
//! # Zu den Modus-Nummern
//!
//! `isdttool` hat eine Modus-Tabelle, die vom ISDT C4 und A4 stammt. Der
//! C4 EVO benutzt **andere Nummern**. Am Geraet (FW 2.0.0.3) beobachtet:
//!
//! | ID | C4 EVO (gemessen)        | isdttool sagt   |
//! |----|--------------------------|-----------------|
//! | 0  | Leerlauf (bestaetigt)    | idling          |
//! | 2  | unklar, Zelle ruht       | reversed        |
//! | 6  | **entlaedt** (bestaetigt)| discharged      |
//! | 7  | unklar, nach Entladeende | storage         |
//!
//! ID 6 ist belegt durch fallende Spannung, konstanten Strom und
//! hochzaehlende Geraetezaehler -- waehrend isdttool sie als "fertig"
//! uebersetzt. Deshalb entscheidet in dieser App **nie die Modus-Nummer**
//! darueber, ob entladen wird, sondern immer der gemessene Stromfluss.
//!
//! Die Oberflaeche zeigt die Rohnummer und kennzeichnet, ob die Bedeutung
//! bestaetigt oder geraten ist.

use crate::lang::tr;
use serde::{Deserialize, Serialize};

/// Ab diesem Strom gilt ein Schacht als aktiv (20 mA).
pub const ACTIVE_CURRENT_A: f64 = 0.02;

/// Wie sicher die Bedeutung einer Modus-Nummer ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Confidence {
    /// Am C4 EVO selbst nachgewiesen.
    Measured,
    /// Aus der isdttool-Tabelle uebernommen, hier nicht geprueft.
    Guessed,
    /// Nicht in der Tabelle.
    Unknown,
}

/// Beschreibung einer Modus-Nummer.
pub fn describe_mode(id: u8) -> (&'static str, Confidence) {
    match id {
        0 => (tr("Leerlauf", "idle"), Confidence::Measured),
        // Die vier folgenden Nummern sind am Geraet nachgemessen. Sie
        // liegen durchweg um eins ueber isdttools Tabelle, die vom C4 und
        // A4 stammt: was dort 3, 4, 5, 6 heisst (laedt, geladen,
        // entlaedt, entladen), meldet der C4 EVO als 4, 5, 6, 7.
        //
        // Beobachtet am 16.12.2026: Schacht 4 meldete die 4, waehrend er
        // mit +1,02 A lud, und die 5 bei 0 A und 100 % direkt danach;
        // Schacht 3 die 6 beim Entladen mit -0,19 A, Schacht 1 die 7,
        // als das Entladen zu Ende war.
        //
        // Wer isdttools Benennung uebernimmt, liest deshalb einen
        // laufenden Durchgang als abgeschlossen -- genau andersherum.
        4 => (tr("lädt", "charging"), Confidence::Measured),
        5 => (tr("geladen (fertig)", "charged (done)"), Confidence::Measured),
        6 => (tr("entlädt", "discharging"), Confidence::Measured),
        7 => (tr("entladen (fertig)", "discharged (done)"), Confidence::Measured),
        1 => (tr("wartet", "waiting"), Confidence::Guessed),
        2 => (tr("Zelle ruht", "cell resting"), Confidence::Guessed),
        3 => (tr("bereitet vor", "preparing"), Confidence::Guessed),
        8 => (tr("Lagerung fertig", "storage done"), Confidence::Guessed),
        9 => (tr("Zyklus", "cycle"), Confidence::Guessed),
        10 => (tr("Zyklus fertig", "cycle done"), Confidence::Guessed),
        11 => (tr("Analyse", "analysis"), Confidence::Guessed),
        12 => (tr("Analyse fertig", "analysis done"), Confidence::Guessed),
        _ => (tr("unbekannt", "unknown"), Confidence::Unknown),
    }
}

/// Beschreibung einer Chemie-Nummer.
///
/// Der C4 EVO meldet auch die Nummer 4, die in isdttools Tabelle fehlt.
pub fn describe_chemistry(id: u8) -> (&'static str, Confidence) {
    match id {
        0 => (tr("automatisch", "automatic"), Confidence::Guessed),
        1 => ("LiHv", Confidence::Guessed),
        2 => ("Li-Ion", Confidence::Guessed),
        3 => ("LiFePO4", Confidence::Guessed),
        4 => (tr("Typ 4", "Type 4"), Confidence::Unknown),
        5 => ("NiZn", Confidence::Guessed),
        6 => (tr("NiMH (überladen)", "NiMH (overcharged)"), Confidence::Guessed),
        7 => ("Eneloop", Confidence::Guessed),
        8 => ("NiCd", Confidence::Guessed),
        9 => ("NiMH", Confidence::Guessed),
        _ => (tr("unbekannt", "unknown"), Confidence::Unknown),
    }
}

/// Beschreibung einer Baugroessen-Nummer.
pub fn describe_size(id: u8) -> (&'static str, Confidence) {
    match id {
        0 => ("AAA", Confidence::Guessed),
        1 => ("AA", Confidence::Guessed),
        2 => ("18650", Confidence::Guessed),
        3 => ("26650", Confidence::Guessed),
        4 => (tr("leer", "empty"), Confidence::Guessed),
        _ => (tr("unbekannt", "unknown"), Confidence::Unknown),
    }
}

/// Alle Messwerte eines Schachts zu einem Zeitpunkt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metrics {
    pub channel: u8,
    pub mode_id: u8,
    pub chemistry_id: u8,
    pub size_id: u8,
    /// Zelltemperatur in Grad Celsius.
    pub temperature_c: u8,
    /// Geraeteinnentemperatur in Grad Celsius.
    pub internal_temperature_c: u8,
    pub progress_pct: u8,
    /// Spannung in Volt.
    pub voltage_v: f64,
    /// Strom in Ampere, mit Vorzeichen wie vom Geraet gemeldet.
    pub current_a: f64,
    /// Innenwiderstand in Milliohm oder Ohm -- Einheit unbestaetigt.
    pub resistance_mohm: u16,
    /// Leistung, Rohwert.
    pub power_raw: i16,
    /// Energie in mWh (am Geraet gegengerechnet), ganzzahlig.
    pub energy_mwh: i16,
    /// Kapazitaet in mAh, oder Spitzenspannung -- je nach Modus.
    pub capacity_raw: i32,
    /// Laufzeit des Geraetezaehlers in Sekunden.
    pub device_time_s: u32,
}

impl Metrics {
    /// Strombetrag in Ampere.
    pub fn current_abs_a(&self) -> f64 {
        self.current_a.abs()
    }

    /// Ob messbar Strom fliesst.
    ///
    /// Das und nicht die Modus-Nummer entscheidet, ob aufsummiert wird.
    pub fn is_active(&self) -> bool {
        self.current_abs_a() >= ACTIVE_CURRENT_A
    }

    /// Ob entladen wird.
    ///
    /// Am C4 EVO gemessen: der Entladestrom wird **negativ** gemeldet
    /// (z. B. -0,495 A). Das Vorzeichen trennt Laden und Entladen
    /// zuverlaessig, waehrend die Modus-Nummern vom Modell abhaengen.
    pub fn is_discharging(&self) -> bool {
        self.current_a <= -ACTIVE_CURRENT_A
    }

    /// Ob geladen wird (positiver Strom).
    pub fn is_charging(&self) -> bool {
        self.current_a >= ACTIVE_CURRENT_A
    }

    /// Ob der Schacht ueberhaupt existiert.
    ///
    /// Der C4 EVO antwortet auch auf Schaechte, die es nicht gibt -- dann
    /// aber mit Unsinn: Innentemperatur 0 und unplausible Zaehler. Ein
    /// echter Schacht meldet immer die Geraeteinnentemperatur.
    pub fn looks_real(&self) -> bool {
        self.internal_temperature_c > 0 && self.internal_temperature_c < 100
    }

    /// Ob plausibel eine Zelle im Schacht steckt.
    pub fn has_cell(&self) -> bool {
        self.voltage_v > 0.05 || self.is_active()
    }

    pub fn mode_text(&self) -> (&'static str, Confidence) {
        describe_mode(self.mode_id)
    }

    pub fn chemistry_text(&self) -> (&'static str, Confidence) {
        describe_chemistry(self.chemistry_id)
    }

    pub fn size_text(&self) -> (&'static str, Confidence) {
        describe_size(self.size_id)
    }

    /// Kennung des Messwerts, um Aenderungen zu erkennen.
    ///
    /// Das Geraet aktualisiert nur etwa einmal pro Sekunde. Wer oefter
    /// fragt, bekommt denselben Wert erneut. Diese Kennung sagt, ob
    /// wirklich ein neuer Messwert vorliegt.
    pub fn signature(&self) -> (u8, i32, i32, u32, i32) {
        (
            self.mode_id,
            (self.voltage_v * 1000.0).round() as i32,
            (self.current_a * 1000.0).round() as i32,
            self.device_time_s,
            self.capacity_raw,
        )
    }

    /// Momentanleistung aus Spannung und Strom, in Milliwatt.
    pub fn power_mw(&self) -> f64 {
        self.voltage_v * self.current_abs_a() * 1000.0
    }
}

/// Zerlegt die Antwort auf den Messwert-Befehl (0xDF).
///
/// Gibt `None` zurueck, wenn der Schacht nicht existiert (Antwort mit nur
/// einem Byte) oder das Paket die falsche Laenge hat.
pub fn parse_metrics(payload: &[u8]) -> Option<Metrics> {
    if payload.first() != Some(&0xDF) {
        return None;
    }
    // Ein-Byte-Antwort: diesen Schacht gibt es nicht.
    if payload.len() == 1 {
        return None;
    }
    if payload.len() != 0x1A {
        return None;
    }

    let b = payload;
    let i16le = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
    let u16le = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);

    Some(Metrics {
        channel: b[1],
        mode_id: b[2],
        chemistry_id: b[3],
        size_id: b[4],
        temperature_c: b[5],
        internal_temperature_c: b[6],
        progress_pct: b[7],
        voltage_v: f64::from(i16le(8)) / 1000.0,
        current_a: f64::from(i16le(10)) / 1000.0,
        resistance_mohm: u16le(12),
        power_raw: i16le(14),
        energy_mwh: i16le(16),
        capacity_raw: i32::from_le_bytes([b[18], b[19], b[20], b[21]]),
        device_time_s: u32::from_le_bytes([b[22], b[23], b[24], b[25]]),
    })
}

/// Angaben zum Geraet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// Frei vergebener Name, aenderbar. isdttool zeigt ihn nicht an.
    pub name: String,
    /// Feste Modellbezeichnung, z. B. "C4EVO".
    pub model: String,
    pub hardware_version: String,
    pub bootloader_version: String,
    pub app_version: String,
}

/// Zerlegt die Antwort auf die Versionsabfrage (0xE1).
pub fn parse_device_info(payload: &[u8]) -> Option<DeviceInfo> {
    if payload.first() != Some(&0xE1) {
        return None;
    }
    if !matches!(payload.len(), 29 | 31 | 39) {
        return None;
    }

    let ascii = |r: std::ops::Range<usize>| -> String {
        payload
            .get(r)
            .map(|s| {
                // `c as char` waere Latin-1: aus den zwei Bytes eines
                // "ü" wuerden zwei Zeichen. Geschrieben wird der Name
                // aber als UTF-8 (protocol::cmd_rename), also muss er
                // auch so gelesen werden -- sonst steht nach einmal
                // Umbenennen dauerhaft "GrÃ¼ÃŸe" auf dem Geraet und in
                // jeder kuenftigen ergebnisse.json.
                let roh: Vec<u8> = s.iter().copied().take_while(|&c| c != 0).collect();
                String::from_utf8_lossy(&roh).trim().to_string()
            })
            .unwrap_or_default()
    };
    let version = |o: usize| -> String {
        format!(
            "{}.{}.{}.{}",
            payload[o],
            payload[o + 1],
            payload[o + 2],
            payload[o + 3]
        )
    };

    Some(DeviceInfo {
        name: ascii(1..9),
        model: ascii(21..31),
        hardware_version: version(9),
        bootloader_version: version(13),
        app_version: version(17),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die vier am Geraet nachgemessenen Modusnummern.
    ///
    /// Sie sind der Grund, warum das Programm die Richtung am Strom
    /// ablaest und nicht an der Nummer: isdttools Tabelle liegt hier um
    /// eins daneben, und wer ihr folgt, haelt einen laufenden Durchgang
    /// fuer beendet.
    #[test]
    fn die_gemessenen_modusnummern_stehen_fest() {
        for (id, text) in [
            (4u8, "lädt"),
            (5, "geladen (fertig)"),
            (6, "entlädt"),
            (7, "entladen (fertig)"),
        ] {
            let (t, c) = describe_mode(id);
            assert_eq!(t, text, "Modus {id}");
            assert_eq!(c, Confidence::Measured, "Modus {id} ist nachgemessen");
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Echte Nutzdaten vom C4 EVO, Schacht 0.
    const PAYLOAD_CH0: &str = "df000204001c1c00f9040000750100005200300000000e010000";
    /// Echte Nutzdaten vom C4 EVO, Schacht 3.
    const PAYLOAD_CH3: &str = "df030004001c1c00a60100002f0200001300150000002f020000";
    /// Echte Nutzdaten der Versionsabfrage.
    const PAYLOAD_VERSION: &str =
        "e1433445564f000000010000040101000102000003433445564f0000000000";

    #[test]
    fn liest_schacht_0_aus_echtem_mitschnitt() {
        let m = parse_metrics(&hex(PAYLOAD_CH0)).expect("sollte zerlegbar sein");
        assert_eq!(m.channel, 0);
        assert_eq!(m.mode_id, 2);
        assert_eq!(m.chemistry_id, 4, "C4 EVO nutzt Chemie 4, die isdttool fehlt");
        assert_eq!(m.temperature_c, 28);
        assert_eq!(m.internal_temperature_c, 28);
        assert!((m.voltage_v - 1.273).abs() < 1e-9, "U war {}", m.voltage_v);
        assert_eq!(m.current_a, 0.0);
        assert_eq!(m.resistance_mohm, 373);
        assert_eq!(m.energy_mwh, 82);
        assert_eq!(m.capacity_raw, 48);
        assert_eq!(m.device_time_s, 270);
    }

    #[test]
    fn liest_schacht_3_aus_echtem_mitschnitt() {
        let m = parse_metrics(&hex(PAYLOAD_CH3)).expect("sollte zerlegbar sein");
        assert_eq!(m.channel, 3);
        assert_eq!(m.mode_id, 0);
        assert!((m.voltage_v - 0.422).abs() < 1e-9, "U war {}", m.voltage_v);
        assert_eq!(m.capacity_raw, 21);
        assert_eq!(m.device_time_s, 559);
    }

    #[test]
    fn liest_die_geraeteangaben() {
        let info = parse_device_info(&hex(PAYLOAD_VERSION)).expect("sollte zerlegbar sein");
        assert_eq!(info.model, "C4EVO");
        assert_eq!(info.name, "C4EVO", "Name ist ab Werk gleich dem Modell");
        assert_eq!(info.hardware_version, "1.0.0.4");
        assert_eq!(info.bootloader_version, "1.1.0.1");
        assert_eq!(info.app_version, "2.0.0.3");
    }

    #[test]
    fn weist_falsche_pakete_ab() {
        assert!(parse_metrics(&[]).is_none());
        assert!(parse_metrics(&[0xDF]).is_none(), "Schacht existiert nicht");
        assert!(parse_metrics(&[0xDF, 0x00]).is_none(), "falsche Laenge");
        assert!(parse_metrics(&hex(PAYLOAD_VERSION)).is_none(), "falscher Typ");
        assert!(parse_device_info(&hex(PAYLOAD_CH0)).is_none(), "falscher Typ");
    }

    #[test]
    fn aktiv_haengt_am_strom_nicht_am_modus() {
        let mut m = parse_metrics(&hex(PAYLOAD_CH0)).unwrap();
        m.mode_id = 6; // Modus "entlaedt" laut C4 EVO
        m.current_a = 0.0;
        assert!(!m.is_active(), "ohne Strom nicht aktiv, egal welcher Modus");

        m.mode_id = 0; // Modus "Leerlauf"
        m.current_a = -0.19;
        assert!(m.is_active(), "mit Strom aktiv, egal welcher Modus");
        assert!((m.current_abs_a() - 0.19).abs() < 1e-9);
    }

    #[test]
    fn vorzeichen_trennt_laden_und_entladen() {
        let mut m = parse_metrics(&hex(PAYLOAD_CH0)).unwrap();
        m.current_a = -0.495; // so meldet der C4 EVO eine Entladung
        assert!(m.is_discharging() && !m.is_charging());
        m.current_a = 0.495;
        assert!(m.is_charging() && !m.is_discharging());
        m.current_a = 0.001;
        assert!(!m.is_charging() && !m.is_discharging() && !m.is_active());
    }

    #[test]
    fn erkennt_nicht_vorhandene_schaechte() {
        let mut m = parse_metrics(&hex(PAYLOAD_CH0)).unwrap();
        assert!(m.looks_real(), "Schacht 0 ist echt");
        m.internal_temperature_c = 0;
        assert!(!m.looks_real(), "Innentemperatur 0 heisst: gibt es nicht");
    }

    #[test]
    fn modus_6_ist_als_gemessen_markiert() {
        assert_eq!(describe_mode(6), ("entlädt", Confidence::Measured));
        assert_eq!(describe_mode(0).1, Confidence::Measured);
        assert_eq!(describe_mode(200).1, Confidence::Unknown);
        assert_eq!(describe_chemistry(4).1, Confidence::Unknown);
    }
}
