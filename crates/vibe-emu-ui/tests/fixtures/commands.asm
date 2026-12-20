; Small SM83 command fixture. Assemble with RGBDS 1.0 from this directory:
;   rgbasm -Wall -Werror -o ../../../../target/commands.o commands.asm
;   rgblink -n ../../../../target/commands.sym -o commands.gb ../../../../target/commands.o
;   rgbfix -v -p 0 -s -l 0x33 -m 1 -t COMMANDS commands.gb
; Code paths have fixed addresses so the debugger can be checked by hand,
; with or without the generated symbols. No battery or boot ROM required.

SECTION "Short calls", ROM0[$08]
Short:
    inc e
    ret
SECTION "Dispatcher", ROM0[$10]
Dispatch:
    pop hl
    jp hl

SECTION "VBlank", ROM0[$40]
OnVBlank:
    push af
    inc c
    pop af
    reti

SECTION "Entry", ROM0[$100]
    nop
    jp Start
    ds $150 - @, 0
Start:
    di
    ld sp, $DFFE
    xor a
    ld b, a
    ld c, a
    ld d, a
    ld e, a
    ldh [$FF26], a
    call Init
    ldh [$FF0F], a

SECTION "Steps", ROM0[$0160]
Steps:
    nop
    call Outer
    xor a
    call nz, Outer
    call z, Outer
    rst $08
    ld a, b
    ld [$C000], a
    rst $10
    jr Recursion
SECTION "Nested call", ROM0[$0180]
Outer:
    push hl
    call Inner
    inc b
    pop hl
    ret
SECTION "Leaf", ROM0[$0190]
Inner:
    inc d
    ret

SECTION "Recursive calls", ROM0[$01A0]
Recursion:
    ld b, 3
    call Recur
    jp Interrupt
SECTION "Recursive body", ROM0[$01B0]
Recur:
    dec b
    ret z
    call Recur
    inc c
    ret

SECTION "Pending IRQ", ROM0[$0200]
Interrupt:
    di
    ld a, 1
    ld [$FFFF], a
    ldh [$FF0F], a
    ei
    nop
    call Outer
    di
    xor a
    ldh [$FF0F], a
    ei
    nop
WaitVBlank:
    halt
    nop
    di
    xor a
    ld [$FFFF], a
    jp SwitchTest

SECTION "Switched call", ROM0[$0240]
SwitchTest:
    ld a, 1
    ld [$2000], a
    call $4000
    jp Loop
SECTION "Bank one", ROMX[$4000], BANK[1]
SelectBank:
    ld a, 2
    ld [$2000], a
    dec e                  ; same logical PC in the wrong bank
    ret
SECTION "Bank two", ROMX[$4005], BANK[2]
ReturnInTwo:
    inc e
    ret

SECTION "Branches", ROM0[$0280]
Loop:
    inc b
    jr Loop

SECTION "No interrupt", ROM0[$02A0]
Sleep:
    di
    xor a
    ld [$FFFF], a
    ldh [$FF0F], a
    halt
    nop
    jr Sleep

SECTION "Initialize registers and test byte", ROM0[$02B0]
Init:
    ld hl, $1234
    ld [$FFFF], a
    ld [$C000], a
    ret

SECTION "Fault", ROM0[$02C0]
LockUp:
    db $D3

; Isolated exception probes. The headless reference runner patches a JP at
; Steps in a private copy. In the desktop debugger, jump to one address
; directly with F6. All non-fault probes end at the same sentinel.
SECTION "Exception probes", ROM0[$300]
SourceMarker:
    ld a, $40             ; an operand is not a source breakpoint
    ld b, b
    jp Loop
    ds $310 - @, 0
Echo:
    ld a, [$e123]
    jp Loop
    ds $320 - @, 0
Unwritten:
    ld a, [$c000]         ; written by Init
    ld a, [$c001]
    jp Loop
    ds $330 - @, 0
Locked:
    ld a, [$a000]
    jp Loop
    ds $340 - @, 0
BadBank:
    ld a, 1
    ld [$2001], a         ; a valid alias
    ld a, 7
    ld [$2000], a         ; only four banks fitted
    jp Loop
    ds $350 - @, 0
LcdOff:
    xor a
    ldh [$ff40], a
    jp Loop
    ds $360 - @, 0
HaltBug:
    ld a, 1
    ld [$ffff], a
    ldh [$ff0f], a
    halt
    inc e
    jp Loop
    ds $370 - @, 0
IncOam:
    ld hl, $fdff
    inc hl                ; input is still outside OAM
    ld [hli], a
    jp Loop
    ds $380 - @, 0
InaccessibleVram:
    ld hl, $8000
    ld b, 32
.wait
    ld a, [hl]
    dec b
    jr nz, .wait
    jp Loop
    ds $390 - @, 0
SgbStart:
    xor a
    ldh [$ff00], a
    ld a, $30
    ldh [$ff00], a
    ld a, $10
    ldh [$ff00], a
    jp Loop
    ds $3a0 - @, 0
Conflict:
    ld hl, .dma
    ld c, $80
    ld b, .end - .dma
.copy
    ld a, [hli]
    ldh [c], a
    inc c
    dec b
    jr nz, .copy
    jp $ff80
.dma
    ld a, $c0
    ldh [$ff46], a
    nop
    ld a, [$c050]
    ld b, 42
.wait
    dec b
    jr nz, .wait
    jp Loop
.end
