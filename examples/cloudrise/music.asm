; "Headwind" • 16 bars in 4/4. Each sixteenth lasts eight VBlanks.
; Each 32-byte bar contains an eighth-note melody, a repeating four-note
; arpeggio and a bass line. Both pulse channels use the hardware envelope.
; There is no timer IRQ competing with the water and cloud effects.

DEF rNR11 EQU $FF11
DEF rNR12 EQU $FF12
DEF rNR13 EQU $FF13
DEF rNR14 EQU $FF14
DEF rNR21 EQU $FF16
DEF rNR22 EQU $FF17
DEF rNR23 EQU $FF18
DEF rNR24 EQU $FF19
DEF rNR30 EQU $FF1A
DEF rNR32 EQU $FF1C
DEF rNR33 EQU $FF1D
DEF rNR34 EQU $FF1E
DEF rNR42 EQU $FF21
DEF rNR43 EQU $FF22
DEF rNR44 EQU $FF23
DEF rNR50 EQU $FF24
DEF rNR51 EQU $FF25
DEF rNR52 EQU $FF26

SECTION "Music", ROM0[$1600]
LoadScene:
    xor a
    ld [wStep], a
    ldh [rNR52], a
    ld a, $80
    ldh [rNR52], a
    ; Load the 32 bass samples with channel 3 stopped and its DAC off.
    ld hl, Reed
    ld de, $FF30          ; wave RAM spans 16 consecutive registers
    ld bc, 16
    call Copy
    ld a, $80
    ldh [rNR30], a
    ldh [rNR11], a        ; 50% pulse
    ld a, $40
    ldh [rNR21], a        ; 25% pulse
    ldh [rNR32], a        ; half level
    ld a, $A3
    ldh [rNR12], a
    ld a, $62
    ldh [rNR22], a
    ldh [rNR42], a
    ld a, $33
    ldh [rNR50], a
    ld a, $D7             ; pan the drums left and the arpeggio right
    ldh [rNR51], a
    jp PrepareScene

AnimateAndPlay:
    call AnimateGulls
    ld a, [wFrame]
    dec a
    and 7
    ret nz
PlayStep:
    ld hl, wStep
    ld a, [hl]
    inc [hl]
    ld b, a
    ; DE = Score + 32 * bar. Keep the current step in B.
    and $F0
    add a
    ld e, a
    ld a, HIGH(Score)
    adc 0
    ld d, a
    bit 0, b
    jr nz, .arp
    ld a, b
    and 15
    ld l, a
    ld h, 0
    add hl, de
    ld a, [hli]
    ld c, a
    ld a, [hl]
    and a                 ; a tie leaves pitch and envelope untouched
    jr z, .arp
    ld a, c
    ldh [rNR13], a
    ld a, [hl]
    ldh [rNR14], a
.arp
    ld a, b
    and 3
    add a
    add 16
    ld l, a
    ld h, 0
    add hl, de
    ld a, [hli]
    ldh [rNR23], a
    ld a, [hl]
    ldh [rNR24], a
    ld a, b
    and 3
    jr nz, .hat
    ld a, b
    and 12
    rrca
    add 24
    ld l, a
    ld h, 0
    add hl, de
    ld a, [hli]
    ldh [rNR33], a
    ld a, [hl]
    ldh [rNR34], a
    ld a, $65
    bit 2, b
    jr z, .beat
    ld a, $35
    jr .beat
.hat
    ld a, $14
.beat
    ldh [rNR43], a
    ld a, $80
    ldh [rNR44], a
    ret

Reed:
    db $89,$BC,$DE,$FF,$FE,$DC,$BA,$98
    db $77,$76,$54,$32,$10,$01,$24,$67

; Note words combine the trigger bit with 2048 - round(clock / Hz).
; Wave (65,536), low register.
DEF C2 EQU $8416
DEF D2 EQU $8483
DEF E2 EQU $84E5
DEF F2 EQU $8511
DEF G2 EQU $8563
DEF A2 EQU $85AC
DEF B2 EQU $85ED
DEF C3 EQU $860B
; Pulse (131,072), upper register.
DEF G3 EQU $8563
DEF A3 EQU $85AC
DEF B3 EQU $85ED
DEF C4 EQU $860B
DEF D4 EQU $8642
DEF E4 EQU $8672
DEF F4 EQU $8689
DEF G4 EQU $86B2
DEF A4 EQU $86D6
DEF B4 EQU $86F7
DEF C5 EQU $8706
DEF D5 EQU $8721
DEF E5 EQU $8739
DEF F5 EQU $8744
DEF G5 EQU $8759
DEF A5 EQU $876B
DEF B5 EQU $877B
DEF C6 EQU $8783
DEF tie EQU 0

SECTION "Score", ROM0[$1700]
Score:
    ; Melody                            Arpeggio        Bass
    dw E5,G5,tie,A5,G5,E5,D5,C5,       C4,G4,E4,B4,     C2,G2,C3,G2
    dw B4,tie,G4,B4,D5,E5,G5,tie,      E4,B4,G4,D5,     E2,B2,E2,B2
    dw A4,C5,E5,tie,D5,C5,A4,C5,       C4,A4,F4,C5,     F2,C3,F2,C3
    dw B4,D5,G5,tie,tie,E5,D5,tie,     D4,G4,B4,E5,     G2,D2,G2,B2

    dw E5,G5,tie,C6,B5,G5,E5,D5,       C4,G4,E4,B4,     C2,G2,C3,G2
    dw E5,tie,B4,D5,E5,G5,B5,tie,      E4,B4,G4,D5,     E2,B2,E2,B2
    dw A5,G5,E5,tie,D5,C5,A4,E5,       C4,A4,F4,C5,     F2,C3,F2,C3
    dw D5,tie,B4,G4,B4,D5,E5,G5,       D4,B4,G4,D5,     G2,D2,G2,G2

    dw A5,tie,E5,G5,A5,E5,C5,tie,      E4,A4,C5,G4,     A2,E2,A2,G2
    dw B4,G4,B4,tie,E5,D5,B4,G4,       E4,B4,G4,D5,     E2,B2,E2,B2
    dw A4,tie,C5,E5,G5,E5,C5,tie,      F4,C5,A4,E5,     F2,C3,F2,C3
    dw G4,C5,E5,tie,G5,E5,D5,C5,       E4,G4,C5,E5,     G2,C2,G2,E2

    dw D5,E5,F5,tie,A5,G5,F5,D5,       D4,A4,F4,C5,     D2,A2,D2,F2
    dw E5,G5,B5,tie,G5,E5,D5,B4,       E4,B4,G4,D5,     E2,B2,E2,G2
    dw C5,E5,A5,G5,F5,E5,C5,A4,        C4,F4,A4,C5,     F2,C3,F2,D2
    dw B4,D5,tie,G5,E5,D5,C5,tie,      D4,G4,B4,D5,     G2,D2,G2,G2
    ASSERT @ - Score == 16 * 32
