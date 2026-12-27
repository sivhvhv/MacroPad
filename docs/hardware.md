# Hardware anschließen

## Was die App selbst erkennt

| Teil | Erkennung |
| --- | --- |
| Board | automatisch über USB |
| Tasten | beim Drücken: Eine offene Taste ist elektrisch nicht sichtbar |
| Encoder | beim Drehen, am Muster der beiden Signale |
| OLED am I2C-Bus (SSD1306) | automatisch, wenn es Pull-up-Widerstände hat (bei fertigen Modulen üblich) |
| Eingebautes Display | automatisch, wenn CircuitPython es kennt |
| SPI-Display (ST7789) | Auswahl von Hand: Diese Displays senden keine Antwort |

## Tasten

Jede Taste verbindet einen Pin mit **GND**. Widerstände sind nicht nötig, die Firmware schaltet die internen Pull-ups ein. Tastenmatrizen mit Zeilen und Spalten werden nicht unterstützt.

## Encoder

| Encoder | Board |
| --- | --- |
| A (CLK) | freier Pin |
| B (DT) | freier Pin |
| C (GND) | GND |
| SW (Taster) | freier Pin, zählt als normale Taste |
| zweiter Taster-Pin | GND |

Bei Modulen mit `+` kommt dieser Pin an 3,3 V (Pico, ESP32) oder 5 V (Arduino mit 5 V). Reagiert der Encoder verkehrt herum, hilft im Assistenten **Richtung tauschen**.

## Displays

Pro Board ist ein Display möglich, und nur mit CircuitPython.

| ST7789 | Bedeutung |
| --- | --- |
| SCL / SCK / CLK | SPI-Takt |
| SDA / MOSI / DIN | SPI-Daten |
| DC, CS, RST, BL | beliebige freie Pins |

SCK und MOSI müssen auf Pins liegen, die auf dem Board SPI können. Beim Pico sind das zum Beispiel GP18 und GP19.
