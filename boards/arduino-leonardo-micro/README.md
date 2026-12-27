# Arduino Leonardo, Micro and Pro Micro

These boards are USB keyboards themselves. Once saved, the pad also works without the app.

1. Open [`MacroPad/MacroPad.ino`](MacroPad/MacroPad.ino) in the [Arduino IDE](https://www.arduino.cc/en/software).
2. Under **Tools**, select the board **Arduino Leonardo** or **Arduino Micro** (also for the Pro Micro) and the port, then click **Upload**.
3. Close the serial monitor, unplug the board and plug it back in.
4. Start `MacroPad.exe` and click **Detect hardware** (the chip icon).

No additional libraries are needed. Displays are not supported.

Wiring: [example with 8 keys and 1 encoder](../../examples/arduino-pro-micro)
