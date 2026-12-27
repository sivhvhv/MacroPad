# Protokoll und Dateiformat

## USB-Seriell

115200 Baud, eine Zeile je Nachricht. Antworten des Boards beginnen mit `MP:`, danach folgt JSON.

| Befehl | Antwort | Bedeutung |
| --- | --- | --- |
| `MP?` | `{"ev":"id","fw":2,"kind":…,"board":…}` | Board und Firmware |
| `SCAN` | `{"ev":"scan","pins":[…],"i2c":[…],"builtin":…}` | Hardware-Test starten |
| | `{"ev":"pin","pin":"GP2","v":0,"t":1234}` | Pin hat sich geändert (0 = gedrückt) |
| `PING` | | hält den Test am Laufen, sonst endet er nach 10 s |
| `END` | | Hardware-Test beenden |

Nur Arduino-Sketch:

| Befehl | Antwort | Bedeutung |
| --- | --- | --- |
| `HW <n> <Pins…> <e> <A B…> <Profil-Taste>` | `ok` oder `error` | Pins speichern, `-1` = keine Profil-Taste |
| `W <Position> <Hex>` | `ok` oder `error` | Makros ins EEPROM schreiben |
| | `{"ev":"key","n":0,"v":1}` | Taste gedrückt oder losgelassen |
| | `{"ev":"turn","n":0,"v":-1}` | Encoder gedreht, 1 = rechts |

## config.json (CircuitPython)

```json
{
  "version": 2,
  "hardware": {
    "keys": ["GP2", "GP3"],
    "switch": 1,
    "encoders": [{ "a": "GP10", "b": "GP11" }],
    "display": null
  },
  "profiles": [
    {
      "name": "Standard",
      "image": "",
      "keys": [{ "label": "", "mode": "keys", "steps": [{ "t": "keys", "codes": [224, 6] }] }],
      "turns": [[{ "mode": "media", "steps": [{ "t": "media", "code": 234 }] },
                 { "mode": "media", "steps": [{ "t": "media", "code": 233 }] }]]
    }
  ]
}
```

- `switch`: Nummer der Taste (ab 0), die immer das Profil wechselt, oder `-1`.
- `mode`: `keys`, `text`, `media`, `macro`, `profile` oder `none`.
- `codes`: USB-HID-Codes, 224 bis 231 sind Strg, Umschalt, Alt und Win.
- `turns`: je Encoder die Aktion für links und für rechts.
- Textschritte enthalten zusätzlich `seq`: fertige Tastendrücke für das Tastaturlayout des PCs, auf dem gespeichert wurde.
- Bilder sind BMP-Dateien mit 8 Bit in der Größe des Displays.
