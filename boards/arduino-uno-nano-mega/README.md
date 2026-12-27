# Arduino Uno, Nano und Mega

Diese Boards können keine USB-Tastatur sein. Sie melden die Tasten an die App, und die App führt die Makros aus. Sie muss dafür laufen, darf aber minimiert sein.

1. [`MacroPad/MacroPad.ino`](MacroPad/MacroPad.ino) in der [Arduino IDE](https://www.arduino.cc/en/software) öffnen.
2. Unter **Werkzeuge** dein Board und den Port wählen, dann **Hochladen**.
3. Den seriellen Monitor schließen und das Board kurz ab- und wieder anstecken.
4. `MacroPad.exe` starten und auf **Hardware erkennen…** klicken.

Zusätzliche Bibliotheken sind nicht nötig. Displays werden nicht unterstützt.

Jede Taste verbindet einen freien Pin mit GND, siehe [Hardware anschließen](../../docs/hardware.md).
