# ESP32-S2 und ESP32-S3

1. Auf [circuitpython.org/downloads](https://circuitpython.org/downloads) dein Board suchen und CircuitPython 10 nach der Anleitung dort installieren. Danach erscheint das Laufwerk `CIRCUITPY`.
2. Den **Inhalt** des Ordners [`CIRCUITPY`](CIRCUITPY) auf dieses Laufwerk kopieren und vorhandene Dateien ersetzen.
3. `MacroPad.exe` starten und auf **Hardware erkennen…** klicken.

Hat das Board zwei USB-Buchsen, nimm die mit der Beschriftung **USB**, nicht **UART**. War auf dem Board schon etwas drauf, sichere es vorher: `code.py` wird überschrieben.

Verdrahtung: [Beispiel mit 9 Tasten, 2 Encodern und OLED](../../examples/esp32-s3)
