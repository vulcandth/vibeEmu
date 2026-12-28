; Cloudrise • an original DMG / CGB / Super Game Boy program for vibeEmu.
; Run a balloon post route across the bay, or take a postcard home.
; No libraries, cartridge RAM, boot ROM or timer needed.

DEF rP1   EQU $FF00
DEF rIF   EQU $FF0F
DEF rLCDC EQU $FF40
DEF rSTAT EQU $FF41
DEF rSCY  EQU $FF42
DEF rSCX  EQU $FF43
DEF rLY   EQU $FF44
DEF rLYC  EQU $FF45
DEF rDMA  EQU $FF46
DEF rBGP  EQU $FF47
DEF rOBP0 EQU $FF48
DEF rOBP1 EQU $FF49
DEF rVBK  EQU $FF4F
DEF rBCPS EQU $FF68
DEF rBCPD EQU $FF69
DEF rOCPS EQU $FF6A
DEF rOCPD EQU $FF6B
DEF rIE   EQU $FFFF

SECTION "VBlank", ROM0[$40]
VBlank:
    jp NewFrame

SECTION "LCD STAT", ROM0[$48]
Scanline:
    jp ScrollLayer

SECTION "Entry", ROM0[$100]
Entry:
    nop
    jp Start
    ds $150 - @, 0

SECTION "Flight", ROM0[$150]
Start:
    di
    ld sp, $DFFF
    cp $11
    jr z, .color
    xor a
.color
    ld [wColor], a
    ldh a, [rLCDC]
    bit 7, a
    jr z, .off
.wait
    ldh a, [rLY]
    cp 144
    jr c, .wait
.off
    xor a
    ldh [rLCDC], a
    ldh [rSCX], a
    ldh [rSCY], a
    ld [wFrame], a
    ld [wClouds], a
    ld [wReady], a
    ld hl, wShadowOAM
    ld b, 160
.clear
    ld [hli], a
    dec b
    jr nz, .clear
    ld a, 40
    ld [wX], a
    ld a, 38
    ld [wY], a
    call OpenPostOffice
    ld hl, TransferCode
    ld de, hTransfer
    ld bc, TransferCode.end - TransferCode
    call Copy
    call DrawBalloon
    call AnimateGulls
    call hTransfer
    ld a, 23
    ldh [rLYC], a
    ld a, $40          ; coincidence interrupts only
    ldh [rSTAT], a
    ld a, $87          ; LCD, signed background tiles, 8×16 sprites
    ldh [rLCDC], a
    xor a
    ldh [rIF], a
    ld a, 3
    ldh [rIE], a
    ei
Flight:
    halt
    nop
    ld a, [wReady]
    and a
    jr z, Flight
    xor a
    ld [wReady], a
    call Pilot
    call DrawBalloon
    call MailFrame
    jr Flight

NewFrame:
    push af
    push hl
    ld a, 23
    ldh [rLYC], a
    call PresentBay
    ld hl, wFrame
    inc [hl]
    ld a, [hl]
    and 3
    jr nz, .sky
    ld hl, wClouds
    inc [hl]
.sky
    ld a, %00011011
    ldh [rBGP], a
    ld a, [wClouds]
    ldh [rSCX], a
    ld a, 1
    ld [wReady], a
    pop hl
    pop af
    reti

; The line compare wakes the CPU one line before each change. Update SCX
; in HBlank, after this line's sprite fetches have finished. The sky has
; two speeds, the headland stays still, and each pair of water lines uses
; a different sample of the wave table.
ScrollLayer:
    push af
    push bc
    push hl
    ldh a, [rLYC]
    cp 23
    jr nz, .horizon
    ld b, 47
    ld a, [wClouds]
    add a
    jr .set
.horizon
    cp 47
    jr nz, .water
    ld b, 95
    xor a
    jr .set
.water
    ld b, a
    add 2
    ldh [rLYC], a
    ldh a, [hVisible]
    jp Waterline
.set
    ld c, a
    ld a, b
    ldh [rLYC], a
.wait
    ldh a, [rSTAT]
    and 3
    jr nz, .wait
    ld a, c
    ldh [rSCX], a
    ; In monochrome, light stars give way to dark silhouettes, then
    ; light reflections. CGB mode uses the tile attributes instead.
    ldh a, [rLY]
    cp 47
    jr nz, .restore
    ld a, %11100100
    jr .palette
.restore
    cp 95
    jr nz, .done
    ld a, %00111001
.palette
    ldh [rBGP], a
.done
    pop hl
    pop bc
    pop af
    reti

Ripple:
    ld a, b
    add a
    add a
    add b
    ld hl, wFrame
    add [hl]
    and 63
    ld l, a
    ld h, HIGH(Sine)
    ld c, [hl]
    ret

Steer:
    ld a, $20
    ldh [rP1], a
    ldh a, [rP1]
    ldh a, [rP1]
    ldh a, [rP1]
    cpl
    ld b, a
    ld a, $30
    ldh [rP1], a
    ld hl, wX
    bit 0, b
    jr z, .left
    ld a, [hl]
    cp 120
    jr nc, .left
    inc [hl]
.left
    bit 1, b
    jr z, .up
    ld a, [hl]
    cp 8
    jr z, .up
    dec [hl]
.up
    ld hl, wY
    bit 2, b
    jr z, .down
    ld a, [hl]
    cp 21
    jr z, .down
    dec [hl]
.down
    bit 3, b
    ret z
    ld a, [hl]
    cp 93
    ret nc
    inc [hl]
    ret

DrawBalloon:
    ld a, [wFrame]
    srl a
    and 63
    ld l, a
    ld h, HIGH(Sine)
    ld a, [wY]
    add [hl]
    ld d, a
    ld e, 0
    ld hl, wShadowOAM
.row
    ld a, [wX]
    ld c, a
    ld b, 5
.column
    ld a, d
    ld [hli], a
    ld a, c
    ld [hli], a
    add 8
    ld c, a
    ld a, e
    ld [hli], a
    ; Red silk above, cream pilot and basket below.
    cp 20
    ld a, 0
    jr c, .silk
    ld a, 1
.silk
    ld [hli], a
    inc e
    inc e
    dec b
    jr nz, .column
    ld a, d
    add 16
    ld d, a
    ld a, e
    cp 40
    jr nz, .row
    ret

AnimateGulls:
    ld hl, wShadowOAM + 80
    ld a, [wFrame]
    cpl
    ld b, a
    ld c, 0
    ld d, 46
    call Gull
    ld c, 16
    ld d, 52
    call Gull
    ld c, 36
    ld d, 43
Gull:
    ld a, d
    ld [hli], a
    ld a, b
    add c
    ld [hli], a
    add d
    and 8
    rrca
    rrca
    add 40
    ld [hli], a
    ld a, 2
    ld [hli], a
    ret

; DMA blocks accesses outside HRAM on DMG. Copy the short wait loop too.
TransferCode:
    ld a, HIGH(wShadowOAM)
    ldh [rDMA], a
    ld a, 40
.wait
    dec a
    jr nz, .wait
    ret
.end

LoadPicture:
    ld a, %11100000
    ldh [rOBP0], a
    ldh [rOBP1], a
    ld a, %00011011
    ldh [rBGP], a
    ld hl, Balloon
    ld de, $8000
    ld bc, Balloon.end - Balloon
    call Copy
    ld hl, Landscape
    ld de, $8800
    ld bc, Landscape.end - Landscape
    call Copy
    ld hl, Map
    ld de, $9800
    ld bc, Map.end - Map
    call Copy
    ld a, [wColor]
    and a
    jr z, LightSun
    ld a, 1
    ldh [rVBK], a
    ld hl, Attributes
    ld de, $9800
    ld bc, Attributes.end - Attributes
    call Copy
    xor a
    ldh [rVBK], a
    ld hl, Palettes
    ld c, LOW(rBCPD)
    ld a, $80
    ldh [rBCPS], a
    ld b, 64
    call LoadColors
    ld c, LOW(rOCPD)
    ld a, $80
    ldh [rOCPS], a
    ld b, 24
LoadColors:
    ld a, [hli]
    ldh [c], a
    dec b
    jr nz, LoadColors
    ret

; The dark lighthouse and the light disc use color 3 in different CGB
; palettes. Map only the disc to color 0 on a monochrome display.
LightSun:
    ld hl, $8800 + Landscape.sun - Landscape
    ld b, 20 * 8
.pair
    ld a, [hli]
    and [hl]
    cpl
    ld c, a
    and [hl]
    ld [hld], a
    ld a, c
    and [hl]
    ld [hli], a
    inc hl
    dec b
    jr nz, .pair
    ret

Copy:
    ld a, [hli]
    ld [de], a
    inc de
    dec bc
    ld a, b
    or c
    jr nz, Copy
    ret

SECTION "Wave", ROM0, ALIGN[8]
Sine:
    FOR i, 64
        db ROUND(4 * SIN(i * 1.0 / 64)) >> 16
    ENDR

SECTION "OAM", WRAM0[$C000]
wShadowOAM: ds 160
wFrame:     ds 1
wClouds:    ds 1
wReady:     ds 1
wX:         ds 1
wY:         ds 1
wColor:     ds 1
wStep:      ds 1

SECTION "DMA", HRAM[$FF80]
hTransfer: ds TransferCode.end - TransferCode
hVisible:  ds 1

; Write the artwork as horizontal strips, one row per string. Slice columns
; into Game Boy 2bpp tiles at assembly time. Sprites use 16 rows, BG uses 8.
MACRO strip
    ASSERT _NARG == 8 || _NARG == 16
    FOR col, 0, STRLEN(\1), 8
        FOR row, 1, _NARG+1
            ASSERT STRLEN(\<row>) == STRLEN(\1)
            DEF dots EQUS STRSLICE(\<row>, col, col+8)
            dw `{dots}
            PURGE dots
        ENDR
    ENDR
ENDM

INCLUDE "balloon.asm"
INCLUDE "landscape.asm"
INCLUDE "music.asm"
INCLUDE "adapter.asm"
INCLUDE "border.asm"
INCLUDE "postcard.asm"
INCLUDE "lettering.asm"
INCLUDE "airmail.asm"
INCLUDE "harbor.asm"
