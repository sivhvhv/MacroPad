# ESP32-S3: 9 Tasten, 2 Encoder und OLED

Für das ESP32-S3-DevKitC-1 mit CircuitPython. Angesteckt wird die Buchse mit der Beschriftung **USB**, nicht **UART**.

| Teil | Pin |
| --- | --- |
| Tasten 1 bis 8 | IO4, IO5, IO6, IO7, IO15, IO16, IO17, IO18 |
| Taste 9 (Profil wechseln) | IO21 |
| Encoder 1, A und B | IO10, IO11 |
| Encoder 2, A und B | IO12, IO13 |
| OLED SDA / SCL | IO8 / IO9 |
| OLED VCC / GND | 3V3 / GND |

Der zweite Anschluss jeder Taste und der mittlere Pin der Encoder gehen an GND. Display: SSD1306, 128×64.

`config.json` auf das Laufwerk `CIRCUITPY` kopieren und die App starten, oder alles mit **Hardware erkennen…** selbst einrichten. Beim ersten **Speichern** überträgt die App auch die Firmware.
