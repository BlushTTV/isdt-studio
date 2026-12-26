//! Auswertung einer Entladekurve fuer beliebige Endspannungen.
//!
//! Grundlage ist immer die eigene Integration ueber die Messpunkte
//! (Trapezregel), nicht die Zaehler des Geraets.
//!
//! Zur Einordnung der Ergebnisse:
//!
//! * Liegt die gewuenschte Endspannung **innerhalb** der gemessenen Kurve
//!   (z. B. 1,00 V bei einem Lauf bis 0,90 V), ist das Ergebnis eine exakte
//!   Teilmenge der Messdaten. Der Durchgang durch die Schwelle wird linear
//!   zwischen den Nachbarpunkten interpoliert. -> `extrapolated == false`
//!
//! * Liegt sie **darunter** (z. B. 0,80 V, wenn bei 0,90 V Schluss war),
//!   gibt es dafuer keine Messdaten. Der Wert wird aus der Steigung des
//!   Kurvenendes hochgerechnet. -> `extrapolated == true`
//!
//! Die Hochrechnung nimmt die Steigung dU/dmAh des letzten Kurvenstuecks
//! als konstant an. Weil echte Zellen am Ende staerker einbrechen,
//! unterschaetzt das Verfahren eher, als dass es uebertreibt.
//!
//! Alle Spannungen sind Spannungen **unter Last**, so wie das Geraet misst.

use crate::lang::{ENDE_DARUNTER, INTERPOLIERT};
use serde::{Deserialize, Serialize};

/// Ein Messpunkt einer Entladung.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    /// Sekunden seit Beginn des Laufs.
    pub t_s: f64,
    /// Spannung unter Last, in Volt.
    pub u_v: f64,
    /// Strombetrag in Ampere.
    pub i_a: f64,
}

/// Ergebnis fuer eine bestimmte Endspannung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutoffResult {
    pub cutoff_v: f64,
    pub mah: f64,
    pub mwh: f64,
    pub runtime_s: f64,
    /// `true`, wenn der Wert hochgerechnet und nicht gemessen ist.
    pub extrapolated: bool,
    /// Klartext, wie das Ergebnis zustande kam.
    pub note: String,
}

/// Ladung (mAh) und Energie (mWh) zwischen zwei Messpunkten.
fn trapezoid(a: &Sample, b: &Sample) -> (f64, f64) {
    let dt_h = (b.t_s - a.t_s) / 3600.0;
    if dt_h <= 0.0 {
        return (0.0, 0.0);
    }
    let i_avg_ma = (a.i_a + b.i_a) / 2.0 * 1000.0;
    let p_avg_mw = (a.u_v * a.i_a + b.u_v * b.i_a) / 2.0 * 1000.0;
    (i_avg_ma * dt_h, p_avg_mw * dt_h)
}

/// Punkt auf der Verbindungsgeraden a-b bei der Spannung `u_target`.
fn interpolate(a: &Sample, b: &Sample, u_target: f64) -> Sample {
    let du = a.u_v - b.u_v;
    if du.abs() < 1e-9 {
        return *b;
    }
    let f = ((a.u_v - u_target) / du).clamp(0.0, 1.0);
    Sample {
        t_s: a.t_s + f * (b.t_s - a.t_s),
        u_v: u_target,
        i_a: a.i_a + f * (b.i_a - a.i_a),
    }
}

/// Steigung dU/dmAh am Kurvenende, per linearer Regression.
///
/// Nutzt die letzten 10 % der gelieferten Kapazitaet, mindestens 4 Punkte.
/// `None`, wenn die Kurve dort nicht faellt -- dann waere jede
/// Hochrechnung unsinnig.
fn tail_slope(samples: &[Sample], cum_mah: &[f64]) -> Option<f64> {
    let n = samples.len();
    if n < 4 || cum_mah.len() < n {
        return None;
    }
    let total = *cum_mah.last()?;
    if total <= 0.0 {
        return None;
    }

    let mut start = n.saturating_sub(4);
    for (i, &c) in cum_mah.iter().enumerate().take(n) {
        if c >= total * 0.90 {
            start = i.min(n.saturating_sub(4));
            break;
        }
    }

    let xs = &cum_mah[start..n];
    let ys: Vec<f64> = samples[start..n].iter().map(|s| s.u_v).collect();
    let m = xs.len();
    if m < 2 {
        return None;
    }

    let mean_x = xs.iter().sum::<f64>() / m as f64;
    let mean_y = ys.iter().sum::<f64>() / m as f64;
    let num: f64 = xs
        .iter()
        .zip(&ys)
        .map(|(x, y)| (x - mean_x) * (y - mean_y))
        .sum();
    let den: f64 = xs.iter().map(|x| (x - mean_x).powi(2)).sum();
    if den <= 1e-12 {
        return None;
    }

    let slope = num / den; // Volt je mAh, muss negativ sein
    if slope >= -1e-9 {
        return None;
    }

    // Die Steigung taugt nur, wenn im Fenster ueberhaupt ein Abfall
    // liegt. Das Geraet loest 1 mV auf; endet der Lauf mitten im
    // Plateau, besteht das Fenster fast nur aus Quantisierungsrauschen,
    // und aus einer zufaellig flachen Gerade wird eine Hochrechnung
    // ueber Tausende mAh.
    const MIN_SPANNE_V: f64 = 0.005;
    let hoch = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let tief = ys.iter().cloned().fold(f64::INFINITY, f64::min);
    if hoch - tief < MIN_SPANNE_V {
        return None;
    }

    Some(slope)
}

/// Wertet eine Entladekurve fuer eine Endspannung aus.
///
/// `None`, wenn die Daten dafuer nicht reichen -- lieber kein Ergebnis als
/// ein geratenes.
pub fn evaluate(samples: &[Sample], cutoff_v: f64) -> Option<CutoffResult> {
    let pts: Vec<Sample> = samples.iter().copied().filter(|s| s.i_a > 0.0).collect();
    if pts.len() < 2 {
        return None;
    }

    // Eine rueckwaerts laufende Zeitachse sind zwei Laeufe, die
    // jemand aneinandergehaengt hat -- keine Kurve, die sich auswerten
    // liesse. Ohne diese Pruefung kam dabei eine *negative* Laufzeit
    // heraus, ausgewiesen als "Gemessen": der Schwellendurchgang lag
    // dann vor dem Anfang. `trapezoid` faengt dt <= 0 ab, die Ladung
    // blieb also richtig, die Zeit nicht.
    //
    // Gleiche Zeitstempel sind erlaubt und kommen vor: eine Luecke, in
    // der das Geraet stromlos war, zaehlt keine Zeit, der naechste
    // Messpunkt liegt also auf demselben Augenblick.
    if pts.windows(2).any(|w| w[1].t_s < w[0].t_s) {
        return None;
    }

    // Lag die Zelle schon beim ersten Messpunkt auf oder unter der
    // Schwelle, gibt es nichts "bis zu dieser Schwelle" zu messen.
    //
    // Ohne diese Pruefung faellt der Lauf unten in den Zweig
    // "endete auf oder unter dieser Schwelle" und bekommt die
    // **ganze** Ladung zugeschrieben, als "Gemessen" gekennzeichnet.
    // An einer echten Aufzeichnung: eine Zelle, die unter Last mit
    // 1,178 V startet, lieferte fuer 1,20 V 50,7 mAh und fuer 1,10 V
    // 1,5 mAh -- die hoehere Schwelle also das Vierunddreissigfache
    // der niedrigeren. Das trifft schon die Voreinstellung 1,00 V,
    // sobald eine halb leere Zelle unter Last darunter anfaengt; bei
    // 641 mOhm und 0,2 A fallen allein am Innenwiderstand 0,13 V ab.
    // Lieber keine Spalte als eine falsche: eine leere sieht man.
    if pts[0].u_v <= cutoff_v {
        return None;
    }

    let mut mah = 0.0;
    let mut mwh = 0.0;
    let mut cum_mah = vec![0.0];
    let t_start = pts[0].t_s;

    for w in pts.windows(2) {
        let (a, b) = (&w[0], &w[1]);

        if b.u_v <= cutoff_v && cutoff_v < a.u_v {
            let crossing = interpolate(a, b, cutoff_v);
            let (d_mah, d_mwh) = trapezoid(a, &crossing);
            mah += d_mah;
            mwh += d_mwh;
            return Some(CutoffResult {
                cutoff_v,
                mah,
                mwh,
                runtime_s: crossing.t_s - t_start,
                extrapolated: false,
                note: INTERPOLIERT.text().into(),
            });
        }

        let (d_mah, d_mwh) = trapezoid(a, b);
        mah += d_mah;
        mwh += d_mwh;
        cum_mah.push(mah);
    }

    let last = *pts.last()?;

    if last.u_v <= cutoff_v {
        return Some(CutoffResult {
            cutoff_v,
            mah,
            mwh,
            runtime_s: last.t_s - t_start,
            extrapolated: false,
            note: ENDE_DARUNTER.text().into(),
        });
    }

    // Schwelle liegt unterhalb des Messbereichs -> hochrechnen.
    let slope = tail_slope(&pts, &cum_mah)?;
    let extra_mah = (last.u_v - cutoff_v) / slope.abs();

    // Eine Hochrechnung, die das Gemessene um ein Vielfaches
    // uebersteigt, ist keine Schaetzung mehr. An einem echten Lauf
    // dieses Projekts, nach 14 Messpunkten im Plateau von Hand
    // beendet, kamen aus 56 gemessenen mAh 1205 heraus -- und die
    // Zahl wandert als "geschaetzt" in Tabelle, CSV und Mittelwert.
    // Lieber keine Angabe als eine, die um das Zwanzigfache daneben
    // liegt: eine fehlende Spalte sieht man, eine falsche nicht.
    const MAX_ANTEIL: f64 = 0.25;
    if extra_mah > mah * MAX_ANTEIL {
        return None;
    }
    let u_avg = (last.u_v + cutoff_v) / 2.0;
    let extra_mwh = extra_mah * u_avg;
    let extra_s = if last.i_a > 0.0 {
        extra_mah / (last.i_a * 1000.0) * 3600.0
    } else {
        0.0
    };

    Some(CutoffResult {
        cutoff_v,
        mah: mah + extra_mah,
        mwh: mwh + extra_mwh,
        runtime_s: (last.t_s - t_start) + extra_s,
        extrapolated: true,
        note: geschaetzt_text(last.u_v, slope.abs() * 1000.0 * 100.0),
    })
}

/// Die Begruendung zu einem hochgerechneten Wert.
pub fn geschaetzt_text(ende_v: f64, mv_je_100_mah: f64) -> String {
    tf!(
        "Geschätzt. Der Lauf endete bei {:.3} V, also oberhalb dieser Schwelle — \
         es gibt dafür keine Messdaten. Hochgerechnet aus der Steigung des \
         Kurvenendes ({:.1} mV je 100 mAh). Echte Zellen brechen am Ende stärker \
         ein, der wahre Wert dürfte also eher etwas darunter liegen.",
        "Estimated. The run ended at {:.3} V, above this threshold — there are no \
         samples for it. Extrapolated from the slope at the end of the curve \
         ({:.1} mV per 100 mAh). Real cells drop off more steeply at the end, so \
         the true value is probably somewhat lower.",
        ende_v,
        mv_je_100_mah
    )
}

/// Wertet eine Kurve fuer mehrere Endspannungen aus.
pub fn evaluate_all(samples: &[Sample], cutoffs: &[f64]) -> Vec<CutoffResult> {
    cutoffs
        .iter()
        .filter_map(|&c| evaluate(samples, c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beim Laden steigt die Spannung. Eine Endspannung auszuwerten
    /// ergaebe dabei keinen Sinn, und geraten wird hier nichts.
    #[test]
    fn eine_ladekurve_liefert_keine_schwellenwerte() {
        let mut pts = Vec::new();
        let (mut t, mut u) = (0.0f64, 1.20f64);
        while u < 1.45 {
            pts.push(Sample { t_s: t, u_v: u, i_a: 0.5 });
            u += 0.005;
            t += 10.0;
        }
        assert!(pts.len() > 10);

        // Alle Schwellen liegen unter der ganzen Kurve.
        for c in [1.00, 0.90, 0.80] {
            assert!(
                evaluate(&pts, c).is_none(),
                "fuer {c} V darf es kein Ergebnis geben"
            );
        }
        assert!(evaluate_all(&pts, &[1.00, 0.90, 0.80]).is_empty());
    }

    const I: f64 = 0.2;

    fn flat(u: f64, secs: usize) -> Vec<Sample> {
        (0..=secs)
            .step_by(2)
            .map(|t| Sample {
                t_s: t as f64,
                u_v: u,
                i_a: I,
            })
            .collect()
    }

    /// Linear fallende Spannung bei konstantem Strom.
    ///
    /// Der letzte Punkt liegt genau auf `u_end`, so wie ein echter Lauf
    /// an der Endspannung aufhoert. Ohne diesen Abschluss bliebe die
    /// Kurve knapp darueber stehen, und `evaluate` muesste fuer `u_end`
    /// hochrechnen statt zu messen -- zu Recht.
    fn ramp(u0: f64, u_end: f64, total_mah: f64) -> Vec<Sample> {
        let mut out = Vec::new();
        let (mut t, mut mah) = (0.0f64, 0.0f64);
        while mah < total_mah {
            let frac = mah / total_mah;
            out.push(Sample {
                t_s: t,
                u_v: u0 + (u_end - u0) * frac,
                i_a: I,
            });
            mah += I * 1000.0 * 2.0 / 3600.0;
            t += 2.0;
        }
        // Abschlusspunkt exakt auf der Endspannung.
        let t_end = total_mah / (I * 1000.0) * 3600.0;
        out.push(Sample {
            t_s: t_end,
            u_v: u_end,
            i_a: I,
        });
        out
    }

    #[test]
    fn integriert_konstante_spannung_exakt() {
        // 1 h bei 0,2 A = 200 mAh; bei 1,2 V sind das 240 mWh.
        //
        // Die Schwelle liegt knapp unter der Spannung, und am Ende
        // steht ein Messpunkt, der sie genau trifft. Frueher stand
        // hier die Schwelle 1,20 V auf einer Kurve, die durchgehend
        // auf 1,20 V lag -- und der Lauf bekam die ganze Ladung
        // zugeschrieben. Genau diese Rechnung ist der Fehler, den
        // `eine_schwelle_oberhalb_der_startspannung_liefert_nichts`
        // beschreibt: "bis 1,20 V" meint die Ladung, die floss,
        // *waehrend* die Spannung darueber lag. Lag sie nie darueber,
        // ist die Antwort keine Zahl. Die Rechenprobe selbst bleibt
        // dieselbe: der Schlusspunkt kostet keine Zeit.
        let mut pts = flat(1.2, 3600);
        let ende = *pts.last().unwrap();
        pts.push(Sample {
            t_s: ende.t_s,
            u_v: 1.19,
            i_a: ende.i_a,
        });
        let r = evaluate(&pts, 1.19).expect("sollte auswertbar sein");
        assert!((r.mah - 200.0).abs() < 0.5, "mAh war {}", r.mah);
        assert!((r.mwh - 240.0).abs() < 0.6, "mWh war {}", r.mwh);
        assert!(!r.extrapolated);
    }

    #[test]
    fn eine_schwelle_oberhalb_der_startspannung_liefert_nichts() {
        // Echter Fall: eine halb leere Zelle faengt unter Last bei
        // 1,178 V an. Frueher bekam die Spalte "bis 1,20 V" die ganze
        // Laufladung, mit dem Vermerk "Gemessen".
        let pts = ramp(1.178, 0.90, 600.0);
        assert!(
            evaluate(&pts, 1.20).is_none(),
            "eine nie erreichte Schwelle darf keine Ladung ausweisen"
        );

        // Und die Reihe muss wieder monoton sein: je tiefer die
        // Schwelle, desto mehr Ladung.
        let tief = evaluate(&pts, 1.00).map(|r| r.mah).unwrap_or(0.0);
        let tiefer = evaluate(&pts, 0.95).map(|r| r.mah).unwrap_or(0.0);
        assert!(
            tiefer >= tief,
            "nicht monoton: 1,00 V -> {tief}, 0,95 V -> {tiefer}"
        );
    }

    #[test]
    fn eine_schwelle_genau_auf_der_startspannung_liefert_auch_nichts() {
        let pts = ramp(1.20, 0.90, 600.0);
        assert!(evaluate(&pts, 1.20).is_none(), "null Ladung, keine Zahl");
    }

    #[test]
    fn rampe_bis_zur_endspannung() {
        let r = evaluate(&ramp(1.5, 0.90, 1200.0), 0.90).unwrap();
        assert!(!r.extrapolated, "Lauf endet genau auf 0,90 V, also gemessen");
        assert!((r.mah - 1200.0).abs() < 5.0, "mAh war {}", r.mah);
        // Mittlere Spannung 1,2 V -> 1200 mAh * 1,2 V = 1440 mWh
        assert!((r.mwh - 1440.0).abs() < 10.0, "mWh war {}", r.mwh);
    }

    #[test]
    fn schwelle_im_messbereich_ist_gemessen() {
        // U = 1,0 V bei 5/6 der Kurve -> 1000 mAh
        let r = evaluate(&ramp(1.5, 0.90, 1200.0), 1.00).unwrap();
        assert!((r.mah - 1000.0).abs() < 5.0, "mAh war {}", r.mah);
        assert!(!r.extrapolated, "1,00 V liegt in der Kurve");
    }

    #[test]
    fn ein_abbruch_im_plateau_wird_nicht_hochgerechnet() {
        // Von Hand beendet, kurz nachdem die Entladung begann: 100 mAh
        // gemessen, die Spannung steht noch fast auf dem Plateau. Aus
        // dieser Lage kam frueher das Zwanzigfache des Gemessenen
        // heraus, sauber als "geschätzt" beschriftet und trotzdem in
        // CSV, Mittelwert und Streuung.
        let proben = ramp(1.2005, 1.1995, 100.0);
        let r = evaluate(&proben, 0.90);
        assert!(
            r.is_none(),
            "aus 100 gemessenen mAh wurden {:?} mAh",
            r.map(|x| x.mah)
        );
    }

    #[test]
    fn eine_massvolle_hochrechnung_bleibt_erlaubt() {
        // Gegenprobe: die Grenze darf den sinnvollen Fall nicht
        // mitnehmen. Hier fehlen nur 0,1 V unter einer klar fallenden
        // Kurve.
        let r = evaluate(&ramp(1.5, 0.90, 1200.0), 0.80).expect("sollte gehen");
        assert!(r.extrapolated);
    }

    #[test]
    fn schwelle_unter_dem_messbereich_ist_geschaetzt() {
        // Steigung 0,6 V je 1200 mAh -> 0,1 V entspricht 200 mAh
        let r = evaluate(&ramp(1.5, 0.90, 1200.0), 0.80).unwrap();
        assert!(r.extrapolated, "0,80 V hat keine Messdaten");
        assert!((r.mah - 1400.0).abs() < 25.0, "mAh war {}", r.mah);
        assert!(r.note.contains("Geschätzt"));
    }

    #[test]
    fn schwellen_sind_monoton() {
        let c = ramp(1.5, 0.90, 1200.0);
        let a = evaluate(&c, 1.00).unwrap().mah;
        let b = evaluate(&c, 0.90).unwrap().mah;
        let d = evaluate(&c, 0.80).unwrap().mah;
        assert!(a < b && b < d, "{a} < {b} < {d} verletzt");
    }

    #[test]
    fn ohne_gefaelle_wird_nicht_geraten() {
        assert!(evaluate(&[], 0.9).is_none());
        assert!(evaluate(&flat(1.2, 2), 0.9).is_none(), "ein Punkt reicht nicht");
        assert!(
            evaluate(&flat(1.2, 600), 0.80).is_none(),
            "flache Kurve darf nicht hochgerechnet werden"
        );
    }

    #[test]
    fn mehrere_schwellen_auf_einmal() {
        let r = evaluate_all(&ramp(1.5, 0.90, 1200.0), &[1.00, 0.90, 0.80]);
        assert_eq!(r.len(), 3);
        assert!(!r[0].extrapolated && !r[1].extrapolated && r[2].extrapolated);
    }
}

/// Zusammenfassung aller Durchgaenge, die dasselbe Kuerzel tragen.
///
/// Der Zweck des Programms ist das Vergleichen von Zellen, und dafuer
/// reicht ein Einzelergebnis nicht: zwei Marken mit 1781 und 1760 mAh
/// unterscheiden sich nicht, wenn beide um hundert schwanken. Deshalb
/// steht neben dem Mittelwert immer die Streuung.
#[derive(Clone, Debug, PartialEq)]
pub struct Zusammenfassung {
    pub kuerzel: String,
    /// Lade- und Entladedurchgaenge werden nicht vermischt.
    pub entladen: bool,
    pub anzahl: usize,
    pub mah_mittel: f64,
    /// Standardabweichung der Stichprobe (durch n-1).
    ///
    /// `None` bei nur einem Durchgang: aus einem Wert laesst sich keine
    /// Streuung bestimmen. Eine `0.0` an dieser Stelle waere gelogen --
    /// sie hiesse "gar keine Schwankung".
    pub mah_streuung: Option<f64>,
    pub mah_min: f64,
    pub mah_max: f64,
    pub mwh_mittel: f64,
    pub laufzeit_mittel_s: f64,
}

impl Zusammenfassung {
    /// Streuung in Prozent des Mittelwerts.
    pub fn streuung_prozent(&self) -> Option<f64> {
        let s = self.mah_streuung?;
        (self.mah_mittel.abs() > 1e-9).then(|| 100.0 * s / self.mah_mittel)
    }
}

/// Fasst Ergebnisse nach Kuerzel zusammen, das groesste Mittel zuerst.
///
/// Ergebnisse ohne Kuerzel landen unter „ohne Kürzel" -- sie wegzulassen
/// waere schlechter, denn dann fehlten sie kommentarlos.
pub fn zusammenfassen(ergebnisse: &[crate::export::SlotResult]) -> Vec<Zusammenfassung> {
    use std::collections::BTreeMap;

    let mut gruppen: BTreeMap<(String, bool), Vec<&crate::export::SlotResult>> = BTreeMap::new();
    for r in ergebnisse {
        let k = if r.label.trim().is_empty() {
            crate::lang::tr("ohne Kürzel", "no label").to_string()
        } else {
            r.label.trim().to_string()
        };
        gruppen.entry((k, r.discharging)).or_default().push(r);
    }

    let mut out: Vec<Zusammenfassung> = gruppen
        .into_iter()
        .map(|((kuerzel, entladen), rs)| {
            let n = rs.len();
            let mahs: Vec<f64> = rs.iter().map(|r| r.mah).collect();
            let mittel = mahs.iter().sum::<f64>() / n as f64;
            // Durch n-1, nicht durch n: die Laeufe sind eine Stichprobe
            // aus dem, was diese Zellsorte leisten kann, nicht die
            // Gesamtheit.
            let streuung = (n > 1).then(|| {
                let q: f64 = mahs.iter().map(|m| (m - mittel).powi(2)).sum();
                (q / (n - 1) as f64).sqrt()
            });
            Zusammenfassung {
                kuerzel,
                entladen,
                anzahl: n,
                mah_mittel: mittel,
                mah_streuung: streuung,
                mah_min: mahs.iter().cloned().fold(f64::INFINITY, f64::min),
                mah_max: mahs.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                mwh_mittel: rs.iter().map(|r| r.mwh).sum::<f64>() / n as f64,
                laufzeit_mittel_s: rs.iter().map(|r| r.runtime_s).sum::<f64>() / n as f64,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        b.mah_mittel
            .partial_cmp(&a.mah_mittel)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

#[cfg(test)]
mod zusammenfassung_tests {
    use super::*;
    use crate::export::SlotResult;

    fn ergebnis(label: &str, mah: f64, entladen: bool) -> SlotResult {
        SlotResult {
            slot: 0,
            label: label.to_string(),
            discharging: entladen,
            u_start_v: 1.5,
            u_start_load_v: 1.4,
            u_end_v: 0.9,
            mah,
            mwh: mah * 1.2,
            runtime_s: mah * 10.0,
            samples: 100,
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
        }
    }

    #[test]
    fn mittelwert_und_streuung_stimmen() {
        // 1700, 1800, 1900: Mittel 1800, Stichprobenstreuung 100.
        let e = [
            ergebnis("GG", 1700.0, true),
            ergebnis("GG", 1800.0, true),
            ergebnis("GG", 1900.0, true),
        ];
        let z = zusammenfassen(&e);
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].anzahl, 3);
        assert!((z[0].mah_mittel - 1800.0).abs() < 1e-9);
        assert!((z[0].mah_streuung.unwrap() - 100.0).abs() < 1e-9);
        assert!((z[0].mah_min - 1700.0).abs() < 1e-9);
        assert!((z[0].mah_max - 1900.0).abs() < 1e-9);
        assert!((z[0].streuung_prozent().unwrap() - 100.0 / 18.0).abs() < 1e-9);
    }

    /// Aus einem Wert laesst sich keine Streuung bestimmen. Eine 0.0
    /// waere gelogen -- sie hiesse "gar keine Schwankung".
    #[test]
    fn ein_einzelner_lauf_hat_keine_streuung() {
        let z = zusammenfassen(&[ergebnis("VMP", 1200.0, true)]);
        assert_eq!(z[0].anzahl, 1);
        assert_eq!(z[0].mah_streuung, None);
        assert_eq!(z[0].streuung_prozent(), None);
    }

    #[test]
    fn laden_und_entladen_bleiben_getrennt() {
        let e = [
            ergebnis("GG", 1800.0, true),
            ergebnis("GG", 900.0, false),
        ];
        let z = zusammenfassen(&e);
        assert_eq!(z.len(), 2, "ein Lade- und ein Entladedurchgang sind nicht dasselbe");
        assert!(z[0].entladen, "das groessere Mittel steht oben");
        assert!(!z[1].entladen);
    }

    #[test]
    fn namenlose_laeufe_verschwinden_nicht() {
        let z = zusammenfassen(&[ergebnis("", 500.0, true), ergebnis("  ", 700.0, true)]);
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].kuerzel, "ohne Kürzel");
        assert_eq!(z[0].anzahl, 2);
    }

    #[test]
    fn das_groesste_mittel_steht_oben() {
        let e = [
            ergebnis("schwach", 800.0, true),
            ergebnis("stark", 1900.0, true),
            ergebnis("mittel", 1300.0, true),
        ];
        let z = zusammenfassen(&e);
        assert_eq!(z[0].kuerzel, "stark");
        assert_eq!(z[1].kuerzel, "mittel");
        assert_eq!(z[2].kuerzel, "schwach");
    }
}
