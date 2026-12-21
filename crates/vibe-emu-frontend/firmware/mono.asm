; vibeEmu • Game Boy and Game Boy Pocket
INCLUDE "io.inc"

DEF MARK_WIDTH EQU 16
INCLUDE "drawing.inc"

; F5, A5 and D6, eight frames apart.
Tune: db $44, $6b, $90

Launch:
    enable_sound
    ld hl, $98e8
    ld bc, ((Mark.end - Mark) / 8) << 8 | 4
    ld a, Mark.end - Mark
    rst $08
    ld a, $fc
    ldh [rBGP], a
    start_lcd
    ; Rise into view, then hold the last note as the envelope decays.
    ld b, 64
    ld hl, Tune
.animate
    ld a, 43
    sub b
    jr nc, .fade
    inc a
    ldh [rSCY], a
    and 7
    jr nz, .next
    ld a, [hli]
    ldh [rNR13], a
    ld a, $87
    ldh [rNR14], a
.fade
    ; The artwork uses only colors 0 and 1. Fade four frames per shade.
    ld a, b
    cp 13
    jr nc, .next
    dec a
    ldh [rBGP], a
.next
    xor a
    ldh [rIF], a
.wait
    ldh a, [rIF]
    rra
    jr nc, .wait
    dec b
    jr nz, .animate

    xor a
    ldh [rLCDC], a
    ld de, HeaderArt
    ld hl, $9904
    ld bc, $020c
    ld a, 48
    rst $08
IF !DEF(MODEL_DMG0)
    ld [$9910], a
ENDC
    ld a, $fc
    ldh [rBGP], a
    ; The two delays are independent. Reset the divider before the
    ; final LCD enable, then unmap inside the first VBlank.
    ldh [rDIV], a
IF DEF(MODEL_DMG0)
    ; Burn 16 dots with LCD off. These scratch registers are discarded.
    inc hl
    inc hl
    ld bc, 194
ELSE
    ld bc, 1403
ENDC
    rst AUX_VECTOR
    start_lcd
IF DEF(MODEL_DMG0)
    ld bc, 2359
ELSE
    ld bc, 2501
ENDC
    rst AUX_VECTOR
IF DEF(MODEL_DMG0)
    ds $f3 - @, 0
ELSE
    inc hl
    ds $f2 - @, 0
ENDC
Handoff:
IF DEF(MODEL_DMG0)
    ld bc, $ff13
    ld de, $00c1
    ld hl, $8403
    xor a
    inc a
ELSE
    ; Delay leaves B = 0 and Map leaves D = 0. The checksum determines
    ; H and C even for homebrew with a zero or nibble-aligned checksum.
    ld c, $13
    ld e, $d8
    ld hl, Checksum
    xor a
    sub [hl]
    add [hl]
IF DEF(MODEL_MGB)
    ld a, $ff
ELSE
    ld a, $01
ENDC
ENDC
    ds $fe - @, 0
    ldh [rBOOT], a
