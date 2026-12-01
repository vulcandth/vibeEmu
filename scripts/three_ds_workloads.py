"""Deterministic active-low inputs for the pinned Polished Crystal debug ROM."""

def room_buttons(frame):
    if frame < 3000:
        return 0x7f if frame % 120 < 2 else 0xff
    if frame < 6000:
        return 0x7f if frame % 600 < 2 else 0xef if frame % 30 < 2 else 0xff
    if frame < 6120:
        return 0x7f if frame < 6006 else 0xff
    return (0xfe, 0xf7, 0xfd, 0xfb)[(frame - 6120) // 90 % 4]


OUTDOOR_WARMUP = 9000
OUTDOOR_CHECKPOINTS = {
    'upstairs': 6240,
    'downstairs': 6458,
    'mom_dialogue': 6872,
    'outside': 8992,
    'walking_west': 9600,
    'walking_town': 10200,
}


def outdoor_input(length):
    """Walk downstairs, talk to Mom, exit, then walk around New Bark Town.

    The debug ROM shortens Mom's introduction to a debug-radio reminder.
    Captured checkpoints establish the route; this does not manipulate game
    memory, skip boot/setup, or load a save. Other ROMs need their own route.
    """
    data = bytearray(room_buttons(f) if f < 6120 else 0xff for f in range(6240))
    # Staircase, then approach Mom from the right of the table.
    for button, frames in [
        (0xfe, 64), (0xff, 30), (0xfb, 64), (0xff, 60),
        (0xfd, 16), (0xf7, 16), (0xff, 30),
        (0xf7, 16), (0xfd, 8), (0xef, 2), (0xff, 90),
        (0xfe, 8), (0xff, 60),
        (0xf7, 8), (0xfd, 8), (0xff, 30), (0xef, 2), (0xff, 120),
    ]:
        data.extend([button] * frames)
    assert len(data) == OUTDOOR_CHECKPOINTS['mom_dialogue']
    # Advance dialogue/configuration with distinct A presses and releases.
    data.extend(0xef if i % 60 < 2 else 0xff for i in range(1800))
    for button, frames in [
        (0xf7, 16), (0xfd, 16), (0xf7, 16), (0xff, 120),
        (0xf7, 32), (0xff, 128),
    ]:
        data.extend([button] * frames)
    assert len(data) == OUTDOOR_WARMUP
    # Walking around town exercises scrolling, buildings, animated tiles and
    # NPCs. Collisions/NPC movement remain normal deterministic game behavior.
    cycle = bytes([0xfd] * 48 + [0xf7] * 32 + [0xfe] * 48 + [0xfb] * 32)
    if length > len(data):
        data.extend((cycle * ((length - len(data) + len(cycle) - 1) // len(cycle)))[:length - len(data)])
    return bytes(data[:length])
