# Fertige Pakete für jedes Board

Jeder Ordner enthält nur die Dateien, die das Board für die MacroPad-App braucht.

| Ordner | Boards | So kommt es drauf |
| --- | --- | --- |
| [raspberry-pi-pico](raspberry-pi-pico) | Pico, Pico W, Pico 2 und andere mit RP2040/RP2350 | Dateien kopieren |
| [esp32-s2-s3](esp32-s2-s3) | ESP32-S2, ESP32-S3 | Dateien kopieren |
| [arduino-leonardo-micro](arduino-leonardo-micro) | Leonardo, Micro, Pro Micro (ATmega32U4) | mit der Arduino IDE hochladen |
| [arduino-uno-nano-mega](arduino-uno-nano-mega) | Uno, Nano, Mega | mit der Arduino IDE hochladen |
| [esp32](esp32) | klassischer ESP32, z. B. DevKit V1 | mit der Arduino IDE hochladen |

Tasten, Bilder und Makros sind nicht dabei. Die stellst du danach in der App ein.

Die Pakete sind Kopien aus [`firmware/`](../firmware). Nach Änderungen dort `boards\update.ps1` ausführen. Lizenzen der enthaltenen Bibliotheken: [LIZENZEN.txt](LIZENZEN.txt).
