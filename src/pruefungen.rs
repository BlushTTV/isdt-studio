//! Pruefungen gegen einen **echten** Mitschnitt.
//!
//! Die uebrigen Tests arbeiten mit erfundenen Kurven: gerade Rampen,
//! glatte Zahlen, saubere Abstaende. Das prueft die Rechnung, aber
//! nicht, was eine echte Messung mitbringt -- Rauschen, stehende
//! Spannungen, Stromspitzen beim Einlegen, Abstaende von einer
//! Zehntelsekunde bis zu mehreren Sekunden.
//!
//! Hier liegt deshalb derselbe aufgezeichnete Lauf zugrunde, den auch
//! die Demo abspielt: vier AAA-Zellen, ueber sieben Stunden entladen.
//! Zwei Arten von Pruefung stehen darin.
//!
//! **Festwerte.** Die heute errechneten Zahlen sind eingetragen. Nicht,
//! weil sie die Wahrheit waeren, sondern damit eine kuenftige Aenderung
//! an der Rechnung auffaellt, statt sich still in die Ergebnisse zu
//! schieben. Wer sie bewusst aendert, aendert auch diese Zahlen -- und
//! sieht dabei, um wie viel.
//!
//! **Eigenschaften.** Saetze, die fuer *jede* Entladung gelten muessen,
//! nicht nur fuer diese. Eine tiefere Schwelle darf nie weniger Ladung
//! ergeben als eine hoehere; keine Schwelle darf mehr ausweisen, als
//! insgesamt geflossen ist. Genau der erste Satz war verletzt, und zwar
//! bis heute: eine Schwelle oberhalb der Startspannung bekam die ganze
//! Kapazitaet zugeschrieben. An erfundenen Rampen faellt so etwas nicht
//! auf, weil die immer brav von oben kommen.

#![cfg(test)]

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::analysis::{evaluate, Sample};

/// Ein Schacht aus `demo/lauf.json`.
#[derive(Deserialize)]
struct SchachtRoh {
    schacht: u8,
    /// Sekunde, Volt, Ampere, mAh, mWh -- so wie aufgezeichnet.
    punkte: Vec<[f64; 5]>,
    /// Was das Geraet selbst gezaehlt hat.
    dev_kapazitaet_mah: f64,
}

const MITSCHNITT: &str = include_str!("../demo/lauf.json");

fn mitschnitt() -> BTreeMap<String, SchachtRoh> {
    serde_json::from_str(MITSCHNITT).expect("demo/lauf.json muss lesbar bleiben")
}

fn messpunkte(s: &SchachtRoh) -> Vec<Sample> {
    s.punkte
        .iter()
        .map(|p| Sample {
            t_s: p[0],
            u_v: p[1],
            i_a: p[2],
        })
        .collect()
}

/// Die Voreinstellung des Programms.
const SCHWELLEN: [f64; 3] = [1.00, 0.90, 0.80];

#[test]
fn eine_rueckwaerts_laufende_zeitachse_wird_abgelehnt() {
    // Genau der Fall aus Schacht 2 des Mitschnitts, nachgestellt:
    // zwei Laeufe hintereinander in einer Punktliste.
    let zwei = vec![
        Sample { t_s: 0.0, u_v: 1.30, i_a: 0.2 },
        Sample { t_s: 17.0, u_v: 1.20, i_a: 0.2 },
        // Hier faengt der zweite Lauf an.
        Sample { t_s: 0.2, u_v: 1.28, i_a: 0.2 },
        Sample { t_s: 900.0, u_v: 0.95, i_a: 0.2 },
    ];
    assert!(
        evaluate(&zwei, 1.00).is_none(),
        "zwei aneinandergehaengte Laeufe sind keine auswertbare Kurve"
    );

    // Gleiche Zeitstempel bleiben erlaubt -- die entstehen, wenn eine
    // Luecke keine Zeit zaehlt, etwa weil das Geraet stromlos war.
    let gleich = vec![
        Sample { t_s: 0.0, u_v: 1.30, i_a: 0.2 },
        Sample { t_s: 17.0, u_v: 1.20, i_a: 0.2 },
        Sample { t_s: 17.0, u_v: 1.19, i_a: 0.2 },
        Sample { t_s: 900.0, u_v: 0.95, i_a: 0.2 },
    ];
    assert!(
        evaluate(&gleich, 1.00).is_some(),
        "gleiche Zeitstempel sind in Ordnung und duerfen nicht stoeren"
    );
}

#[test]
fn getrennt_ist_schacht_2_wieder_auswertbar() {
    // Die Gegenprobe zum Riegel: Schacht 2 liefert als Ganzes nichts,
    // weil zwei Durchgaenge darin stecken. Getrennt -- so wie es die
    // Vergleichsansicht jetzt tut -- ist jeder Teil fuer sich eine
    // saubere Kurve und wieder auswertbar.
    let m = mitschnitt();
    let s2 = m.get("2").expect("Schacht 2 muss im Mitschnitt liegen");
    let alle = messpunkte(s2);

    assert!(
        evaluate(&alle, 1.00).is_none(),
        "als Ganzes darf das nichts ergeben"
    );

    // Am Ruecksprung teilen.
    let mut teile: Vec<Vec<Sample>> = Vec::new();
    for p in alle {
        let faengt_an = teile
            .last()
            .is_none_or(|t: &Vec<Sample>| t.last().is_some_and(|v| p.t_s < v.t_s));
        if faengt_an {
            teile.push(Vec::new());
        }
        teile.last_mut().unwrap().push(p);
    }
    assert_eq!(teile.len(), 2, "zwei Durchgaenge erwartet");

    // Der laengere ist die eigentliche Entladung.
    let lang = teile.iter().max_by_key(|t| t.len()).unwrap();
    assert!(lang.len() > 1000, "nur {} Punkte", lang.len());
    let r = evaluate(lang, 1.00).expect("der getrennte Durchgang ist auswertbar");
    assert!(
        r.runtime_s > 0.0,
        "Laufzeit {:.1} s -- getrennt darf sie nicht mehr negativ sein",
        r.runtime_s
    );
    assert!(r.mah > 0.0 && r.mah.is_finite());

    // Und die Monotonie gilt auch hier.
    let tief = evaluate(lang, 0.95).map(|x| x.mah).unwrap_or(0.0);
    assert!(
        tief >= r.mah - 1e-6,
        "0,95 V ergibt {tief:.1} mAh, 1,00 V aber {:.1} mAh",
        r.mah
    );
}

#[test]
fn der_echte_mitschnitt_ist_noch_lesbar() {
    let m = mitschnitt();
    assert_eq!(m.len(), 4, "vier Schaechte erwartet");
    for (k, s) in &m {
        assert!(
            s.punkte.len() > 100,
            "Schacht {k} hat nur {} Punkte",
            s.punkte.len()
        );
        assert!(s.dev_kapazitaet_mah > 0.0, "Schacht {k} ohne Geraetezahl");
    }
}

#[test]
fn die_schwellen_sind_auf_echten_daten_monoton() {
    // Der Satz, der heute verletzt war. Er gilt fuer jede Entladung:
    // je tiefer die Schwelle, desto mehr Ladung ist bis dahin
    // geflossen. Wer eine Schwelle auswertet, die nie erreicht wurde,
    // bekommt nichts -- und nicht etwa alles.
    for (k, s) in &mitschnitt() {
        let pts = messpunkte(s);
        let mut vorher = 0.0;
        for schwelle in SCHWELLEN.iter().rev() {
            // Von unten nach oben: 0,80 zuerst, dann 0,90, dann 1,00.
            let jetzt = evaluate(&pts, *schwelle).map(|r| r.mah).unwrap_or(0.0);
            assert!(
                jetzt <= vorher + 1e-6 || vorher == 0.0,
                "Schacht {k}: Schwelle {schwelle:.2} V weist {jetzt:.1} mAh aus, \
                 die tiefere davor nur {vorher:.1} mAh"
            );
            if jetzt > 0.0 {
                vorher = jetzt;
            }
        }
    }
}

#[test]
fn keine_schwelle_weist_mehr_aus_als_geflossen_ist() {
    for (k, s) in &mitschnitt() {
        let pts = messpunkte(s);
        // Die Gesamtladung des Laufs, aus derselben Quelle gerechnet.
        let gesamt = s.punkte.last().map(|p| p[3]).unwrap_or(0.0);
        let dauer = s.punkte.last().map(|p| p[0]).unwrap_or(0.0);
        for schwelle in SCHWELLEN {
            let Some(r) = evaluate(&pts, schwelle) else {
                continue;
            };
            assert!(
                r.mah.is_finite() && r.mwh.is_finite() && r.runtime_s.is_finite(),
                "Schacht {k}, Schwelle {schwelle:.2} V: keine Zahl"
            );
            if r.extrapolated {
                // Eine geschaetzte Schwelle DARF mehr ausweisen als
                // geflossen ist -- der Lauf endete ja oberhalb, und die
                // Fortschreibung sagt, wohin er gelaufen waere. Genau
                // das hat dieser Test beim ersten Lauf zutage
                // gefoerdert: Schacht 2 weist fuer 0,90 V 61,1 mAh aus,
                // geflossen sind 50,1. Das ist richtig so, solange es
                // als Schaetzung gekennzeichnet ist und die
                // Fortschreibung im Rahmen bleibt -- `MAX_ANTEIL`
                // deckelt ihren Anteil auf ein Viertel.
                assert!(
                    r.mah <= gesamt * 1.5 + 1.0,
                    "Schacht {k}, Schwelle {schwelle:.2} V: {:.1} mAh geschaetzt \
                     bei {gesamt:.1} mAh geflossen -- das ist keine Fortschreibung \
                     mehr, das ist geraten",
                    r.mah
                );
                assert!(
                    !r.note.is_empty(),
                    "Schacht {k}, Schwelle {schwelle:.2} V: geschaetzt, aber ohne \
                     einen Satz dazu -- im Bericht stuende eine Zahl ohne Vorbehalt"
                );
            } else {
                assert!(
                    r.mah <= gesamt + 1.0,
                    "Schacht {k}, Schwelle {schwelle:.2} V: {:.1} mAh als gemessen \
                     ausgewiesen, geflossen sind nur {gesamt:.1} mAh",
                    r.mah
                );
            }
            // Die Laufzeit einer *geschaetzten* Schwelle liegt
            // zwangslaeufig hinter dem Laufende: sie sagt, wann die
            // Schwelle erreicht worden waere. Nur gemessene Schwellen
            // muessen innerhalb des Laufs liegen.
            assert!(r.runtime_s >= 0.0, "Schacht {k}: negative Laufzeit");
            if r.extrapolated {
                assert!(
                    r.runtime_s >= dauer - 1.0 && r.runtime_s <= dauer * 2.0 + 1.0,
                    "Schacht {k}, Schwelle {schwelle:.2} V: Laufzeit {:.0} s \
                     geschaetzt bei einem Lauf von {dauer:.0} s",
                    r.runtime_s
                );
            } else {
                assert!(
                    r.runtime_s <= dauer + 1.0,
                    "Schacht {k}, Schwelle {schwelle:.2} V: Laufzeit {:.0} s als \
                     gemessen ausgewiesen bei einem Lauf von {dauer:.0} s",
                    r.runtime_s
                );
            }
            if r.mah > 0.0 {
                let je_mah = r.mwh / r.mah;
                assert!(
                    (0.5..2.0).contains(&je_mah),
                    "Schacht {k}, Schwelle {schwelle:.2} V: {je_mah:.3} mWh je mAh \
                     ist keine Spannung, die Einheiten passen nicht zueinander"
                );
            }
        }
    }
}

#[test]
fn die_zahlen_des_echten_mitschnitts_stehen_fest() {
    // Festwerte. Aendert eine Umstellung diese Zahlen, soll das hier
    // auffallen und nicht erst an den Ergebnissen eines Nutzers.
    let m = mitschnitt();
    let mut zeilen: Vec<String> = Vec::new();
    for (k, s) in &m {
        let pts = messpunkte(s);
        let teile: Vec<String> = SCHWELLEN
            .iter()
            .map(|c| match evaluate(&pts, *c) {
                Some(r) => format!("{c:.2}V={:.1}", r.mah),
                None => format!("{c:.2}V=-"),
            })
            .collect();
        zeilen.push(format!(
            "S{} ({}) {}",
            s.schacht,
            k,
            teile.join(" ")
        ));
    }
    let ist = zeilen.join(" | ");
    // Beim ersten Lauf wird diese Zeile gedruckt und dann eingetragen.
    println!("FESTWERTE: {ist}");
    assert_eq!(ist, PLATZHALTER, "die Zahlen haben sich geaendert");
}

/// Die heute errechneten Zahlen.
///
/// `-` heisst: diese Schwelle liefert nichts. Bei Schacht 3 ist das
/// richtig so -- die Zelle war beim Einlegen schon leer, das Geraet
/// zaehlte sechs mAh. Bei Schacht 1 fehlt 0,80 V, weil der Lauf dort
/// endete, bevor diese Schwelle in Reichweite kam.
///
/// **Schacht 2 liefert gar nichts**, und das ist kein Versehen: seine
/// Kurve enthaelt zwei aneinandergehaengte Geraetelaeufe. Bei Punkt 41
/// springt die Zeit von 17,0 s auf 0,2 s zurueck, weil der Schacht im
/// selben Mitschnitt ein zweites Mal angefangen hat. Vorher kamen
/// daraus 39,6 und 61,1 mAh -- Zahlen ueber zwei Laeufe hinweg, und
/// fuer etliche Schwellen sogar eine negative Laufzeit, ausgewiesen
/// als "Gemessen". Seit die Auswertung eine rueckwaerts laufende
/// Zeitachse ablehnt, steht dort nichts mehr.
///
/// Damit bleibt eine Aufgabe offen, die mehr ist als eine Zahl: Die
/// Kurven muessen je Lauf getrennt werden, statt alle Zeilen eines
/// Schachts aneinanderzuhaengen. Bis dahin zeigt der Vergleich fuer
/// einen solchen Schacht lieber nichts als etwas Falsches.
const PLATZHALTER: &str = "S1 (1) 1.00V=990.2 0.90V=1763.8 0.80V=- | \
                           S2 (2) 1.00V=- 0.90V=- 0.80V=- | \
                           S3 (3) 1.00V=0.2 0.90V=- 0.80V=- | \
                           S4 (4) 1.00V=627.1 0.90V=682.9 0.80V=770.1";
