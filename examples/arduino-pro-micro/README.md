# Arduino Pro Micro: 8 keys and 1 encoder

The same applies to Leonardo and Micro. These boards are USB keyboards themselves: once saved, the pad also works without the app. The macros are stored in EEPROM, which has room for 984 bytes. One character of text takes 2 bytes.

| Part | Pin |
| --- | --- |
| Keys 1 to 8 | 2, 3, 4, 5, 6, 7, 8, 9 |
| Encoder A and B | 10, 16 |
| Encoder button (becomes key 9) | 14 |

The second contact of each key and the middle pin of the encoder go to GND.

1. Install the [package for Leonardo and Micro](../../boards/arduino-leonardo-micro).
2. Start the app and click **Detect hardware** (the chip icon).
3. Press keys 1 to 8, turn the encoder to the right, then press the encoder.
4. Set up the actions and click **Save**.
