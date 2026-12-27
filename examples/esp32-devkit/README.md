# ESP32 DevKit V1: 4 keys and 1 encoder

The classic ESP32 cannot be a USB keyboard. It reports key presses to the app, and the app runs the macros on the PC. It has to stay open, but can be minimized. Arduino Uno, Nano and Mega work the same way, just with different pins.

| Part | Pin |
| --- | --- |
| Keys 1 to 4 | 18, 19, 21, 22 |
| Encoder A and B | 25, 26 |
| Encoder button (becomes key 5) | 27 |

The second contact of each key and the middle pin of the encoder go to GND. Pins 34 to 39 have no pull-ups and cannot be used.

1. Install the [package for the classic ESP32](../../boards/esp32).
2. Start the app and click **Detect hardware** (the chip icon).
3. Press keys 1 to 4, turn the encoder to the right, then press the encoder.
4. Set up the actions and click **Save**.
