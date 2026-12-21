; A prints a seaside postcard through the Game Boy Printer port.
; Keep STAT and VBlank running during the serial handshake. The wind keeps
; moving the clouds and water while the balloon poses for the picture.
DEF rSB EQU $ff01
DEF rSC EQU $ff02

; The last (hidden) sprite is zeroed at startup. Use its unused flag byte
; to debounce A. The paper spans fixed RAM and the default second bank.
DEF wMailHeld EQU wShadowOAM + 159
SECTION "Paper", WRAM0[$c100]
wPaper: ds $f00
SECTION "Paper end", WRAMX[$d000], BANK[1]
    ds 20 * 18 * 16 - $f00

SECTION "Post office", ROM0[$1b00]
PlayAndPost:
    call AnimateAndPlay
    ld a, $10
    ldh [rP1], a
    ldh a, [rP1]
    ldh a, [rP1]
    ldh a, [rP1]
    cpl
    and 1
    ld hl, wMailHeld
    ld b, [hl]
    ld [hl], a
    ld a, $30
    ldh [rP1], a
    bit 0, b
    ret nz
    bit 0, [hl]
    ret z
    ld a, 15
    call EmptyPacket
    ret c
    call ComposePostcard
    ld a, 1
    call EmptyPacket
    ret c
    call .send
    xor a
    ld hl, wShadowOAM + 92
    ld b, 9 * 4
.hide
    ld [hli], a
    dec b
    jr nz, .hide
    ret

.send
    ld hl, wPaper
    ld a, 9
.strip
    push af
    ; A gull appears over the water as each strip starts. The flock
    ; disperses when the printer finishes or a packet fails.
    push hl
    ld c, a
    ld a, 9
    sub c
    ld e, a
    add a
    add a
    add LOW(wShadowOAM + 92)
    ld l, a
    ld h, HIGH(wShadowOAM)
    ld a, 151
    ld [hli], a
    ld a, e
    swap a
    add 20
    ld [hli], a
    ld a, e
    and 1
    add a
    add 40
    ld [hli], a
    ld [hl], 2
    pop hl
    ld bc, 640
    ld a, 4
    call PrinterPacket
    jr c, .error
    pop af
    dec a
    jr nz, .strip
    ld a, 4
    call EmptyPacket
    ret c
    ld hl, PrintSettings
    ld bc, 4
    ld a, 2
    call PrinterPacket
    ret c
    ; A bounded wait also returns control if an accessory is unplugged.
    ld a, 0
.wait
    push af
    ld a, 15
    call EmptyPacket
    jr c, .error
    bit 1, a
    jr z, .done
    pop af
    dec a
    jr nz, .wait
    ret
.error
.done
    pop af
    ret

PrintSettings:
    db 1, $13, $e4, $40

; Copy the 20×18 postcard from the signed tile map, one strip at a time.
; The landscape has light at index 3. The printer has ink there.
ComposePostcard:
    ld de, wPaper
    ld hl, Map
    ld b, 18
.row
    ld c, 20
.tile
    ld a, [hli]
    xor $80
    push hl
    push bc
    ld l, a
    ld h, 0
    REPT 4
        add hl, hl
    ENDR
    ld bc, Landscape
    add hl, bc
    ld b, 16
.dot
    ld a, [hli]
    cpl
    ld [de], a
    inc de
    dec b
    jr nz, .dot
    pop bc
    pop hl
    dec c
    jr nz, .tile
    ld a, 12
    add l
    ld l, a
    jr nc, .next
    inc h
.next
    dec b
    jr nz, .row

    ; Round the balloon to a tile boundary. Match the two tile halves of
    ; each 8×16 sprite to consecutive rows of paper. Zero is transparent.
    ld hl, wPaper
    ld a, [wY]
    sub 12
    REPT 3
        srl a
    ENDR
    ld bc, 320
.y
    and a
    jr z, .x
    add hl, bc
    dec a
    jr .y
.x
    ld a, [wX]
    sub 4
    and $f8
    add a
    ld c, a
    ld b, 0
    add hl, bc
    ld de, Balloon
    ld b, 4
.group
    ld c, 5
.sprite
    push bc
    call StampTile
    ld bc, 320 - 16
    add hl, bc
    call StampTile
    ld bc, -320
    add hl, bc
    pop bc
    dec c
    jr nz, .sprite
    push bc
    ld bc, 640 - 5 * 16
    add hl, bc
    pop bc
    dec b
    jr nz, .group
    ret

StampTile:
    ld b, 8
.line
    ld a, [de]
    ld c, a
    inc de
    ld a, [de]
    or c
    cpl
    push af
    and [hl]
    or c
    ld [hli], a
    ld a, [de]
    ld c, a
    inc de
    pop af
    and [hl]
    or c
    ld [hli], a
    dec b
    jr nz, .line
    ret

EmptyPacket:
    ld bc, 0

; A = command, BC = length, HL = source (advanced past the payload).
; Return the status in A, with carry on a missing printer or bad packet.
PrinterPacket:
    push af
    ld a, $88
    call PrinterByte
    ld a, $33
    call PrinterByte
    pop af
    ld de, 0
    call CheckedByte
    xor a
    call CheckedByte
    ld a, c
    call CheckedByte
    ld a, b
    call CheckedByte
.data
    ld a, b
    or c
    jr z, .checksum
    ld a, [hli]
    call CheckedByte
    dec bc
    jr .data
.checksum
    ld a, e
    call PrinterByte
    ld a, d
    call PrinterByte
    xor a
    call PrinterByte
    ld b, a
    xor a
    call PrinterByte
    ld c, a
    ld a, b
    cp $81
    jr nz, .error
    ld a, c
    and $f1
    ld a, c
    ret z
.error
    scf
    ret

CheckedByte:
    push af
    add e
    ld e, a
    jr nc, .low
    inc d
.low
    pop af
PrinterByte:
    ldh [rSB], a
    ld a, $81
    ldh [rSC], a
.wait
    ldh a, [rSC]
    bit 7, a
    jr nz, .wait
    ; Leave the printer over 270 microseconds before the next byte.
    ld a, 76
.gap
    dec a
    jr nz, .gap
    ldh a, [rSB]
    ret
