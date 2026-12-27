**The App is Vibecoded**

# MacroPad

Eine Windows-App und Firmware für selbst gebaute Makro-Tastaturen mit Raspberry Pi Pico, ESP32 oder Arduino. Du steckst das Board an, die App erkennt es, und du stellst Tasten, Encoder und Bilder per Klick ein.

![MacroPad-App im Dark Mode](docs/images/app-dunkel.png)

## Funktionen

- **Board-Erkennung:** Die App erkennt das Board über USB und zeigt nur die Teile an, die es hat.
- **Hardware-Assistent:** Jede Taste einmal drücken, jeden Encoder drehen, fertig. OLEDs am I2C-Bus und eingebaute Displays werden automatisch gefunden.
- **Aktionen:** Tastenkombinationen, Text, Medientasten und Makros mit mehreren Schritten und Pausen, je Taste und je Drehrichtung.
- **Bilder:** Fotos hineinziehen, zuschneiden und zoomen. Die App wandelt sie in Größe und Farben des Displays um.
- **Profile:** Beliebig viele, umschaltbar mit einer Taste oder einem Encoder.
- **Rückgängig:** Der Pfeil oben oder Strg+Z nimmt die letzte Änderung zurück. **Zurücksetzen** stellt eine Taste wieder so ein, wie sie zuletzt gespeichert wurde.
- **Dark Mode:** Die Auswahl bleibt gespeichert.

## Unterstützte Boards

| Board | Fertiges Paket | Firmware | Display | Ohne App nutzbar |
| --- | --- | --- | --- | --- |
| Raspberry Pi Pico, Pico W, Pico 2 und andere RP2040/RP2350 | [raspberry-pi-pico](boards/raspberry-pi-pico) | CircuitPython | ja | ja |
| ESP32-S2, ESP32-S3 | [esp32-s2-s3](boards/esp32-s2-s3) | CircuitPython | ja | ja |
| Arduino Leonardo, Micro, Pro Micro (ATmega32U4) | [arduino-leonardo-micro](boards/arduino-leonardo-micro) | Arduino-Sketch | nein | ja |
| Arduino Uno, Nano, Mega | [arduino-uno-nano-mega](boards/arduino-uno-nano-mega) | Arduino-Sketch | nein | nein |
| ESP32 (klassisch, z. B. DevKit V1) | [esp32](boards/esp32) | Arduino-Sketch | nein | nein |

Uno, Nano, Mega und der klassische ESP32 können technisch keine USB-Tastatur sein. Sie melden die Tasten an die App, und die App führt die Makros auf dem PC aus. Dafür muss sie laufen.

### Teststand

| Teil | Stand |
| --- | --- |
| Raspberry Pi Pico mit ST7789 240×135 | Firmware, Paket, Verbindung und Pin-Suche auf echter Hardware geprüft |
| Encoder | Logik auf dem Pico geprüft, noch nicht mit echtem Encoder |
| ESP32-S3, OLED, andere Displaygrößen | noch nicht auf echter Hardware geprüft |
| Arduino (Uno, Nano, Mega, Leonardo, Micro) und klassischer ESP32 | Sketch kompiliert fehlerfrei, noch nicht auf echter Hardware geprüft |

## Loslegen

1. **Board vorbereiten:** Im Ordner [`boards/`](boards) dein Board öffnen und der kurzen Anleitung folgen. Dort liegen genau die Dateien, die es braucht.
2. **App bauen**, siehe unten. Danach liegt `MacroPad.exe` im Hauptordner.
3. **`MacroPad.exe` starten** und auf **Hardware erkennen…** klicken.
4. Tasten belegen und auf **Speichern** klicken.

## App bauen

Braucht Windows 10 oder 11 und [Rust](https://rustup.rs). Einmalig:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu --component llvm-tools
rustup default stable-x86_64-pc-windows-gnu
```

Bauen, und bei Bedarf testen (ohne angeschlossenes Board):

```powershell
powershell -ExecutionPolicy Bypass -File app\build.ps1
powershell -ExecutionPolicy Bypass -File app\build.ps1 test
```

## Beispiele

| Beispiel | Aufbau |
| --- | --- |
| [Raspberry Pi Pico](examples/raspberry-pi-pico) | 6 Tasten, Farbdisplay |
| [ESP32-S3](examples/esp32-s3) | 9 Tasten, 2 Encoder, OLED |
| [Arduino Pro Micro](examples/arduino-pro-micro) | 8 Tasten, 1 Encoder |
| [ESP32 DevKit](examples/esp32-devkit) | 4 Tasten, 1 Encoder, über die App |

## Aufbau des Projekts

```text
app/                       Windows-App (Rust), Tests und Build-Skript
boards/                    Fertige Pakete für jedes Board
firmware/circuitpython/    Firmware für Pico und ESP32-S2/S3
firmware/arduino/          Sketch für Arduino und klassischen ESP32
examples/                  Verdrahtung und fertige Konfigurationen
docs/                      Hardware und Protokoll
```

Mehr dazu: [Hardware anschließen](docs/hardware.md) · [Protokoll und Dateiformat](docs/protokoll.md)

## Lizenz

[MIT](LICENSE). Die Pakete in `boards/` enthalten Bibliotheken von Adafruit, ebenfalls MIT: [LIZENZEN.txt](boards/LIZENZEN.txt).
