# ISDT Studio

Messen und Auswerten mit ISDT-Ladegeräten, als eigenständiges Fenster für
Windows, macOS und Linux. Spricht das Gerät direkt über USB-HID an —
isdttool, Python oder ein Browser werden nicht gebraucht.

Entwickelt und geprüft am **ISDT C4 EVO**, Hardware 1.0.0.4, Firmware 2.0.0.3.

---

## Was es kann

**Live**
Oben eine Leiste mit dem Zustand aller Schächte auf einen Blick und der Summe
über alle. Darunter je Schacht eine Karte: Spannung, Strom, aufsummierte mAh
und mWh, Laufzeit, Ruhespannung vor dem Lauf, Zelltyp, Temperatur und
Innenwiderstand. Jede Karte trägt ihre Schachtfarbe als Streifen — dieselbe
Farbe wie im Graphen und in der Ergebnistabelle.

In einem laufenden Durchgang zeigt die Karte zusätzlich den **Spannungsverlauf**
als schmale Linie und einen **Fortschrittsbalken**: beim Entladen den Weg von
der Startspannung bis zur Auswerteschwelle, beim Laden die Angabe des Geräts.

Je Schacht ein Kürzel (z. B. `GG`, `VMP`, `DP`); es bleibt über einen Neustart
hinweg erhalten. Darunter die Kurven, wahlweise über Zeit, über mAh oder über
mWh.

**Ergebnisse**
Ein Durchgang endet, **wenn das Ladegerät selbst umschaltet** — nicht bei einer
Spannung. Was entladen oder geladen wird und bis wohin, wird am Gerät
eingestellt; das Programm schreibt nur mit. Das Ergebnis wird sofort
festgehalten, bevor das Gerät seine Zähler zurücksetzt.

Eine Spalte **Art** trennt Entlade- von Ladedurchgängen. Beim Laden steigt die
Spannung; eine Endspannung auszuwerten ergäbe dabei keinen Sinn, deshalb bleiben
die Schwellenspalten dort leer statt zu raten.

Die Tabelle zeigt zusätzlich, was herausgekommen wäre, wenn die Endspannung
1,00 V, 0,90 V oder 0,80 V gewesen wäre — die Schwellen sind in den
Einstellungen frei wählbar. Werte unterhalb des tatsächlich
gemessenen Bereichs sind violett und als hochgerechnet gekennzeichnet, nicht
als gemessen.

Ein Schacht kann in einer Aufzeichnung mehrere Durchgänge haben. Schaltet das
Gerät vom Entladen aufs Laden um, wird der Entladedurchgang abgeschlossen und
ein neuer begonnen; beide bleiben erhalten.

**Vergleich**
Mehrere gespeicherte Läufe auswählen und ihre Kurven übereinanderlegen.

**Die Graphen bedienen**
Mausrad zoomt, Ziehen verschiebt, die rechte Maustaste rahmt einen Bereich ein,
die Knöpfe `−` und `+` zoomen schrittweise. Der Graph nimmt immer den Platz, den
das Fenster übrig lässt; die Trennlinie zu den Karten lässt sich mit der Maus
verschieben.

Die Hochachse spannt mindestens 50 mV auf. Ohne diese Grenze zieht der Graph
drei Millivolt Rauschen über die volle Höhe auseinander, und aus einer ruhig
laufenden Entladung wird eine Klippe. Wer von Hand zoomt, kommt beliebig nah
heran.

**Mitlaufen** hält den Ausschnitt so, dass der neueste Messpunkt immer zu sehen
ist. Sobald du selbst ziehst oder zoomst, schaltet es sich ab, damit dir die
Ansicht nicht unter den Händen wegspringt; *Ansicht zurücksetzen* schaltet es
wieder ein.

**Gerät**
Modell, Name, Hardware-, Bootloader- und Firmware-Stand, Schachtzahl samt
Bauform, beide Seriennummern. Darunter eine Tabelle mit **allen** Rohwerten je
Schacht, auch denen, deren Bedeutung nicht gesichert ist. Der Mauszeiger über
Modus und Chemie sagt, wie sicher die jeweilige Deutung ist.

Dazu das Umbenennen des Geräts, mit Warnung und Bestätigungshäkchen, weil das
Gerät danach sofort neu startet.

Die Tabelle lässt sich als Datei speichern oder mit einem Klick **in die
Zwischenablage** legen — mit Tabulatoren getrennt, also direkt in eine
Tabellenkalkulation einfügbar.

**Einstellungen**
Alles dort wirkt sofort und wird gespeichert; beim nächsten Start steht es
wieder so. Die Datei dazu ist lesbares JSON und darf von Hand geändert werden —
Unsinn darin wird beim Laden stillschweigend auf sinnvolle Werte gezogen.

- *Messung*: Abfragetakt mit Schnellwahl, nur bei Änderung aufzeichnen, auch
  stromlose Schächte aufzeichnen.
- *Automatik*: Aufzeichnung **selbsttätig starten**, sobald irgendwo Strom
  fließt, und **selbsttätig beenden**, wenn eine einstellbare Zeit lang nirgends
  mehr Strom geflossen ist. Beides zusammen heißt: das Gerät bedienen, der Rest
  passiert von allein — auch wenn niemand am Rechner sitzt.
  Dazu eine Untergrenze: beim Einlegen einer Zelle zuckt kurz Strom, bevor das
  Gerät seinen Durchgang wirklich beginnt, und daraus entsteht sonst eine
  Ergebniszeile von unter einer Milliamperestunde. Durchgänge unterhalb der
  Grenze werden nicht festgehalten; im Protokoll steht, dass sie verworfen
  wurden. Beim Beenden **von Hand** gilt die Grenze nicht — wer selbst auf
  Stop drückt, will das Ergebnis sehen.
- *Auswertung*: Endspannung und beliebig viele weitere Schwellen, einzeln
  hinzufügbar und entfernbar.
- *Dateien*: Zahlen mit **Dezimalkomma** schreiben, damit deutsches Excel sie
  als Zahlen liest und nicht als Text. Speicherort wählen und öffnen.
- *Aussehen*: helles oder dunkles Thema, sechs Akzentfarben,
  Oberflächengröße, abgerundete Ecken.

Auch die Größe des Fensters und ob es maximiert war wird gemerkt. Nur die
Größe, nicht die Position: ein Platz auf einem zweiten Bildschirm, den es beim
nächsten Start nicht mehr gibt, wäre ein Fenster, das niemand mehr sieht.
- *Tastenkürzel* und *Protokoll*.

**Tastenkürzel**
`Leertaste` startet und beendet die Aufzeichnung, `1` bis `5` wechseln den
Reiter, `F5` verbindet neu. Sie gelten nur, solange kein Eingabefeld den Fokus
hat — sonst ließe sich kein Kürzel mit Leerzeichen mehr tippen.

---

## Was es bewusst *nicht* kann

Wechsel in den Bootloader, Firmware schreiben oder prüfen, und Rohbefehle sind
nicht umgesetzt. Ein Fehlgriff dort macht das Gerät unbrauchbar, und zum Messen
und Auswerten braucht es sie nicht. Geschrieben wird genau ein einziger Befehl:
das Umbenennen.

---

## Bauen

Rust ab Edition 2024 (Toolchain 1.85 oder neuer).

```
cargo build --release
```

Das Ergebnis liegt in `target/release/` als `isdt-studio` beziehungsweise
`isdt-studio.exe`.

### Windows

Keine Vorbereitung nötig. HID geht über die systemeigene `hid.dll`.

### macOS

Keine Vorbereitung nötig; hidapi spricht IOKit an. Ein Ladegerät ist kein
Tastatur- oder Zeigegerät, deshalb verlangt macOS dafür keine Freigabe für
Eingabeüberwachung.

### Linux

Zum Bauen werden die udev-Entwicklungsdateien gebraucht:

```
sudo apt install libudev-dev pkg-config      # Debian, Ubuntu
sudo dnf install systemd-devel pkgconf-pkg-config   # Fedora
```

Damit das Gerät **ohne root** geöffnet werden kann, eine udev-Regel anlegen:

```
sudo tee /etc/udev/rules.d/99-isdt.rules >/dev/null <<'EOF'
# ISDT-Ladegeräte für normale Benutzer zugänglich machen
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="28e9", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="usb", ATTRS{idVendor}=="28e9", MODE="0660", TAG+="uaccess"
EOF
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Danach das Gerät einmal ab- und wieder anstecken. Ohne diese Regel meldet das
Programm, das Ladegerät sei nicht erreichbar.

---

## Aufrufe

```
isdt-studio                      Oberfläche starten
isdt-studio --probe              Gerät kurz prüfen und beenden
isdt-studio --runs-dir <Pfad>    anderen Speicherort verwenden
```

`--probe` ist der schnellste Weg, um zu sehen, ob das Gerät überhaupt antwortet:

```
Gefundene Geraete: 1
  28e9:028a  SMART SMART Device
Verbindungstest: true
Modell C4EVO  Name C4EVO  HW 1.0.0.4  Bootloader 1.1.0.1  Anwendung 2.0.0.3
Schaechte: 6
  Schacht 1: 1.125 V  +0.000 A  Modus 7 (Lagerung)  69 mAh  55 mWh
  ...
Letzte Einzelabfrage: 9.98 ms
```

---

## Wo die Daten landen

| System  | Ordner |
|---------|--------|
| Windows | `%APPDATA%\isdt-studio\laeufe` |
| macOS   | `~/Library/Application Support/isdt-studio/laeufe` |
| Linux   | `~/.local/share/isdt-studio/laeufe` |

Je Lauf ein Ordner mit drei Dateien:

* **`messwerte.csv`** — jeder aufgezeichnete Messpunkt
* **`ergebnisse.csv`** — Endergebnisse je Schacht, inklusive der Schwellen
* **`ergebnisse.json`** — dasselbe strukturiert, mit den Begründungstexten

Trennzeichen ist `;`. Das Dezimaltrennzeichen ist normalerweise `.`; in den
Einstellungen lässt sich auf `,` umstellen, damit deutsches Excel die Spalten
als Zahlen liest statt als Text. Zeitstempel bleiben davon unberührt.

Die Einstellungen selbst liegen eine Ebene darüber in `einstellungen.json`,
also neben dem Ordner `laeufe` und nicht darin: ein anderer Speicherort für die
Messungen soll nicht die Kürzel und das Farbthema mitnehmen.

---

## Zum Abfragetakt

Am C4 EVO gemessen:

| | |
|---|---|
| Einzelne Schachtabfrage | **10,0 ms** |
| Durchlauf über sechs Schächte | **60 ms** |
| Abstand neuer Gerätewerte | **etwa 1 s** |

Daraus folgt: schneller abzufragen als etwa einmal pro Sekunde bringt **keine
neuen Daten**. Das Programm fragt deshalb häufig ab (voreingestellt alle
200 ms), zeichnet einen Punkt aber nur auf, wenn sich der Wert tatsächlich
geändert hat. Das bringt

* den Zeitpunkt jedes neuen Gerätewerts auf eine Abfrageperiode genau,
* keine Dubletten in der Datei,
* eine Integration über die echten Messintervalle.

Der Zeitfehler **häuft sich dabei nicht auf**: die Fehler benachbarter
Intervalle heben sich gegenseitig auf, übrig bleibt höchstens eine
Abfrageperiode am Anfang und am Ende des Laufs. Bei 200 ms und einem Lauf über
sechs Stunden sind das 0,002 %.

---

## Eigenarten des C4 EVO

Alles hier wurde am Gerät nachgemessen, nicht aus Unterlagen übernommen.

**Die Modustabelle liegt um eins über der von isdttool.**
Was dort 3, 4, 5, 6 heißt — lädt, geladen, entlädt, entladen —, meldet der
C4 EVO als 4, 5, 6, 7. Alle vier wurden am Gerät beobachtet:

| Gerät meldet | bedeutet | beobachtet bei |
|---|---|---|
| 4 | lädt gerade | Schacht 4 bei +1,02 A |
| 5 | geladen, fertig | derselbe Schacht bei 0 A und 100 % danach |
| 6 | entlädt gerade | Schacht 3 bei −0,19 A |
| 7 | entladen, fertig | Schacht 1, als das Entladen zu Ende war |

Wer isdttools Benennung übernimmt, liest einen **laufenden** Durchgang als
abgeschlossen — genau andersherum. Das Programm erkennt einen Lauf deshalb
**am Stromfluss**, nicht an der Modus-ID. Das Vorzeichen trennt sauber:
entladen ist negativ, laden positiv.

**Die Zähler des Geräts laufen anders als die des Programms — zweifach.**

*Anderer Nullpunkt.* Kapazität und Energie, die das Gerät meldet, zählen ab
dem Moment, in dem *das Gerät* den Durchgang begonnen hat. Die Aufzeichnung
startet später, also stehen dort größere Zahlen. In einem Lauf vom 16.12.2026
lag dieser Vorlauf bei 89 Minuten und 259 mAh.

*Fester Faktor.* Über denselben Lauf — 4,5 Stunden, 23 453 Messpunkte — zählte
das Gerät 783 mAh, während die Integration **seiner eigenen gemeldeten
Ströme** 860,2 mAh ergab. Das wiederholt sich:

| Lauf | eigen | Gerät | Verhältnis |
|---|---|---|---|
| 16.12. Schacht 3, Alkaline, 4:31 h | 860,2 mAh | 783 mAh | 0,910 |
| 17.12. Schacht 2, Akku, 0:38 h | 113,6 mAh | 103 mAh | 0,907 |
| 17.12. Schacht 4, Akku, 0:17 h | 47,4 mAh | 43 mAh | 0,907 |

Es ist ein **Faktor, kein Versatz**. Das ließ sich trennen, weil das Gerät
gegen Ende den Strom zurücknimmt: fällt er von 193 auf 122 mA, bleibt das
Verhältnis bei 0,907 bis 0,917, während die Differenz von 18 auf 11 mA
mitwandert. Ein fester Stromversatz müsste genau andersherum aussehen.

Eine Lastpause als Erklärung scheidet aus: in 8 739 Messpunkten gibt es keinen
einzigen Nullstrom und keine Spannungserholung. Die Zeit passt auf die
Sekunde.

**Am Display gegengeprüft — die Abweichung liegt im Gerät.**
Am 18.12.2026 wurden Spannung und Strom direkt am Display abgelesen und mit
dem verglichen, was über USB ankommt:

| | Display | Software |
|---|---|---|
| Schacht 1 | 1,29 V · −0,39 A | 1,291 V · −0,392 A |
| Schacht 4 | 1,44 V · −0,29 A | 1,463 V · −0,291 A |

Beides wird also richtig dekodiert — auch bei doppeltem Strom. Damit ist
entschieden: das Gerät zählt weniger, als sein eigener gemeldeter Strom
hergibt. Für den Vergleich von Zellen untereinander ändert der feste Faktor
ohnehin nichts an der Rangfolge.

*Die Spannungsmessung ist extern geprüft.* Am 18.12.2026 wurden vier Zellen
reihum in alle vier Schächte gelegt und jeweils mit einem Multimeter davor und
danach gegengemessen — 16 Messungen. Mittlere Abweichung je Schacht: −2,1 /
−1,1 / −0,6 / +0,9 mV bei rund 1,45 V, also höchstens **0,14 %**. Das Muster
ist bei allen vier Zellen gleich, die Schachtversätze sind also reproduzierbar
und kein Rauschen.

Das schließt eine Erklärung für den 9-Prozent-Faktor praktisch aus: wäre die
interne Referenz des Geräts verschoben, müsste die Spannung mitwandern. Tut
sie nicht. Übrig bleibt der Strompfad, der über einen eigenen Shunt läuft und
sich nur mit einer Messung in Reihe prüfen ließe.

*Warum die Energie anders danebenliegt.* Das Gerät rechnet die Energie mit der
Spannung **an der Last**, also abzüglich des Abfalls am Innenwiderstand. Am
besten belegt durch einen Lauf über 2:27:39 mit 17 938 Messpunkten:

| | eigen | Gerät | Verhältnis |
|---|---|---|---|
| Kapazität | 691,1 mAh | 629 | 0,9102 |
| Energie, mit `U` gerechnet | 807,3 mWh | 688 | 0,8523 |
| Energie, mit `(U − \|I\|·R)` | 750,5 mWh | 688 | **0,9167** |

Mit der Lastspannung stimmt das Energieverhältnis bis auf 0,65 Prozentpunkte
mit dem Kapazitätsverhältnis überein. Damit erklärt **ein einziger**
Mechanismus beide Zähler: derselbe Faktor von rund 0,91, und die Energie
zusätzlich an der Last statt an der Zelle gemessen.

Das Programm zeigt bewusst die Energie, die **die Zelle abgibt**, nicht die,
die an der Last ankommt — beim Vergleich von Zellen interessiert, was in der
Zelle steckt, nicht wie viel davon im Innenwiderstand dieses Ladegeräts
hängenbleibt.

*Nebenbefund zum Protokoll.* Das Feld `power_raw` (Byte 14–15 der
Messantwort) ist genau diese Nettoleistung und **nicht** `U·I`: die Formel
`(U − |I|·R)·I` trifft 165 von 167 Messpunkten auf 5 % genau. Gelegentlich
meldet das Feld 0, obwohl Strom fließt; diese Ausreißer gehören
herausgefiltert. Es steht als Spalte `dev_leistung_roh` in der
Messwertdatei.

Die Ergebnistabelle rechnet immer selbst; die Zähler des Geräts stehen
daneben, damit der Unterschied sichtbar bleibt.

**Kein harter Schnitt an der Endspannung, sondern ein Nachlauf.**
Bei eingestellten 0,90 V hält das Gerät die Zelle auf dieser Spannung und
senkt stattdessen den Strom. In einem vollständigen Lauf am 16.12.2026 wurden
0,90 V bei 841,9 mAh zum ersten Mal erreicht; danach lief das Gerät noch
505 Sekunden bei konstant 0,900 V weiter, während der Strom von 0,155 auf
0,096 A zurückging, und kam auf 860,2 mAh — gut zwei Prozent Nachlauf.

Das sind zwei verschiedene Zahlen, und beide stehen in der Tabelle: die
Schwellenspalte `mAh 0,90 V` zählt bis zum **ersten Erreichen** der Schwelle
und beantwortet damit „was hätte ein reiner Konstantstrom-Test ergeben"; die
Spalte `mAh` nennt die **tatsächlich entnommene** Menge einschließlich
Nachlauf. Eine Schwellenspalte darf deshalb kleiner sein als die Spalte `mAh`,
auch wenn die Endspannung genau der Schwelle entspricht. Dieser Rest gehört zur Messung dazu. Deshalb beendet **keine Spannung**
einen Durchgang, sondern allein das Umschalten des Geräts. Die Endspannung in
den Einstellungen ist eine reine Auswerteschwelle.

Ein abgeschlossener Schacht bleibt gesperrt, bis der Strom wirklich versiegt —
sonst würde der abklingende Reststrom als neuer Durchgang gewertet und das
festgehaltene Ergebnis mit 0 mAh überschrieben.

Umgekehrt gilt ein Durchgang erst als beendet, wenn **vier Sekunden lang**
kein Strom geflossen ist. Setzt das Gerät zwischendurch kurz aus, bleibt es
ein Lauf statt zweier Bruchstücke. Integriert wird in dieser Wartezeit
nichts, am Messwert ändert sie also nichts.

**Schacht 5 und 6 nehmen keine AAA oder AA auf**, sondern nur große Rundzellen
von 16650 bis 26700. Für einen leeren Schacht meldet das Gerät trotzdem
„automatisch AAA" — ein Vorgabewert, keine Messung. Die Oberfläche zeigt
stattdessen die tatsächliche Bauform.

**Das Widerstandsfeld ist in mΩ.**
Gegen das Gerätedisplay geprüft — die angezeigte Zahl stimmt mit der am Gerät
überein. isdttool beschriftet das Feld als „Ohm", das ist ein Versehen; seine
Tabelle stammt von älteren Modellen. Gemessene Werte an fast leeren
AAA-Alkaline liegen bei 457 bis 827 mΩ. Das Display rundet auf, der
übertragene Wert ab — ein Unterschied von 1 ist normal.

**Chemie-ID 4** wird vom C4 EVO verwendet und fehlt in der Tabelle von
isdttool.

**Nicht vorhandene Schächte** werden mit Unsinn beantwortet (etwa 202 649 mAh).
Die Schachtzahl wird deshalb über eine Plausibilitätsprüfung ermittelt, mit der
üblichen Zahl je Modell als Rückfallwert.

**Seriennummer und Sensorwerte** (Befehle 0xC8 und 0xF8) beantwortet der C4 EVO
nicht. Das ist kein Fehler, und das Programm sagt das auch so. Die
Seriennummer steht aber in der USB-Beschreibung.

---

## Aufbau

| Datei | Inhalt |
|---|---|
| `protocol.rs` | Rahmen, `0xAA`-Entwertung, Prüfsumme, Zusammenbau |
| `model.rs` | Messwerte und Gerätedaten auswerten, Deutung samt Sicherheitsgrad |
| `device.rs` | USB-HID, Befehle, Schachterkennung |
| `analysis.rs` | Integration und Auswertung bei anderen Endspannungen |
| `sampler.rs` | Abfrage im Hintergrund, Fertig-Erkennung, Mitschnitt |
| `export.rs` | Dateien schreiben und wieder einlesen |
| `config.rs` | Einstellungen, die einen Neustart überdauern |
| `ui.rs` | Oberfläche |

```
cargo test
```

54 Tests, darunter Rahmen und Messwerte gegen echte Mitschnitte vom Gerät, die
Integration samt Sperre gegen den Reststrom, der vollständige Lebenslauf eines
Mitschnitts und das Einfangen von Unsinn in der Einstellungsdatei — bis hin zu einer
Fenstergröße, die niemand mehr greifen könnte.
