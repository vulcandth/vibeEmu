; Game Boy I/O ports used by the vibeEmu startup firmware.
DEF rP1   EQU $ff00
DEF rDIV  EQU $ff04
DEF rIF   EQU $ff0f
DEF rNR11 EQU $ff11
DEF rNR12 EQU $ff12
DEF rNR13 EQU $ff13
DEF rNR14 EQU $ff14
DEF rNR50 EQU $ff24
DEF rNR51 EQU $ff25
DEF rNR52 EQU $ff26
DEF rLCDC EQU $ff40
DEF rSCY  EQU $ff42
DEF rLY   EQU $ff44
DEF rBGP  EQU $ff47
DEF rKEY0 EQU $ff4c
DEF rVBK  EQU $ff4f
DEF rBOOT EQU $ff50
DEF rBGPI EQU $ff68
DEF rBGPD EQU $ff69
DEF rOBPI EQU $ff6a
DEF rOBPD EQU $ff6b
DEF rOPRI EQU $ff6c
DEF rSVBK EQU $ff70

DEF HeaderArt EQU $0104
DEF Title     EQU $0134
DEF ColorFlag EQU $0143
DEF OldCode   EQU $014b
DEF Checksum  EQU $014d

MACRO enable_sound
    ld a, $80
    ldh [rNR52], a
    ldh [rNR11], a
    ld a, $f3
    ldh [rNR12], a
    ldh [rNR51], a
    ld a, $77
    ldh [rNR50], a
ENDM

MACRO start_lcd
    ld a, $91
    ldh [rLCDC], a
ENDM
