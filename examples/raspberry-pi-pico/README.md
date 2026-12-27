# Raspberry Pi Pico: 6 keys and a color display

| Part | Pin |
| --- | --- |
| Keys 1 to 5 | GP2, GP3, GP4, GP5, GP6 |
| Key 6 (switch profile) | GP7 |
| Display SCL / SCK | GP18 |
| Display SDA / MOSI | GP19 |
| Display CS | GP17 |
| Display DC | GP16 |
| Display RST | GP20 |
| Display BL | GP21 |
| Display VCC / GND | 3V3 / GND |

The second contact of each key goes to GND. Display: ST7789, 240×135, 1.14 inch.

Copy `config.json` to the `CIRCUITPY` drive and start the app, or set everything up yourself with **Detect hardware** (the chip icon). The first **Save** also transfers the firmware.
