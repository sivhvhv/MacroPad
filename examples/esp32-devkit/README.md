# ESP32 DevKit V1: 4 Tasten und 1 Encoder

Der klassische ESP32 kann keine USB-Tastatur sein. Er meldet die Tasten an die App, und die App führt die Makros auf dem PC aus. Sie muss dafür laufen, darf aber minimiert sein. Arduino Uno, Nano und Mega funktionieren genauso, nur mit anderen Pins.

| Teil | Pin |
| --- | --- |
| Tasten 1 bis 4 | 18, 19, 21, 22 |
| Encoder A und B | 25, 26 |
| Encoder-Taster (wird Taste 5) | 27 |

Der zweite Anschluss jeder Taste und der mittlere Pin des Encoders gehen an GND. Die Pins 34 bis 39 haben keine Pull-ups und sind nicht nutzbar.

1. [`MacroPad.ino`](../../firmware/arduino/MacroPad/MacroPad.ino) in der Arduino IDE öffnen, Board **ESP32 Dev Module** wählen und hochladen.
2. App starten und auf **Hardware erkennen…** klicken.
3. Tasten 1 bis 4 drücken, Encoder nach rechts drehen, dann den Encoder drücken.
4. Aktionen einstellen und auf **Speichern** klicken.
