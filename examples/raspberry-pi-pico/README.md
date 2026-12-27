# Raspberry Pi Pico: 6 Tasten und Farbdisplay

| Teil | Pin |
| --- | --- |
| Tasten 1 bis 5 | GP2, GP3, GP4, GP5, GP6 |
| Taste 6 (Profil wechseln) | GP7 |
| Display SCL / SCK | GP18 |
| Display SDA / MOSI | GP19 |
| Display CS | GP17 |
| Display DC | GP16 |
| Display RST | GP20 |
| Display BL | GP21 |
| Display VCC / GND | 3V3 / GND |

Der zweite Anschluss jeder Taste geht an GND. Display: ST7789, 240×135, 1,14 Zoll.

`config.json` auf das Laufwerk `CIRCUITPY` kopieren und die App starten, oder alles mit **Hardware erkennen…** selbst einrichten. Beim ersten **Speichern** überträgt die App auch die Firmware.
