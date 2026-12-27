# Arduino Uno, Nano and Mega

These boards cannot be a USB keyboard. They report key presses to the app, and the app runs the macros. It has to stay open, but can be minimized.

1. Open [`MacroPad/MacroPad.ino`](MacroPad/MacroPad.ino) in the [Arduino IDE](https://www.arduino.cc/en/software).
2. Under **Tools**, select your board and the port, then click **Upload**.
3. Close the serial monitor, unplug the board and plug it back in.
4. Start `MacroPad.exe` and click **Detect hardware** (the chip icon).

No additional libraries are needed. Displays are not supported.

Each key connects a free pin to GND, see [Connecting the hardware](../../docs/hardware.md).
