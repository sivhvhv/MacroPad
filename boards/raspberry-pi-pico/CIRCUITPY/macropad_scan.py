# Hardware-Test für die MacroPad-App: findet I2C-Geräte und meldet jede
# Änderung an einem freien Pin. Alle Pins sind dabei nur Eingänge.

import time

import board
import busio
import digitalio
import microcontroller
import supervisor

# Pins mit fester Aufgabe auf dem Board.
RESERVED = ("LED", "NEOPIXEL", "DOTSTAR", "VBUS", "VOLTAGE", "SMPS", "BATTERY", "USB",
            "FLASH", "PSRAM", "TFT", "LCD", "DISPLAY", "EPD", "POWER", "CYW", "WL_")
TIMEOUT = 10  # Sekunden ohne Nachricht der App, dann beendet sich der Test


def usable_pins():
    """Liefert [(Name, Pin)] ohne doppelte Namen und ohne reservierte Pins."""
    groups = []
    for name in dir(board):
        pin = getattr(board, name)
        if not isinstance(pin, microcontroller.Pin):
            continue
        for group in groups:
            if group[0] is pin:
                group[1].append(name)
                break
        else:
            groups.append((pin, [name]))
    result = []
    for pin, names in groups:
        if any(word in name.upper() for name in names for word in RESERVED):
            continue
        # "GP26" ist verständlicher als "A0" oder "GP26_A0".
        plain = [n for n in names if n.lstrip("GPIOD").isdigit()]
        result.append(((plain or names)[0], pin))
    result.sort(key=lambda item: (len(item[0]), item[0]))
    return result


def pulled_up(pin):
    """I2C-Leitungen haben Widerstände nach Plus und bleiben trotz Pull-down an."""
    try:
        with digitalio.DigitalInOut(pin) as io:
            io.switch_to_input(digitalio.Pull.DOWN)
            time.sleep(0.002)
            return io.value
    except (ValueError, RuntimeError):
        return False


def find_i2c(pins):
    lines = [item for item in pins if pulled_up(item[1])][:6]
    found = []
    for sda_name, sda in lines:
        for scl_name, scl in lines:
            if sda is scl:
                continue
            try:
                with busio.I2C(scl, sda) as i2c:
                    while not i2c.try_lock():
                        pass
                    addresses = i2c.scan()
                    i2c.unlock()
            except (ValueError, RuntimeError, OSError):
                continue
            # Vertauschte Leitungen liefern nichts oder scheinbar alles.
            if addresses and len(addresses) < 20:
                found.append({"sda": sda_name, "scl": scl_name, "addresses": addresses})
    return found


def run(send, read_command):
    pins = usable_pins()
    i2c = find_i2c(pins)
    inputs = []
    for name, pin in pins:
        try:
            io = digitalio.DigitalInOut(pin)
            io.switch_to_input(digitalio.Pull.UP)
            inputs.append([name, io, True])
        except (ValueError, RuntimeError):
            pass  # vom System belegt
    time.sleep(0.005)
    for item in inputs:
        item[2] = item[1].value

    screen = getattr(board, "DISPLAY", None)
    send({
        "ev": "scan", "pins": [item[0] for item in inputs], "i2c": i2c,
        "builtin": [screen.width, screen.height] if screen else None,
    })

    last_message = time.monotonic()
    while time.monotonic() - last_message < TIMEOUT:
        command = read_command()
        if command:
            last_message = time.monotonic()
            if command == "END":
                break
        for item in inputs:
            value = item[1].value
            if value != item[2]:
                item[2] = value
                send({"ev": "pin", "pin": item[0], "v": int(value), "t": supervisor.ticks_ms()})
    for item in inputs:
        item[1].deinit()
