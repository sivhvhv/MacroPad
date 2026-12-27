# Raspberry Pi Pico

For Pico, Pico W, Pico 2 and other boards with RP2040 or RP2350.

1. Download [CircuitPython 10](https://circuitpython.org/downloads) for your board.
2. Hold down **BOOTSEL**, plug in the board and drag the `.uf2` file onto the new drive. The `CIRCUITPY` drive then appears.
3. Copy the **contents** of the [`CIRCUITPY`](CIRCUITPY) folder to this drive and replace existing files.
4. Start `MacroPad.exe` and click **Detect hardware** (the chip icon).

If there was already something on the board, back it up first: `code.py` will be overwritten.

Wiring: [example with 6 keys and a color display](../../examples/raspberry-pi-pico)
