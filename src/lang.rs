//! Deutsch und Englisch.
//!
//! Beide Fassungen stehen an der Stelle im Code, an der der Text
//! gebraucht wird, nicht in einer getrennten Tabelle: so laesst sich
//! keine aendern, ohne die andere zu sehen, und bei Texten mit
//! Platzhaltern prueft der Compiler beide.
//!
//! **Nicht uebersetzt** werden Dateinamen und Spaltenkoepfe. Ein Lauf
//! muss lesbar bleiben, egal in welcher Sprache er aufgezeichnet wurde.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

/// Wie `format!`, mit einer Vorlage je Sprache.
macro_rules! tf {
    ($de:literal, $en:literal $(, $($a:tt)*)?) => {
        if $crate::lang::englisch() {
            format!($en $(, $($a)*)?)
        } else {
            format!($de $(, $($a)*)?)
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sprache {
    /// Vorgabe, damit sich fuer vorhandene Einstellungen nichts aendert.
    #[default]
    De,
    En,
}

/// Global, wie das Farbthema: auch der Messthread schreibt Texte.
static ENGLISCH: AtomicBool = AtomicBool::new(false);

pub fn setzen(s: Sprache) {
    ENGLISCH.store(s == Sprache::En, Ordering::Relaxed);
}

pub fn englisch() -> bool {
    ENGLISCH.load(Ordering::Relaxed)
}

/// Ein fester Text in der eingestellten Sprache.
pub fn tr(de: &'static str, en: &'static str) -> &'static str {
    if englisch() { en } else { de }
}

/// Ein fester Text, der auch in Dateien landet und deshalb beim
/// Anzeigen wiedererkannt werden muss.
pub struct Fest(&'static str, &'static str);

impl Fest {
    pub fn text(&self) -> &'static str {
        tr(self.0, self.1)
    }
}

pub const LIEF_AUS: Fest = Fest(
    "Aufzeichnung lief automatisch aus",
    "Recording ended automatically",
);
pub const VON_HAND: Fest = Fest("Aufzeichnung von Hand beendet", "Recording stopped by hand");
pub const INTERPOLIERT: Fest = Fest(
    "Gemessen. Schwellendurchgang zwischen zwei Messpunkten interpoliert.",
    "Measured. Threshold crossing interpolated between two samples.",
);
pub const ENDE_DARUNTER: Fest = Fest(
    "Gemessen. Lauf endete auf oder unter dieser Schwelle.",
    "Measured. The run ended at or below this threshold.",
);

/// Zeigt einen gespeicherten Text in der eingestellten Sprache.
///
/// Endgrund und Begruendungen stehen in `ergebnisse.json` in der
/// Sprache, die beim Messen eingestellt war. Ohne das hier staende nach
/// dem Umschalten in jeder alten Zeile noch die andere. Was nicht
/// erkannt wird, bleibt, wie es ist.
pub fn gespeichert(text: &str) -> String {
    for f in [LIEF_AUS, VON_HAND, INTERPOLIERT, ENDE_DARUNTER] {
        if text == f.0 || text == f.1 {
            return f.text().into();
        }
    }
    let nach = |vorn: [&str; 2]| vorn.iter().find_map(|v| text.strip_prefix(v));
    if let Some(id) = nach(["Gerät beendete den Durchgang (Modus ", "Device ended the pass (mode "])
        .and_then(|rest| rest.split(':').next()?.parse::<u8>().ok())
    {
        return modus_ende(id);
    }
    match text {
        "Gerät schaltete auf Entladen um" | "Device switched to discharging" => {
            return tr(
                "Gerät schaltete auf Entladen um",
                "Device switched to discharging",
            )
            .into();
        }
        "Gerät schaltete auf Laden um" | "Device switched to charging" => {
            return tr("Gerät schaltete auf Laden um", "Device switched to charging").into();
        }
        _ => {}
    }
    if nach(["Geschätzt. Der Lauf endete bei ", "Estimated. The run ended at "]).is_some() {
        let zahl = |t: &str| t.split(' ').next().and_then(|n| n.parse::<f64>().ok());
        let ende = nach(["Geschätzt. Der Lauf endete bei ", "Estimated. The run ended at "])
            .and_then(zahl);
        let steigung = text.split_once('(').and_then(|(_, r)| zahl(r));
        if let (Some(e), Some(s)) = (ende, steigung) {
            return crate::analysis::geschaetzt_text(e, s);
        }
    }
    text.into()
}

/// Endgrund, wenn das Geraet selbst umgeschaltet hat.
pub fn modus_ende(id: u8) -> String {
    tf!(
        "Gerät beendete den Durchgang (Modus {}: {})",
        "Device ended the pass (mode {}: {})",
        id,
        crate::model::describe_mode(id).0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Der Schalter ist global und die Tests laufen nebeneinander,
    /// deshalb bleibt er hier auf Deutsch. Geprueft wird, dass die
    /// englischen Fassungen erkannt und die deutschen unveraendert
    /// durchgereicht werden.
    #[test]
    fn gespeicherte_texte_werden_in_beiden_sprachen_erkannt() {
        for (en, de) in [
            ("Recording stopped by hand", "Aufzeichnung von Hand beendet"),
            ("Device switched to charging", "Gerät schaltete auf Laden um"),
            (
                "Device ended the pass (mode 7: discharged (done))",
                "Gerät beendete den Durchgang (Modus 7: entladen (fertig))",
            ),
            (
                "Estimated. The run ended at 0.903 V, above this threshold — there are no \
                 samples for it. Extrapolated from the slope at the end of the curve \
                 (92.6 mV per 100 mAh). Real cells drop off more steeply at the end, so \
                 the true value is probably somewhat lower.",
                &crate::analysis::geschaetzt_text(0.903, 92.6),
            ),
        ] {
            assert_eq!(gespeichert(en), de);
            assert_eq!(gespeichert(de), de);
        }
        assert!(crate::analysis::geschaetzt_text(0.903, 92.6).starts_with("Geschätzt."));
        assert_eq!(gespeichert("etwas Fremdes (Modus"), "etwas Fremdes (Modus");
    }
}
