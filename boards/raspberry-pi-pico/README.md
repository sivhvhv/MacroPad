# Raspberry Pi Pico

Für Pico, Pico W, Pico 2 und andere Boards mit RP2040 oder RP2350.

1. [CircuitPython 10](https://circuitpython.org/downloads) für dein Board herunterladen.
2. **BOOTSEL** gedrückt halten, Board anstecken und die `.uf2`-Datei auf das neue Laufwerk ziehen. Danach erscheint das Laufwerk `CIRCUITPY`.
3. Den **Inhalt** des Ordners [`CIRCUITPY`](CIRCUITPY) auf dieses Laufwerk kopieren und vorhandene Dateien ersetzen.
4. `MacroPad.exe` starten und auf **Hardware erkennen…** klicken.

War auf dem Board schon etwas drauf, sichere es vorher: `code.py` wird überschrieben.

Verdrahtung: [Beispiel mit 6 Tasten und Farbdisplay](../../examples/raspberry-pi-pico)
