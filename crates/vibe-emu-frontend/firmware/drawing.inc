; A single code slot and two adjacent restart vectors. DMG0 skips the
; registered symbol, so its wait and row helpers can start earlier.
DEF AUX_VECTOR EQU $30 - 8 * DEF(MODEL_DMG0)
DEF ROW_VECTOR EQU AUX_VECTOR + 8

SECTION "Reset", ROM0[$0000]
Start:
    ld sp, $fffe
    ld de, Mark
    jr Launch

; HL is the top-left map cell, BC its dimensions, A the input byte count.
; This layout puts the draw routine and the pixel expander on RST vectors.
Draw:
    ASSERT Draw == $08
    push hl
    push bc
    ld b, a
    xor a
IF DEF(SGB_STARTUP)
    ; The unused second background map is already clear at power-on
    ; in vibeEmu. End the two sweeps here to phase the divider with
    ; the adapter transfer without a third, independent delay loop.
    ld hl, $9c56
ELSE
    ld hl, $9fff
ENDC
.clear
    ld [hld], a
    bit 7, h
    jr nz, .clear
    ld hl, $8010
.byte
    ld a, [de]
    inc de
    ld c, a
    rst ROW_VECTOR
    rst ROW_VECTOR
    dec b
    jr nz, .byte
IF !DEF(MODEL_DMG0)
    ; The header uses 24 doubled tiles, then an eight-pixel symbol.
    ; The same copy writes an unused tile after the animation artwork.
    ld de, Symbol
    ld b, 8
.symbol
    ld a, [de]
    inc e
    ld [hli], a
    inc l
    dec b
    jr nz, .symbol
ENDC
    pop bc
    pop hl
    jr Map

    ds AUX_VECTOR - @, 0
IF DEF(SGB_STARTUP)
Pulse:
    ldh [c], a
    ld a, $30
    ldh [c], a
    ret
ELSE
; 48 + 28 × BC dots including the register load, RST and RET.
Delay:
    dec bc
    ld a, b
    or c
    jr nz, Delay
    inc hl
    ret
ENDC

    ds ROW_VECTOR - @, 0
INCLUDE "pixels.inc"

; Draw B rows of C consecutive tiles, stepping over the hidden columns.
Map:
    ld a, 1
    ld e, 32
.row
    push hl
    ld d, c
.tile
    ld [hli], a
    inc a
    dec d
    jr nz, .tile
    pop hl
    add hl, de
    dec b
    jr nz, .row
IF DEF(SGB_STARTUP)
    start_lcd
    ret z ; The row counter just reached zero. Four extra dots for the host.
ELSE
    ret
ENDC

IF !DEF(MODEL_DMG0)
Symbol: db $3c, $42, $b9, $a5, $b9, $a5, $42, $3c
ENDC
INCLUDE "mark.inc"
