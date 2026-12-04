# Titelwechsel mit neuer Rate (T2.3.3)

In der Test-VM ([vm.md](vm.md)) am 4.12.2026, Kern-Stand `e6086e7`.

## Frage

Zwischen zwei Qobuz-Titeln verschiedener Rate ist eine kurze Lücke hörbar
(etwa 0,7 s, S2.2 auf dem Pi). Woraus besteht sie, und fehlt dabei der Anfang
des neuen Titels?

## Ablauf eines Titelwechsels mit neuer Rate

1. pibuz baut seinen Stream für die neue Rate komplett neu auf. Laut Log auf
   dem Pi vergehen zwischen dem Ende des alten und dem Anlegen des neuen
   Streams etwa 0,55 s. Das geschieht in pibuz.
2. Der neue Stream startet, wie jeder neue Stream, im Parkplatz.
3. Der Kern sieht ihn mit Format über `pw-dump`, setzt `clock.force-rate` und
   verschiebt ihn zum DAC. In der Messung: 11 ms vom Erscheinen bis zum
   Verschieben.

## Messung

[`tools/bitcheck/gap.py`](../../tools/bitcheck/gap.py): Eine Kopie von
`pw-cat` mit dem Namen `pibuz` spielt erst A (Ton, 44,1 kHz), dann B
(bekanntes Rauschen, 96 kHz). Der Kern hält beides für pibuz. `pw-record`
nimmt währenddessen den Monitor des DAC-Ersatzes mit 96 kHz auf.

| Ergebnis | Wert |
| --- | --- |
| Am Anfang von B fehlen | **4096 Frames = 42,7 ms** |
| Rest von B | bit-genau |
| Stille vor B | 106,7 ms (hier ohne den Neuaufbau in pibuz) |

Der Parkplatz holt sich den ersten Puffer des neuen Streams, bevor der Kern
ihn verschoben hat. Wie viel das ist, hängt vom Puffer der Quelle ab; pibuz
arbeitet mit 100 ms.

## Folgen

- Bei einem Titelwechsel mit neuer Rate: etwa 0,55 s Lücke in pibuz, dazu
  fehlen die ersten 40 bis 100 ms des neuen Titels.
- Vermutlich gilt der Verlust des ersten Puffers für jeden Stream, der neu im
  Parkplatz startet, also auch beim Start einer Quelle. Gemessen ist nur der
  Titelwechsel.
- Lückenlose Übergänge mit gleicher Rate betrifft das nicht: pibuz behält
  dabei seinen Stream.

## Entscheidung (4.12.2026)

**Hinnehmen.** Ziel 1 ist damit leicht geschwächt (die ersten Millisekunden
eines neuen Streams fehlen; bei den meisten Titeln liegt dort Stille). Die
Alternative, beim Titelwechsel kurz den DAC als Standard-Sink zu setzen,
hätte den Kern komplizierter gemacht (Ziel 2), nur den Titelwechsel
abgedeckt und ein kurzes Fenster zum Mischen geöffnet (Ziel 1). Dazu ein
Hinweis an pibuz ([upstream/pibuz.md](../upstream/pibuz.md)): Die Rate ohne
neuen Stream zu wechseln, würde Lücke und Verlust beim Titelwechsel beheben.
