; vibeEmu • Super Game Boy and Super Game Boy 2
INCLUDE "io.inc"
DEF MARK_WIDTH EQU 8
DEF SGB_STARTUP EQU 1
INCLUDE "drawing.inc"

Launch:
    enable_sound
    ld hl, $9909
    ld bc, $0202
    ld a, Mark.end - Mark
    rst $08

    ; Each packet has an odd ID, a running byte sum and 14 bytes
    ; of header data. Pad beyond $014f, ignoring the cartridge code.
    ; Draw leaves D = 0. Read the first 76 bytes from $0104.
    inc d
    ld e, 4
    ld hl, $c000
    ld a, $fc
    ldh [rBGP], a
    ld a, $f1
.packet
    push af
    push hl
    ld [hli], a
    inc hl
    ld bc, $0e00
.payload
    ld a, e
    cp $50
    ld a, [de]
    jr c, .valid
    xor a
.valid
    inc de
    ld [hli], a
    add c
    ld c, a
    dec b
    jr nz, .payload
    pop hl
    inc hl
    ld [hl], c
    dec hl

    ; Reset, transmit low bit first, then a zero stop pulse.
    xor a
    ld c, a
    rst AUX_VECTOR
    ld b, 128
.bit
    rrc [hl] ; Eight rotations restore the original header byte.
    ld a, $10
    jr c, .pulse
    add a
.pulse
    rst AUX_VECTOR
    dec b
    ld a, b
    and 7
    jr nz, .bit
    inc hl
    or b
    jr nz, .bit
    ld a, $20
    rst AUX_VECTOR

    ; Give the host five VBlanks to receive each packet.
    ld b, 5
.frame
    xor a
    ldh [rIF], a
.wait
    ldh a, [rIF]
    rra
    jr nc, .wait
    dec b
    jr nz, .frame
    pop af
    add 2
    cp $fd
    jr nz, .packet

    push hl
    xor a
    ldh [rLCDC], a
    ld e, LOW(HeaderArt)
    ld hl, $9904
    ld bc, $020c
    ld a, 48
    rst $08
    ld a, 25
    ld [$9910], a
Handoff:
    ld bc, 2493
.wait
    dec bc
    ld a, b
    or c
    jr nz, .wait
    ; Draw left HL at the blank cell immediately below the map.
    ld e, [hl]
    pop hl
    ld c, $14
IF DEF(MODEL_SGB2)
    dec a
    or a
ELSE
    inc a
ENDC
    ds $fe - @, 0
    ldh [rBOOT], a
