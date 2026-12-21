; Give every row of the mark its own ramp and split the name at the E.
; The same tile and attribute coordinates are used throughout the animation.
Colorize:
    ld hl, $98a7
    ld de, 26
    ld c, 0
.row
    ld b, 6
    ld a, 1
    ldh [rVBK], a
    ld a, c
.attribute
    ld [hli], a
    dec b
    jr nz, .attribute
    add hl, de
    inc c
    ld a, c
    cp 6
    jr nz, .row
    ld hl, $9986
    ld b, 8
.letters
    ld a, b
    cp 5
    ld a, 6
    jr nc, .put
    inc a
.put
    ld [hli], a
    dec b
    jr nz, .letters
    ; Four neighboring cells each get their own free color 2.
    ld hl, $99e8
    xor a
.attributes
    ld [hli], a
    inc a
    cp 4
    jr nz, .attributes
    xor a
    ldh [rVBK], a
    ld hl, $82d3
    ld a, %01111110
    ld b, 6
.swatch
    ld [hli], a
    inc hl
    dec b
    jr nz, .swatch
    ld hl, $98a7
    ld a, 1
    ld c, 6
.mark
    ld b, 6
    call Tiles
    add hl, de
    dec c
    jr nz, .mark
    ld hl, $9986
    ld b, 8
    call Tiles

    ld c, $80
    ld b, 8
.dark
    ld a, c
    ldh [rBGPI], a
    call Night
    call Night
    ld a, c
    add 8
    ld c, a
    dec b
    jr nz, .dark
    ret

Tiles:
    ld [hli], a
    inc a
    dec b
    jr nz, Tiles
    ret

Night:
    ld hl, Backdrop
Paint:
    ld a, [hli]
    ldh [rBGPD], a
    ld a, [hl]
    ldh [rBGPD], a
    ret

Animate:
    start_lcd
    ld c, 0
.frame
    call Wait
    ld a, c
    cp 58
    call c, ReadPad
    ld a, c
    cp 24
    jr nc, .hold

    ld hl, Rise
    ld b, 0
    add hl, bc
    ld a, [hl]
    ldh [rSCY], a

    ; Introduce a band every three frames. Strike the three notes
    ; eight frames apart as the sky, horizon and name appear.
    ld a, c
    and 7
    jr nz, .reveal
    ld a, c
    rrca
    rrca
    rrca
    ld l, a
    ld h, b
    ld de, Tune
    add hl, de
    ld a, [hl]
    ldh [rNR13], a
    ld a, $87
    ldh [rNR14], a
.reveal
    ld a, c
    ld b, 0
.find
    sub 3
    jr c, .check
    inc b
    jr .find
.check
    cp -3
    jr nz, .next
    ld a, b
    add a
    ld e, a
    ld d, 0
    add a
    add a
    add $82
    ldh [rBGPI], a
    ld hl, Sunset
    add hl, de
    call Paint
    jr .next
.hold
    cp 58
    jr c, .next
    ; Ease out in reverse, two frames per band.
    jr nz, .fade
    xor a
    call Swatches
.fade
    ld a, c
    and 1
    jr nz, .next
    ld a, 72
    sub c
    add a
    add a
    add $82
    ldh [rBGPI], a
    call Night
.next
    inc c
    ld a, c
    cp 75
    jr nz, .frame
    ret

Rise:
    db -18, -16, -14, -12, -10, -9, -8, -7, -6, -5, -4, -3
    db -3, -2, -2, -1, -1, -1, 0, 0, 0, 0, 0, 0

Wait:
    xor a
    ldh [rIF], a
.wait
    ldh a, [rIF]
    rra
    jr nc, .wait
    ret
