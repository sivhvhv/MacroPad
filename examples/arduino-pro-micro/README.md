# Arduino Pro Micro: 8 Tasten und 1 Encoder

Gilt genauso für Leonardo und Micro. Diese Boards sind selbst eine USB-Tastatur: Nach dem Speichern läuft das Pad auch ohne App. Die Makros liegen im EEPROM, dort ist Platz für 984 Bytes. Ein Zeichen Text braucht 2 Bytes.

| Teil | Pin |
| --- | --- |
| Tasten 1 bis 8 | 2, 3, 4, 5, 6, 7, 8, 9 |
| Encoder A und B | 10, 16 |
| Encoder-Taster (wird Taste 9) | 14 |

Der zweite Anschluss jeder Taste und der mittlere Pin des Encoders gehen an GND.

1. [`MacroPad.ino`](../../firmware/arduino/MacroPad/MacroPad.ino) in der Arduino IDE öffnen, Board **Arduino Leonardo** oder **Arduino Micro** wählen und hochladen.
2. App starten und auf **Hardware erkennen…** klicken.
3. Tasten 1 bis 8 drücken, Encoder nach rechts drehen, dann den Encoder drücken.
4. Aktionen einstellen und auf **Speichern** klicken.
