; A direction on its own, with A, or with B chooses one of twelve
; compatibility palettes. Ignore conflicting directions and A+B.
ReadPad:
    ld a, [ColorFlag]
    bit 7, a
    ret nz
    ld a, $20
    call Keys
    ret z
    ld b, a
    dec a
    and b
    ret nz
    ld hl, Overrides
    ld de, 3
.move
    rrc b
    jr c, .button
    add hl, de
    jr .move
.button
    ld a, $10
    call Keys
    and 3
    cp 3
    ret z
    ld e, a
    add hl, de
    ld a, [hl]
    ld [wButtons], a

    ; Preview the background colors below the name, without
    ; spending time rebuilding all 30 sets inside VBlank.
    and 31
    ld e, a
    add a
    add e
    ld e, a
    ld hl, Triplets + 2
    add hl, de
    ld l, [hl]
    ld h, HIGH(Windows)
    ld b, 4
    ld a, $84
.preview
    ldh [rBGPI], a
    push af
    ld a, [hli]
    ldh [rBGPD], a
    ld a, [hli]
    ldh [rBGPD], a
    pop af
    add 8
    dec b
    jr nz, .preview
    ld a, 45
Swatches:
    ld hl, $99e8
    ld b, 4
.draw
    ld [hli], a
    dec b
    jr nz, .draw
    ret

Keys:
    ldh [rP1], a
    ldh a, [rP1]
    ldh a, [rP1]
    ldh a, [rP1]
    cpl
    and $f
    ret

; Only licensed titles take part in automatic colorization. Search the
; short checksum table first, then use the fourth letter for collisions.
TitleColors:
    ld hl, SETUP_DELAY
    ld a, [OldCode]
    cp 1
    jr z, .licensed
    cp $33
    jr nz, .default
    dec hl
    ld a, [$0144]
    cp '0'
    jr nz, .default
    ld de, 9
    add hl, de
    ld a, [$0145]
    cp '1'
    jr nz, .default
.licensed
    ; Track the original setup time in machine cycles, as in the
    ; core's skip-boot path. Include title checks and failed matches.
    ld de, 150
    add hl, de
    push hl
    ld hl, Title
    ld b, 16
    xor a
.sum
    add [hl]
    inc hl
    dec b
    jr nz, .sum
    ld [wSum], a
    pop hl
    ld de, TitleSums
    ld b, 79
    ld c, a
.search
    ld a, [de]
    cp c
    jr z, .found
    inc de
    push bc
    ld bc, 12
    add hl, bc
    pop bc
    dec b
    jr nz, .search
    ld de, -8
    add hl, de
    jr .default
.found
    ld a, 79
    sub b
    ld c, a
    cp 65
    jr c, .select
    ld de, 18
    add hl, de
    ld b, 0
.letter
    push hl
    ld hl, Fourth - 65
    add hl, bc
    ld a, [Title + 3]
    cp [hl]
    pop hl
    jr z, .select
    ld de, 23
    add hl, de
    ld a, c
    add 14
    ld c, a
    cp 94
    jr c, .letter
    ld de, -10
    add hl, de
.default
    ld c, 0
.select
    push hl
    ld hl, Selections
    ld b, 0
    add hl, bc
    ld c, [hl]
    ld a, [wButtons]
    and a
    jr nz, .unpack
    ld a, c
.unpack
    ld b, a
    and 31
    ld [wChoice], a
IF DEF(MODEL_CGB0)
    ld [$d006], a
ENDC
    ld a, b
    rlca
    rlca
    rlca
    and 7
    ld [wRoute], a
IF DEF(MODEL_CGB0)
    ld [$d009], a
ENDC
    ; The title determines the initial shuffle time, even when
    ; the player later picks a different palette.
    pop hl
    ld a, c
    ld de, 30 * 6
    bit 5, a
    jr nz, .obj1
    add hl, de
.obj1
    bit 6, a
    jr nz, .replace
    add hl, de
.replace
    bit 7, a
    jr z, .done
    ld de, 30 * 9
    add hl, de
.done
    ret

; Assemble all 30 candidate sets in WRAM bank 2, in the order
; OBJ0, OBJ1, background. The last six offsets stay zero.
BuildWorkArea:
    ld hl, Triplets
    ld de, wOffsets
    ld a, [wRoute]
    ld c, a
.next
    ld a, [hli]
    ld b, a
    inc hl
    ld a, [hl]
    bit 0, c
    jr z, .first
    ld a, b
.first
    ld [de], a
    inc e
    ld a, [hl]
    bit 1, c
    jr z, .second
    ld a, b
.second
    dec hl
    bit 2, c
    jr z, .save
    ld a, [hl]
.save
    ld [de], a
    inc e
    inc hl
    ld a, [hli]
    ld [de], a
    inc e
    ld a, e
    cp 90
    jr nz, .next

    ld de, wColors
    ld c, 0
.expand
    ld h, HIGH(wOffsets)
    ld l, c
    ld l, [hl]
    ld h, HIGH(Windows)
    ld b, 8
    call Copy
    inc c
    ld a, c
    cp 96
    jr nz, .expand
    ret

SetColors:
    ld a, [wChoice]
    ld hl, wColors
    ld de, 24
    inc a
    jr .test
.advance
    add hl, de
.test
    dec a
    jr nz, .advance
    ld a, $80
    ldh [rOBPI], a
    ldh [rBGPI], a
    ld b, 16
.obj
    ld a, [hli]
    ldh [rOBPD], a
    dec b
    jr nz, .obj
    ld b, 8
.bg
    ld a, [hli]
    ldh [rBGPD], a
    dec b
    jr nz, .bg
    ret
