# Connecting the hardware

## What the app detects by itself

| Part | Detection |
| --- | --- |
| Board | automatically over USB |
| Keys | when pressed: an open switch is electrically invisible |
| Encoders | when turned, from the pattern of the two signals |
| OLED on the I2C bus (SSD1306) | automatically, if it has pull-up resistors (common on ready-made modules) |
| Built-in display | automatically, if CircuitPython knows it |
| SPI display (ST7789) | selected by hand: these displays do not send an answer |

## Keys

Each key connects a pin to **GND**. No resistors are needed, the firmware turns on the internal pull-ups. Key matrices with rows and columns are not supported.

## Encoders

| Encoder | Board |
| --- | --- |
| A (CLK) | free pin |
| B (DT) | free pin |
| C (GND) | GND |
| SW (push button) | free pin, counts as a normal key |
| second button pin | GND |

On modules with a `+` pin, connect it to 3.3 V (Pico, ESP32) or 5 V (Arduino running at 5 V). If the encoder works the wrong way round, use **Swap direction** in the wizard.

## Displays

One display per board is possible, and only with CircuitPython.

| ST7789 | Meaning |
| --- | --- |
| SCL / SCK / CLK | SPI clock |
| SDA / MOSI / DIN | SPI data |
| DC, CS, RST, BL | any free pins |

SCK and MOSI must be on pins that support SPI on your board. On the Pico, GP18 and GP19 are one example.
