; Four copies of this cartridge use the DMG-07's external clock.
; Player 4 starts a two-byte exchange. Player 2 requests a return to ping.
; Store the same eight bytes in WRAM and battery RAM on all consoles.

SECTION "Entry", ROM0[$100]
    nop
    jp Start

SECTION "Program", ROM0[$150]
Start:
    di
    ld sp, $fffe
    xor a
    ld [wCount], a
.ping
    ; The header clocks in the SIZE reply from the previous status.
    ld a, 2
    call Exchange
    cp $cc
    jr z, .confirm
    cp $fe
    jr nz, .ping
    ld a, $88
    call Exchange
    and $0f
    or $a0
    ld b, a
    ld a, $88
    call Exchange
    ld a, $10
    call Exchange
    cp $f4
    jr nz, .ping

    ; All four status bits are set. Only port four reaches this code.
    ld a, 2
    call Exchange
    cp $fe
    jp nz, Failed
    ld c, 4
.start
    ld a, $aa
    call Exchange
    dec c
    jr nz, .start
    cp $cc
    jp nz, Failed
.confirm
    ld c, 3
.more
    xor a
    call Exchange
    cp $cc
    jp nz, Failed
    dec c
    jr nz, .more

    ; Send the physical port ID and its complement after the first byte.
    xor a
    call Exchange
    ld a, b
    call Exchange
    ld a, b
    cpl
    call Exchange
    ld c, 5
    call Drain

    ; The adapter broadcasts that payload in the following packet.
    ld hl, wResult
    ld c, 8
.read
    xor a
    call Exchange
    ld [hli], a
    dec c
    jr nz, .read

    xor a
    call Exchange
    ld c, 4
.stop
    ld a, b
    cp $a2
    ld a, 0
    jr nz, .send
    dec a
.send
    call Exchange
    dec c
    jr nz, .stop
    ld c, 3
    call Drain

    ld c, 8
.restart
    xor a
    call Exchange
    cp $ff
    jr nz, Failed
    dec c
    jr nz, .restart
    xor a
    call Exchange
    cp $fe
    jr nz, Failed

    ld a, $0a
    ld [$0000], a
    ld hl, wResult
    ld de, $a001
    ld c, 8
.copy
    ld a, [hli]
    ld [de], a
    inc de
    dec c
    jr nz, .copy
    ld a, 8
    ld [$a000], a
    ld [wCount], a
Done:
    jr Done
Failed:
    jr Failed

Drain:
    xor a
    call Exchange
    dec c
    jr nz, Drain
    ret

Exchange:
    ldh [$ff01], a
    ld a, $80
    ldh [$ff02], a
.wait
    ldh a, [$ff02]
    bit 7, a
    jr nz, .wait
    ldh a, [$ff01]
    ret

SECTION "Results", WRAM0[$c000]
wCount: db
wResult: ds 8
