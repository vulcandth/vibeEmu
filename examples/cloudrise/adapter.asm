; Super Game Boy support. See Pan Docs, “Unlocking and Detecting SGB
; Functions”, “Command Packet Transfers” and “VRAM Transfers”.
; Interrupts and LCD are off when we enter and when we return.
SECTION "Super Game Boy", ROM0[$1900]
PrepareScene:
    ; Request a second pad, using the ordinary tile copies for most of
    ; the settling time. A handheld never changes the idle joypad ID.
    ld hl, TwoPads
    call SendPacket
    call LoadPicture
    ldh a, [rP1]
    and 3
    cp 3
    jr nz, .host
    ld a, $10
    ldh [rP1], a
    ldh a, [rP1]
    ldh a, [rP1]
    ld a, $30
    ldh [rP1], a
    ldh a, [rP1]
    ldh a, [rP1]
    and 3
    cp 3
    ret z
.host
    call PacketGap
    ld hl, OnePad
    call Command
    ld hl, Freeze
    call Command

    ; Present tile numbers 0..255 left to right as seen by the adapter.
    ; The hardware reads actual LCD pixels, skipping 12 columns per row.
    ld hl, $9800
    ld de, 12
    xor a
.row
    ld b, 20
.column
    ld [hli], a
    inc a
    jr z, .ready
    dec b
    jr nz, .column
    add hl, de
    jr .row
.ready
    ld a, $e4
    ldh [rBGP], a
    ld hl, BorderTiles
    ld de, Characters
    call Upload
    ld hl, BorderMap
    ld de, Picture
    call Upload
    ld hl, Sky
    call Command
    ld hl, Sea
    call Command
    ld hl, Bands
    call Command

    ; Leave the same unused sprite tiles on every model.
    ld hl, $8000 + Balloon.end - Balloon
.blank
    xor a
    ld [hli], a
    ld a, h
    cp $88
    jr nz, .blank
    call LoadPicture
    ld a, [wColor]
    and a
    jr nz, .done
    ; In the middle sky the balloon shares a palette with the clouds.
    ; Reserve the two darkest shades for its outline and red silk.
    ; Duplicate only the sky tiles so the distant shore stays dark.
    ASSERT Landscape.end - Landscape <= $9300 - $8800
    ASSERT Landscape.sun - Landscape <= $9800 - $9300
    ld hl, $8800
    ld de, $9300
    ld bc, (Landscape.sun - Landscape) / 2
.cloud
    inc hl
    ld a, [hli]
    ld [de], a
    inc de
    ld a, $ff
    ld [de], a
    inc de
    dec bc
    ld a, b
    or c
    jr nz, .cloud
    ld hl, $9800 + 3 * 32
    ld b, 3 * 32
.sky
    ld a, [hl]
    add ($9300 - $8800) / 16
    ld [hli], a
    dec b
    jr nz, .sky
.done
    ld hl, Unfreeze
    jp Command

; A 4 KiB SNES transfer uses a literal monochrome picture. Keep
; the screen frozen until the host has captured both complete blocks.
Upload:
    push de
    ld de, $8000
    ld bc, 4096
    call Copy
    pop hl
    ld a, $91
    ldh [rLCDC], a
    call SendPacket
    ld b, 7
.frame
    xor a
    ldh [rIF], a
.wait
    ldh a, [rIF]
    rra
    jr nc, .wait
    dec b
    jr nz, .frame
    xor a
    ldh [rLCDC], a
    ret

Command:
    call SendPacket
PacketGap:
    ; At least 60 ms, including on the slightly faster original SGB.
    ld bc, 11000
.loop
    dec bc
    ld a, b
    or c
    jr nz, .loop
    ret

; One 16-byte packet on the joypad select lines, low bit first.
SendPacket:
    xor a
    ldh [rP1], a
    ld a, $30
    ldh [rP1], a
    ld b, 16
.byte
    ld c, [hl]
    inc hl
    ld d, 8
.bit
    srl c
    ld a, $10
    jr c, .write
    ld a, $20
.write
    ldh [rP1], a
    ld a, $30
    ldh [rP1], a
    nop                  ; Allow 15 M-cycles between pulses.
    dec d
    jr nz, .bit
    dec b
    jr nz, .byte
    ; The final bit has no byte reload to space out the stop pulse.
    REPT 4
        nop
    ENDR
    ld a, $20
    ldh [rP1], a
    ld a, $30
    ldh [rP1], a
    ret

MACRO packet
\1:
    db (\2 << 3) | 1, \3
    ds 14, 0
ENDM

    packet TwoPads,    $11, 1  ; MLT_REQ
    packet OnePad,     $11, 0
    packet Freeze,     $17, 1  ; MASK_EN
    packet Unfreeze,   $17, 0
    packet Characters, $13, 0  ; CHR_TRN (tiles 0–127)
    packet Picture,    $14, 0  ; PCT_TRN

; The lightest shade is shared. The other three change with each
; horizontal band, so the balloon takes on the colors of the sky.
Sky:
    db $01                    ; PAL01, headland and lower sky
    colors $FFF4C8, $FFB478, $C55B76, $39214F
    colors $D790C9, $DF4565, $4E275C
    db 0
    ASSERT @ - Sky == 16
Sea:
    db $09                    ; PAL23, upper sky and water
    colors $FFF4C8, $F2A1BB, $8671C2, $514F9F
    colors $ED8D9D, $935DA7, $433571
    db 0
    ASSERT @ - Sea == 16
Bands:
    db $29, 12                ; ATTR_LIN, leave rows 6–11 on palette zero
    FOR line, 6
        db $80 | ((2 - (line >= 3)) << 5) | line
    ENDR
    FOR line, 12, 18
        db $e0 | line
    ENDR
    ds 2, 0
    ASSERT @ - Bands == 16
