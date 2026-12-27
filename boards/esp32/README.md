# ESP32 (klassisch, z. B. DevKit V1)

Der klassische ESP32 kann keine USB-Tastatur sein. Er meldet die Tasten an die App, und die App führt die Makros aus. Sie muss dafür laufen, darf aber minimiert sein. Für ESP32-S2 und ESP32-S3 gibt es ein [eigenes Paket](../esp32-s2-s3).

1. In der [Arduino IDE](https://www.arduino.cc/en/software) im **Boardverwalter** das Paket **esp32** von Espressif installieren.
2. [`MacroPad/MacroPad.ino`](MacroPad/MacroPad.ino) öffnen.
3. Unter **Werkzeuge** das Board **ESP32 Dev Module** und den Port wählen, dann **Hochladen**.
4. Den seriellen Monitor schließen und das Board kurz ab- und wieder anstecken.
5. `MacroPad.exe` starten und auf **Hardware erkennen…** klicken.

Zusätzliche Bibliotheken sind nicht nötig. Displays werden nicht unterstützt.

Verdrahtung: [Beispiel mit 4 Tasten und 1 Encoder](../../examples/esp32-devkit)
