**The App is Vibecoded**

# MacroPad

A Windows app and firmware for DIY macro keyboards built with a Raspberry Pi Pico, ESP32 or Arduino. Plug in the board, the app recognizes it, and you set up keys, encoders and images with a few clicks.

![MacroPad app in Dark Mode](docs/images/app-dark.png)

## Features

- **Board detection:** The app recognizes the board over USB and only shows the parts it has.
- **Hardware wizard:** Press every key once, turn every encoder, done. OLEDs on the I2C bus and built-in displays are found automatically.
- **Actions:** Key combinations, text, media keys and macros with several steps and pauses, for each key and each encoder direction.
- **Images:** Drop in photos, crop and zoom them. The app converts them to the size and colors of the display.
- **Profiles:** As many as you like, switched with a key or an encoder.
- **Undo:** The arrow at the top or Ctrl+Z takes back the last change. **Reset** sets a key back to how it was last saved.
- **Dark Mode:** Your choice is remembered.
- **Autostart:** Starts with Windows, minimized in the taskbar. If you move `MacroPad.exe`, switch it on again.

## Supported boards

| Board | Ready-made package | Firmware | Display | Works without the app |
| --- | --- | --- | --- | --- |
| Raspberry Pi Pico, Pico W, Pico 2 and other RP2040/RP2350 | [raspberry-pi-pico](boards/raspberry-pi-pico) | CircuitPython | yes | yes |
| ESP32-S2, ESP32-S3 | [esp32-s2-s3](boards/esp32-s2-s3) | CircuitPython | yes | yes |
| Arduino Leonardo, Micro, Pro Micro (ATmega32U4) | [arduino-leonardo-micro](boards/arduino-leonardo-micro) | Arduino sketch | no | yes |
| Arduino Uno, Nano, Mega | [arduino-uno-nano-mega](boards/arduino-uno-nano-mega) | Arduino sketch | no | no |
| ESP32 (classic, e.g. DevKit V1) | [esp32](boards/esp32) | Arduino sketch | no | no |

Uno, Nano, Mega and the classic ESP32 cannot act as a USB keyboard. They report key presses to the app, and the app runs the macros on the PC, so it has to stay open.

### What has been tested

| Part | Status |
| --- | --- |
| Raspberry Pi Pico with ST7789 240×135 | Firmware, package, connection and pin detection tested on real hardware |
| Encoders | Logic tested on the Pico, not yet with a real encoder |
| ESP32-S3, OLED, other display sizes | Not yet tested on real hardware |
| Arduino (Uno, Nano, Mega, Leonardo, Micro) and classic ESP32 | Sketch compiles without errors, not yet tested on real hardware |

## Getting started

1. **Prepare the board:** Open your board in the [`boards/`](boards) folder and follow the short guide. It contains exactly the files the board needs.
2. **Build the app**, see below. `MacroPad.exe` is then in the main folder.
3. **Start `MacroPad.exe`** and click **Detect hardware** (the chip icon).
4. Set up your keys and click **Save**.

## Building the app

Requires Windows 10 or 11 and [Rust](https://rustup.rs). Once:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu --component llvm-tools
rustup default stable-x86_64-pc-windows-gnu
```

Build, and test if you like (no board needed):

```powershell
powershell -ExecutionPolicy Bypass -File app\build.ps1
powershell -ExecutionPolicy Bypass -File app\build.ps1 test
```

## Examples

| Example | Setup |
| --- | --- |
| [Raspberry Pi Pico](examples/raspberry-pi-pico) | 6 keys, color display |
| [ESP32-S3](examples/esp32-s3) | 9 keys, 2 encoders, OLED |
| [Arduino Pro Micro](examples/arduino-pro-micro) | 8 keys, 1 encoder |
| [ESP32 DevKit](examples/esp32-devkit) | 4 keys, 1 encoder, through the app |

## Project structure

```text
app/                       Windows app (Rust), tests and build script
boards/                    Ready-made packages for each board
firmware/circuitpython/    Firmware for Pico and ESP32-S2/S3
firmware/arduino/          Sketch for Arduino and classic ESP32
examples/                  Wiring and ready-made configurations
docs/                      Hardware and protocol
```

More: [Connecting the hardware](docs/hardware.md) · [Protocol and file format](docs/protocol.md)

## License

[MIT](LICENSE). The packages in `boards/` contain libraries by Adafruit, also MIT: [LICENSES.txt](boards/LICENSES.txt).
