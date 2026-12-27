# Protocol and file format

## USB serial

115200 baud, one line per message. Answers from the board start with `MP:`, followed by JSON.

| Command | Answer | Meaning |
| --- | --- | --- |
| `MP?` | `{"ev":"id","fw":2,"kind":…,"board":…}` | board and firmware |
| `SCAN` | `{"ev":"scan","pins":[…],"i2c":[…],"builtin":…}` | start the hardware test |
| | `{"ev":"pin","pin":"GP2","v":0,"t":1234}` | a pin changed (0 = pressed) |
| `PING` | | keeps the test running, otherwise it ends after 10 s |
| `END` | | end the hardware test |

Arduino sketch only:

| Command | Answer | Meaning |
| --- | --- | --- |
| `HW <n> <pins…> <e> <A B…> <profile key>` | `ok` or `error` | store the pins, `-1` = no profile key |
| `W <position> <hex>` | `ok` or `error` | write macros to EEPROM |
| | `{"ev":"key","n":0,"v":1}` | key pressed or released |
| | `{"ev":"turn","n":0,"v":-1}` | encoder turned, 1 = right |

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

- `switch`: number of the key (starting at 0) that always switches the profile, or `-1`.
- `mode`: `keys`, `text`, `media`, `macro`, `profile` or `none`.
- `codes`: USB HID codes, 224 to 231 are Ctrl, Shift, Alt and Win.
- `turns`: the action for left and for right, for each encoder.
- Text steps also contain `seq`: ready-made key presses for the keyboard layout of the PC they were saved on.
- Images are 8-bit BMP files in the size of the display.
