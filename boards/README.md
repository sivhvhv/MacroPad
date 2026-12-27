# Ready-made packages for each board

Each folder contains only the files the board needs to work with the MacroPad app.

| Folder | Boards | How to install |
| --- | --- | --- |
| [raspberry-pi-pico](raspberry-pi-pico) | Pico, Pico W, Pico 2 and others with RP2040/RP2350 | copy the files |
| [esp32-s2-s3](esp32-s2-s3) | ESP32-S2, ESP32-S3 | copy the files |
| [arduino-leonardo-micro](arduino-leonardo-micro) | Leonardo, Micro, Pro Micro (ATmega32U4) | upload with the Arduino IDE |
| [arduino-uno-nano-mega](arduino-uno-nano-mega) | Uno, Nano, Mega | upload with the Arduino IDE |
| [esp32](esp32) | classic ESP32, e.g. DevKit V1 | upload with the Arduino IDE |

Keys, images and macros are not included. You set them up in the app afterwards.

The packages are copies from [`firmware/`](../firmware). Run `boards\update.ps1` after changing anything there. Licenses of the included libraries: [LICENSES.txt](LICENSES.txt).
