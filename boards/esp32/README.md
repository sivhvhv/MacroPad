# ESP32 (classic, e.g. DevKit V1)

The classic ESP32 cannot be a USB keyboard. It reports key presses to the app, and the app runs the macros. It has to stay open, but can be minimized. There is a [separate package](../esp32-s2-s3) for ESP32-S2 and ESP32-S3.

1. In the [Arduino IDE](https://www.arduino.cc/en/software), install the **esp32** package by Espressif in the **Boards Manager**.
2. Open [`MacroPad/MacroPad.ino`](MacroPad/MacroPad.ino).
3. Under **Tools**, select the board **ESP32 Dev Module** and the port, then click **Upload**.
4. Close the serial monitor, unplug the board and plug it back in.
5. Start `MacroPad.exe` and click **Detect hardware** (the chip icon).

No additional libraries are needed. Displays are not supported.

Wiring: [example with 4 keys and 1 encoder](../../examples/esp32-devkit)
