; Original two-cartridge test for scripts/check_link_cable.py.
; MASTER supplies the serial clock. FAST selects Game Boy Color high speed.
; Write the completed byte count and the received payload at $c000.
SECTION "Entry", ROM0[$100]
    nop
    jp Start
SECTION "Program", ROM0[$150]
Start:
    di
    ld sp,$fffe
    ld hl,wResult
    ld c,8
    xor a
.clear
    ld [hli],a
    dec c
    jr nz,.clear
    ld [wCount],a
IF MASTER && DOUBLE
    ; Change CPU speed only on the machine driving SCK. A failure to
    ; change speed must not pass as the normal CPU speed case.
    ld [$ffff],a
    ld a,$30
    ldh [$ff00],a
    ld a,1
    ldh [$ff4d],a
    stop
    ldh a,[$ff4d]
    bit 7,a
    jp z,Done
ENDC
; Give two linked headless processes time to attach before any master byte.
IF MASTER
    ld b,36
ELSE
    ld b,2
ENDC
.delay
    call SleepFrame
    dec b
    jr nz,.delay
    ld hl,Data
    ld de,wResult
.loop
    ld a,[hli]
    ldh [$ff01],a
    ld a,$80 + MASTER + (FAST * 2)
    ldh [$ff02],a
.wait
    ldh a,[$ff02]
    bit 7,a
    jr nz,.wait
    ldh a,[$ff01]
    ld [de],a
    inc de
    ld a,[wCount]
    inc a
    ld [wCount],a
    cp 8
    jr z,.complete
IF MASTER && GAP
    call SleepFrame
ELIF MASTER && FAST && SETTLE > 0
    ; Let the receiver arm its next byte before the fast clock starts.
    ld c,SETTLE
.settle
    ld b,64
.waitMore
    dec b
    jr nz,.waitMore
    dec c
    jr nz,.settle
ENDC
    jr .loop
.complete
IF DEF(BATTERY)
    ; A physical frontend can read the result through its normal save
    ; path without adding debugger access to the Android JNI interface.
    ld a,$0a
    ld [$0000],a
    ld hl,wCount
    ld de,$a000
    ld c,9
.copy
    ld a,[hli]
    ld [de],a
    inc de
    dec c
    jr nz,.copy
ENDC
    jp Done

SleepFrame:
    ldh a,[$ff44]
    cp 144
    jr nc,SleepFrame
.vblank
    ldh a,[$ff44]
    cp 144
    jr c,.vblank
    ret

Data:
IF MASTER
    db $3d,$ff,$00,$91,$72,$b1,$07,$66
ELSE
    db $4c,$00,$ff,$13,$24,$a9,$54,$7c
ENDC

SECTION "Exit",ROM0[$200]
Done:
    jr Done

SECTION "Results", WRAM0[$c000]
wCount: db
wResult: ds 8
