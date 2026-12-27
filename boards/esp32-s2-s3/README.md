# ESP32-S2 and ESP32-S3

1. Find your board on [circuitpython.org/downloads](https://circuitpython.org/downloads) and install CircuitPython 10 by following the instructions there. The `CIRCUITPY` drive then appears.
2. Copy the **contents** of the [`CIRCUITPY`](CIRCUITPY) folder to this drive and replace existing files.
3. Start `MacroPad.exe` and click **Detect hardware** (the chip icon).

If the board has two USB ports, use the one labeled **USB**, not **UART**. If there was already something on the board, back it up first: `code.py` will be overwritten.

Wiring: [example with 9 keys, 2 encoders and an OLED](../../examples/esp32-s3)
