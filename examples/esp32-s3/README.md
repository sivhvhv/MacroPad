# ESP32-S3: 9 keys, 2 encoders and an OLED

For the ESP32-S3-DevKitC-1 with CircuitPython. Use the port labeled **USB**, not **UART**.

| Part | Pin |
| --- | --- |
| Keys 1 to 8 | IO4, IO5, IO6, IO7, IO15, IO16, IO17, IO18 |
| Key 9 (switch profile) | IO21 |
| Encoder 1, A and B | IO10, IO11 |
| Encoder 2, A and B | IO12, IO13 |
| OLED SDA / SCL | IO8 / IO9 |
| OLED VCC / GND | 3V3 / GND |

The second contact of each key and the middle pin of the encoders go to GND. Display: SSD1306, 128×64.

Copy `config.json` to the `CIRCUITPY` drive and start the app, or set everything up yourself with **Detect hardware** (the chip icon). The first **Save** also transfers the firmware.
