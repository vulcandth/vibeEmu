; The video controller draws 3 different views from one tile set.
; - Above the break: coast, sky and distant gulls.
; - In the bay: tile rows sampled in reverse. Interleave the headland
;   and the balloon every other pair of lines, like a dithered reflection.
; - Below it: the window, using the same $8000 addressing as objects.
;
; See Pan Docs: Scrolling, LCDC, STAT. Never write SCY in mode 3: early
; boards fetch it separately for the two bitplanes, CGB-D/E do not.
DEF rWY EQU $ff4a
DEF rWX EQU $ff4b

SECTION "Water program", WRAMX[$d900], BANK[1]
wWater: ds 16 * 4

SECTION "Coast", ROM0
BuildHarbor:
    ld a, 7
    ldh [rWX], a
    ld a, 104
    ldh [rWY], a
    ld a, $ff
    ldh [hVisible], a
    ld hl, Fleet
    ld de, $8000 + 44 * 16
    ld bc, Fleet.end - Fleet
    call Copy
    ld hl, TypeCase
    ld de, $8000 + Letter0 * 16
    ld bc, TypeCase.end - TypeCase
    call Copy
    ; Only the first eight rows of the window map are needed for type.
    ; Reuse the other rows as an independent reflection of the scenery.
    ld hl, Map
    ld de, $9d00
    ld bc, 12 * 32
    call Copy
    ld hl, Reflection
    ld de, $9a40
    ld bc, 14 * 32
    call Copy
    ld a, [wColor]
    and a
    ret z
    ld a, 1
    ldh [rVBK], a
    ld hl, WaterColors
    ld de, $9a40
    ld bc, WaterColors.end - WaterColors
    call Copy
    xor a
    ldh [rVBK], a
    ld a, $80 + 3 * 8
    ldh [rOCPS], a
    ld hl, SignalFlags
    ld c, LOW(rOCPD)
    ld b, 24
    jp LoadColors

; Commit the map during VBlank. The slowest path (100 cells) uses an
; unrolled copy at 24 dots per tile, leaving room for OAM DMA. Transfer
; palette changes on a separate frame after a full card.
PresentBay:
    call hTransfer
    push bc
    push de
    ld a, $87
    ldh [rLCDC], a
    xor a
    ldh [rSCY], a
    ldh a, [hVisible]
    ld b, a
    ld a, [wMode]
    ldh [hVisible], a
    cp Playing
    jp z, .dashboard
    cp b
    jp z, .palette
    ld a, 104
    ldh [rWY], a
    ld de, wPanel + 40
    FOR row, 2, 5
        ld hl, $9c00 + row * 32
        REPT 20
            ld a, [de]
            inc de
            ld [hli], a
        ENDR
    ENDR
    jr .copy
.dashboard
    ld a, 128
    ldh [rWY], a
.copy
    ld de, wPanel
    FOR row, 2
        ld hl, $9c00 + row * 32
        REPT 20
            ld a, [de]
            inc de
            ld [hli], a
        ENDR
    ENDR
    ldh a, [hVisible]
    cp Playing
    jp nz, .ink
.palette
    ld a, [wColor]
    and a
    jp z, .return
    ld a, [wWeather]
    and a
    jp z, .return
    ld hl, Palettes
    dec a
    jr z, .change
    ld hl, Twilight
    dec a
    jr z, .change
    ld hl, Starlight
.change
    xor a
    ld [wWeather], a
    ld a, $80
    ldh [rBCPS], a
    REPT 64
        ld a, [hli]
        ldh [rBCPD], a
    ENDR
.ink
    ld a, [wColor]
    and a
    jr z, .return
    ldh a, [hVisible]
    cp Photo
    jr z, .return
    ld hl, Ink
    ld a, $80 + 56
    ldh [rBCPS], a
    REPT 8
        ld a, [hli]
        ldh [rBCPD], a
    ENDR
.return
    pop de
    pop bc
    ret

; The scanline handler has already saved AF, BC and HL. At most five
; HBlank writes. No OAM or VRAM access is needed during the active frame.
Waterline:
    cp Photo
    jr z, .shore
    cp Playing
    jr z, .mail
    ld a, b
    cp 103
    jr z, .sign
.shore
    call Ripple
    jp ScrollLayer.wait
.mail
    ld a, b
    cp 127
    jr z, .sign
    sub 95
    add a
    ld l, a
    ld h, HIGH(wWater)
    ld a, [hli]
    ld b, a
    ld a, [hli]
    ld c, a
.wait
    ldh a, [rSTAT]
    and 3
    jr nz, .wait
    ld a, b
    ldh [rSCX], a
    ld a, c
    ldh [rSCY], a
    ld a, [hli]
    ldh [rLCDC], a
    ld a, [hl]
    ldh [rBGP], a
    jr .done
.sign
    ld a, $ff
    ldh [rLYC], a
.signWait
    ldh a, [rSTAT]
    and 3
    jr nz, .signWait
    ld a, $f7
    ldh [rLCDC], a
    ld a, %00011011
    ldh [rBGP], a
.done
    pop hl
    pop bc
    pop af
    reti

; Produce four registers per band before line 95. The scanline interrupt
; reads the finished table, never a half-calculated scroll position.
MakeWaves:
    ld de, wWater
    FOR pair, 16
        DEF line = 96 + pair * 2
        ld b, line - 1
        call Ripple
        IF pair % 2 == 0
            ; The second map starts the mirrored scene at y=64. Each pair
            ; samples the previous six pixels of the coast.
            ld a, c
            sra a
            ld [de], a
            inc e
            ld a, LOW(64 + 94 - 3 * (line - 96) - line)
            ld [de], a
            inc e
            ld a, $8f
            ld [de], a
            inc e
            ld a, %10110101
        ELSE
            ; Select unsigned tile numbers. The same 40 tiles used by OAM
            ; are now background pixels. The only moving part is SCX/SCY.
            ld a, [wX]
            ld b, a
            ld a, c
            add 8
            sub b
            ld [de], a
            inc e
            ld a, [wShadowOAM]
            ld b, a
            ld a, LOW(160 + 100 + 16 - 3 * (line - 96) - line)
            sub b
            IF pair == 15 || pair == 13
                cp 144 - line
                jr nc, .visible\@
                ld a, 144 - line
.visible\@
            ENDC
            ld [de], a
            inc e
            ld a, $97
            ld [de], a
            inc e
            ld a, %11001001
        ENDC
        ld [de], a
        inc e
        PURGE line
    ENDR
    ret

; Draw the flags and letters after the gulls. Clear all three possible
; trail objects before reusing them. Never exceed the ten-object limit.
DrawPort:
    call MakeWaves
    ld hl, wShadowOAM + 92
    ld a, [wBoat]
    sub 4
    ld c, a
    ld a, [wSail]
    and a
    ld b, 44
    ld d, 3
    jr z, .boat
    ld b, 48
    ld d, 3 | $20
.boat
    ld a, [wFrame]
    and 16
    swap a
    add 120
    ld e, a
    REPT 3
        ld a, e
        ld [hli], a
        ld a, c
        ld [hli], a
        add 8
        ld c, a
        ld a, b
        ld [hli], a
        bit 5, d
        jr z, .right\@
        sub 4
.right\@
        add 2
        ld b, a
        ld a, d
        ld [hli], a
    ENDR
    xor a
    ld [hl], a
    ld a, [wMailY]
    and a
    jr z, .effect
    add 9
    ld [hli], a
    ld a, [wMailX]
    add 4
    ld [hli], a
    ld a, [wPad]
    and 2
    add 50
    ld [hli], a
    ld [hl], 4
    jr .hud
.effect
    ld a, [wFlash]
    and a
    jr z, .hud
    srl a
    add 102
    ld [hli], a
    ld a, [wMailX]
    add 4
    ld [hli], a
    ld a, [wFX]
    add a
    add 54
    ld [hli], a
    ld [hl], 5
.hud
    ; Draw the two halves of the winged letter. The five silk objects,
    ; two wings and three distant birds can share a line without loss.
    xor a
    ld [wShadowOAM + 108], a
    ld [wShadowOAM + 112], a
    ld a, [wPickup]
    and a
    jr z, .status
    ld b, a
    ld a, [wFlightY]
    add 8
    ld c, a
    ld hl, wShadowOAM + 108
    FOR wing, 2
        ld a, c
        ld [hli], a
        ld a, b
        add 8 * wing
        ld [hli], a
        ld a, 58
        ld [hli], a
        ld a, 4 | (wing << 5)
        ld [hli], a
    ENDR
.status
    ld hl, RouteHud
    ld de, wPanel
    ld bc, 40
    call Copy
    ld a, [wLeg]
    add Letter0
    ld [wPanel + 1], a
    ld a, [wLeft]
    add Letter0
    ld [wPanel + 11], a
    ld a, [wTime]
    ld de, wPanel + 16
    call TwoDigits
    ld a, [wScore]
    ld de, wPanel + 36
    call TwoDigits
    ld a, [wWind]
    and a
    ld b, Letter0 + 42
    jr z, .wind
    ld b, Letter0 + 39
    bit 7, a
    jr z, .wind
    dec b
.wind
    ld a, b
    ld [wPanel + 13], a
    ld a, [wLeg]
    cp 3
    jr nz, .points
    ld a, b
    ld [wPanel + 14], a
.points
    ld a, [wFlash]
    and a
    jr z, .hint
    ld a, [wFX]
    and a
    jr nz, .hit
    ld hl, SplashText
    ld de, wPanel + 28
    ld bc, 4
    jp Copy
.hit
    ld hl, wPanel + 28
    ld a, Letter0 + 41
    ld [hli], a
    ld a, [wReward]
    add Letter0
    ld [hli], a
    ld [hl], Letter0
    ret

.hint
    ld a, [wPickup]
    and a
    ld hl, FetchText
    jr nz, .prompt
    ld a, [wMailY]
    and a
    ret nz
    ld hl, ReadyText
.prompt
    ld de, wPanel + 21
    ld bc, 10
    jp Copy

TwoDigits:
    ld b, a
    swap a
    and 15
    add Letter0
    ld [de], a
    inc de
    ld a, b
    and 15
    add Letter0
    ld [de], a
    ret

; Reflection map and signal flags. A separate pair of water palettes
; turns the balloon into a silhouette instead of a second red sprite.
SECTION "Reflected sky", ROMX, BANK[1]
Reflection:
    FOR row, 14
        FOR col, 32
            IF row >= 2 && row < 10 && col < 5
                db (row - 2) / 2 * 10 + col * 2 + (row - 2) % 2
            ELSE
                db Pin
            ENDC
        ENDR
    ENDR

WaterColors:
    ds 14 * 32, 6
    ds 8 * 32, 7
    ds 3 * 32, 6
    ds 4 * 32, 6
    ds 5 * 32, 5
.end
    ASSERT .end - WaterColors == $9e80 - $9a40

Ink:
    colors $241D4A, $7E4379, $FFB05A, $FFF7D4

SignalFlags:
    colors $000000, $FFFBCE, $27C7DF, $25174C
    colors $000000, $FFFFD8, $FF6339, $25174C
    colors $000000, $FFFEDF, $FFC82D, $392551

Twilight:
    colors $302C68, $54539E, $EE789A, $FFF7C4
    colors $7A499D, $B05091, $FE8F9C, $FFCE99
    colors $EF7294, $FA865B, $FCB055, $34204A
    colors $FCB055, $CD5348, $89346D, $29183E
    colors $EF7294, $F6865B, $FCB055, $FFF1BE
    colors $CE5389, $AD4085, $703069, $FFB572
    colors $823578, $612769, $422063, $FFA492
    colors $633979, $463479, $312251, $B896D6

Starlight:
    colors $181848, $383981, $6696C8, $FFFBDB
    colors $383981, $4F4C9D, $8E85D9, $B9A6FB
    colors $655EC0, $827EDA, $8EACFC, $23163D
    colors $8EACFC, $574CAD, $37276F, $1B1138
    colors $655EC0, $827EDA, $8EACFC, $E6FFEE
    colors $7674CD, $604CBC, $3A2F91, $AEFFFA
    colors $4644A6, $363997, $191E67, $86BCEF
    colors $383681, $262773, $14183E, $6D84D4

Fleet:
    ; A pennant, mainsail and small cabin above a broad blue hull.
    strip \
        "000000000003333330000000", \
        "000000000003222300000000", \
        "000000000003333330000000", \
        "000000000033300000000000", \
        "000000000313330000000000", \
        "000000003113313000000000", \
        "000000031113311300000000", \
        "000000311113311130000000", \
        "000003111113311113000000", \
        "000033333333333333300000", \
        "000000000003300000000000", \
        "333333333333333333333333", \
        "032211221122112211221130", \
        "003222222222222222222300", \
        "000333333333333333333000", \
        "000000000000000000000000"

    ; Envelope, folded dive, splash, catch and winged letter.
    strip \
        "0000000000000000000000000000000000000000", \
        "0000000000000000000000000000000000000000", \
        "0000000000033000000000000003300000000000", \
        "0000000000322300000000000031130033000000", \
        "0000000000311300000000000031130031333000", \
        "3333333300311300000000003311113331133333", \
        "3111111300311300300000033111111303131111", \
        "3311113300311300310000133311113300333111", \
        "3132231300311300030000300031130000031311", \
        "3113311300311300003113000031130000031133", \
        "3111111300311300000330000003300000031111", \
        "3333333300033000000000000000000000033333", \
        "0000000000000000000000000000000000000000", \
        "0000000000000000000000000000000000000000", \
        "0000000000000000000000000000000000000000", \
        "0000000000000000000000000000000000000000"
.end
    ASSERT .end - Fleet == (Letter0 - 44) * 16
