; vibeEmu • Game Boy Color, Game Boy Advance in GB mode
; Addresses $0100..$01ff remain visible from the cartridge while mapped.
INCLUDE "io.inc"
DEF ADVANCE EQU DEF(MODEL_AGB0) || DEF(MODEL_AGB)
DEF MARK_WIDTH EQU 24
DEF wSum       EQU $d000
DEF wChoice    EQU $d008
DEF wRoute     EQU $d00b
DEF wButtons   EQU $d003
DEF wOffsets   EQU $d900
DEF wColors    EQU $da00
DEF LCD_DELAY  EQU 16407
DEF SETUP_DELAY EQU 1854 + 131 * DEF(MODEL_CGB0)

SECTION "Reset", ROM0[$0000]
    jp Start
INCLUDE "mark.inc"

; Eight 1-bit tiles. The margins center the seven letters underneath
; the sunset. The color split falls on a tile boundary.
Nameplate:
MACRO lettering
    FOR column, 0, 64, 8
        FOR line, 1, 9
            ASSERT STRLEN(\<line>) == 64
            DEF bits EQUS STRSLICE(\<line>, column, column+8)
            db %{bits}
            PURGE bits
        ENDR
    ENDR
ENDM
    lettering \
    "0000000000000110011000000000000000111111000000000000000000000000", \
    "0000000000000000011000000000000000110000000000000000000000000000", \
    "0000011000110110011111000011110000110000001111011001100011000000", \
    "0000011000110110011001100110011000111110001101101101100011000000", \
    "0000011000110110011001100111111000110000001101101101100011000000", \
    "0000001101100110011001100110000000110000001101101101100011000000", \
    "0000000111000110011111000011110000111111001101101100111111000000", \
    "0000000000000000000000000000000000000000000000000000000000000000"
.end

; RGB555 accent for each tile row, label and trailing letters.
MACRO rgb
    dw ((\1 >> 19) & 31) | ((\1 >> 6) & $3e0) | ((\1 << 7) & $7c00)
ENDM
Sunset:
    rgb $ffac51
    rgb $ff735d
    rgb $ff487f
    rgb $38b6dc
    rgb $60d8e9
    rgb $60d8e9
    rgb $fff2cc
    rgb $ff8b75
Backdrop:
    rgb $221939

; Direction in P1 order, followed by its A and B variants.
Overrides:
    db $05, $7c, $13 ; Right
    db $b8, $ad, $16 ; Left
    db $12, $b0, $79 ; Up
    db $17, $07, $ba ; Down
Tune: db $44, $6b, $90
; Generic registered symbol used by the core's post-boot tile layout.
Symbol: db $3c, $42, $b9, $a5, $b9, $a5, $42, $3c
INCLUDE "pixels.inc"

SECTION "Unmap", ROM0[$00fe]
Unmap:
    ldh [rBOOT], a

SECTION "Startup", ROM0[$0200]
Start:
    ld sp, $fffe
    enable_sound
IF !DEF(MODEL_CGB0)
    ld hl, $ff30
    ld b, 8
.wave
    xor a
    ld [hli], a
    cpl
    ld [hli], a
    dec b
    jr nz, .wave
ENDC
    ld hl, $fe00
    ld b, 160
    xor a
.sprites
    ld [hli], a
    dec b
    jr nz, .sprites

    ; Only bank 2 belongs to the startup firmware. Preserve power-on
    ; values in the other WRAM banks.
    ld a, 2
    ldh [rSVBK], a
    ld hl, $dfff
    xor a
.work
    ld [hld], a
    bit 4, h
    jr nz, .work
    call ClearVideo
    ld de, Mark
    ld b, Mark.end - Mark
    call Expand
    ld de, Nameplate
    ld b, Nameplate.end - Nameplate
.letters
    ld a, [de]
    inc de
    ld [hli], a
    inc hl
    dec b
    jr nz, .letters
    call Colorize
    call Animate

    xor a
    ldh [rLCDC], a
    ldh [rSCY], a
    call ClearVideo
    ; The cartridge itself supplies the graphics at $0104. Recreate the
    ; scratch copies expected by games, without validating the header.
    ld de, HeaderArt
    ld b, 48
    call Expand
    ld de, Symbol
    ld b, 8
.symbol
    ld a, [de]
    inc de
    ld [hli], a
    inc hl
    dec b
    jr nz, .symbol
    ld hl, HeaderArt
    ld de, $ff80
    ld b, 48
    call Copy

    ld a, $fc
    ldh [rBGP], a
    ld a, $80
    ldh [rBGPI], a
    ld hl, $d840
    ld b, 32
.white
    ld a, $ff
    ld [hli], a
    ldh [rBGPD], a
    ld a, $7f
    ld [hli], a
    ldh [rBGPD], a
    dec b
    jr nz, .white
    ld a, $81
    ldh [rOBPI], a
    ; Latch any held keys in IF before selecting the final P1 rows.
    ld a, $30
    ldh [rP1], a
    xor a
    ldh [rIF], a
    ldh [rP1], a
    call TitleColors
    push hl
    call BuildWorkArea
    ld a, [ColorFlag]
    bit 7, a
    jp z, Compatibility
    ld a, $80
    ldh [rKEY0], a
    xor a
    ldh [rSVBK], a
    ldh [rP1], a
    ld de, LCD_DELAY
    pop hl
    ld bc, $000d
    push bc
    ld bc, $ff56
    push bc
    ld bc, $0000
    push bc
    jr Finish

Compatibility:
    call SetColors
    ; Each 24-byte triplet costs another eight machine cycles.
    ld a, [wChoice]
    ld l, a
    ld h, 0
    add hl, hl
    add hl, hl
    add hl, hl
    ld de, LCD_DELAY + 2012 / 4 - 8 * 28
    add hl, de
    ld d, h
    ld e, l
    ld a, [wButtons]
    and a
    jr z, .automatic
    inc de
    xor a
    ld [wButtons], a
.automatic
    ld bc, $007c
    ld a, [wSum]
    cp $58
    jr z, .first
    cp $43
    jr nz, .ready
    ld hl, 10
    add hl, de
    ld d, h
    ld e, l
.first
    ld hl, 350
    add hl, de
    push hl
    ld hl, $9904
    ld a, 1
    ld b, 2
.row
    ld c, 12
.tile
    ld [hli], a
    inc a
    dec c
    jr nz, .tile
    ld de, 20
    add hl, de
    dec b
    jr nz, .row
    ld a, 25
    ld [$9910], a
    pop de
    ld bc, $991a
.ready
    pop hl
    push bc
    ld bc, $0008
    push bc
    ld a, [wSum]
    ld b, a
    ld c, 0
    push bc
    ld a, $30
    ldh [rP1], a
    xor a
    ldh [rSVBK], a
    inc a
    ldh [rOPRI], a
    ld a, 4
    ldh [rKEY0], a

; Keep the game's registers on the stack while establishing divider
; and LCD phases independently of animation or controller input.
Finish:
    xor a
    ldh [rDIV], a
    call Delay
    start_lcd
    ld h, d
    ld l, e
    call Delay
    pop bc
    pop de
    pop hl
    xor a
IF ADVANCE
    inc b
ENDC
    ld a, $11
    jp Unmap

; Clear both VRAM banks and leave bank zero selected.
ClearVideo:
    ld a, 1
    call .bank
.bank
    ldh [rVBK], a
    xor a
    ld hl, $9fff
.clear
    ld [hld], a
    bit 7, h
    jr nz, .clear
    ret

Expand:
    ld hl, $8010
.byte
    ld a, [de]
    inc de
    ld c, a
    call Row
    call Row
    dec b
    jr nz, .byte
    ret
Copy:
    ld a, [hli]
    ld [de], a
    inc de
    dec b
    jr nz, Copy
    ret

INCLUDE "sunrise.inc"
INCLUDE "compatibility.inc"

; The title lookup and RGB555 colors exported from cgb_boot.rs are adapted
; from SameBoy v1.0.2, BootROMs/cgb_boot.asm. Copyright (c) 2015–2025
; Lior Halphon, MIT (Expat). See THIRD_PARTY_LICENSES.md.
Triplets:
    INCBIN "triplets.bin"
    ASSERT @ <= $0700

SECTION "Palette windows", ROM0[$0700]
Windows:
    INCBIN "colors.bin"
TitleSums:
    INCBIN "sums.bin"
Fourth:
    INCBIN "letters.bin"
Selections:
    INCBIN "selections.bin"

; Subtract eleven M-cycles per full iteration. L now holds -11..-1,
; so its complement skips exactly the unused tail of the final block.
Delay:
    ld a, l
    sub 11
    ld l, a
    ld a, h
    sbc 0
    ld h, a
    jr nc, Delay
    ld a, l
    cpl
    add LOW(.tail)
    ld l, a
    ld h, HIGH(.tail)
    jp hl
.tail
    ds 10, 0
    ret
    ASSERT HIGH(.tail) == HIGH(.tail + 10)
    ds $0900 - @, 0
