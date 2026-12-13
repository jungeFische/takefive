# takefive

Ein schlanker Netzwerk-Player für den Raspberry Pi: Raspberry Pi OS Lite,
PipeWire und ein eigener Dienst in Rust. Er soll Volumio auf „t1000“ ersetzen.
**Zuerst `README.md` lesen.** Dort stehen Ziel, Aufbau, Entscheidungen,
Risiken und die Reihenfolge der Schritte.

## Ziele

Bei jeder Entscheidung gilt diese Reihenfolge (Details in der README unter
„Ziele“):

1. **Maximale Audioqualität:** bit-genau bis zum DAC, Lautstärke nur am
   Hardware-Regler.
2. **Einfache Software-Architektur geht vor Features.** Im Zweifel eine
   Funktion weglassen, statt die Architektur zu verkomplizieren.

Schlägst du etwas vor, das eines der beiden Ziele schwächt, sag das
ausdrücklich.

## Umsetzung

Die Entwicklung folgt `docs/implement/plan.md` (Schritte mit Ziel, Ergebnis,
Abhängigkeiten, Abnahme und Aufwand) und `docs/implement/task.md` (einzelne
Tasks je Schritt). Beide werden aktuell gehalten, im selben Commit wie die
Arbeit selbst:

- Ist eine Task erledigt, wird sie in `task.md` abgehakt. Ist ein Schritt
  erledigt, wird sein Stand in der Übersicht von `plan.md` angepasst.
- Ändert sich eine Entscheidung, ein Ablauf oder ein Aufwand, werden Plan und
  Tasks nachgezogen. Neue Erkenntnisse werden zu neuen Tasks.
- Testergebnisse kommen nach `docs/tests/`, die Folgen für Aufbau und
  Entscheidungen in die `README.md`.

## Sprache

Mit dem Nutzer auf Deutsch sprechen. Die Arbeitsdoku (die deutsche
Langfassung der README, `docs/implement/`, `docs/tests/`, `docs/upstream/`)
ist auf Deutsch. Englisch sind Code, Kommentare und Commit-Nachrichten und,
für das öffentliche Repo, die README als Kurzfassung und die
Benutzeranleitung (`docs/guide/`; Entscheidung vom 13.12.2026, S9.1). Bis
zur Umstellung in S9.4 ist `README.md` noch die deutsche Langfassung.

## Geräte

Die eigenen Geräte, Zugänge und lokalen Pfade stehen in `CLAUDE.local.md`,
persönliche Vorgaben der Skripte (SSH-Schlüssel, Domain) in
`scripts/dev.local.env` (Vorlage `scripts/dev.env.example`). Beide sind
nicht im Repo. Privates gehört nur dorthin, nie in eingecheckte Dateien; in
der Doku stehen neutrale Beispiele (Benutzer `admin`, `example.org`).

- **Das Gerät im Alltag:** Vor Neustarts, Änderungen an der
  Boot-Konfiguration, Deinstallationen und allem, was die Wiedergabe
  unterbricht, fragen. Das gilt auch für das Umstecken der Karte. Tests
  darauf gebündelt und nur nach Absprache.
- Hardware (Display, Kabel, GPIO) nur bei ausgeschaltetem, stromlosem Gerät
  anschließen oder umstecken lassen.
- Entwickelt und vorgetestet wird in einer arm64-VM mit Debian Trixie in UTM
  auf dem Mac (ohne Emulation), mit `snd-aloop` als DAC-Ersatz. Anlegen und
  Einrichten per Skript, siehe `docs/tests/vm.md`. UTM lässt sich über
  AppleScript steuern (`osascript`).
- **pibuz ist ein fremdes Projekt** (Upstream PhilipVinc/pibuz): nicht
  ändern. Probleme in takefive lösen, Änderungen an pibuz höchstens als
  Upstream-Vorschlag beschreiben (`docs/upstream/pibuz.md`).

## Arbeitsweise

- **Datensparsamkeit ist dem Nutzer wichtig:**
  - keine Telemetrie, kein Konto, keine Daten an externe Dienste ohne Rückfrage
  - fremde Programme (pibuz, shairport-sync, nqptp) aus dem Quellcode bauen,
    Versionen festhalten, Installationsskripte vorher lesen
  - jede Verbindung nach außen, die eine Komponente aufbaut, in der README
    unter „Datenschutz“ eintragen
- Rust, Edition 2024. Vor jedem Commit `cargo fmt` und `cargo clippy`.
- Ändert sich eine Entscheidung oder kommt ein Ergebnis aus den Risiko-Tests
  dazu, die `README.md` nachziehen.
