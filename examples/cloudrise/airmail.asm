; Cloudrise • Air Mail
; The pilot has three tides to deliver the island post. A releases a
; letter. Hold B to fold its wings: it drops faster and ignores the wind.
DEF Title       EQU 0
DEF Photo       EQU 1
DEF Playing     EQU 2
DEF Paused      EQU 3
DEF NextPort    EQU 4
DEF Home        EQU 5
DEF Late        EQU 6
DEF Briefing    EQU 7

; Paper for the printer ends at $d780. The incoming frame is committed
; as a unit in VBlank, so a letter never lands on a half-drawn boat.
SECTION "Mail", WRAMX[$d800], BANK[1]
wPanel:     ds 100
wWeather:   ds 1
wMode:      ds 1
wPad:       ds 1
wNewKeys:   ds 1
wBest:      ds 1
wLeg:       ds 1
wScore:     ds 1   ; tens of points, packed BCD
wChain:     ds 1
wLeft:      ds 1
wTime:      ds 1   ; seconds, packed BCD
wSecond:    ds 1
wBoat:      ds 1   ; centre in screen coordinates
wFraction:  ds 1
wSail:      ds 1   ; 0 east, 1 west
wWind:      ds 1   ; signed quarter pixels per tick
wMailY:     ds 1   ; 0 when unloaded
wMailX:     ds 1
wBlow:      ds 1
wFolded:    ds 1
wFX:        ds 1
wFlash:     ds 1
wReward:    ds 1
wDelay:     ds 1
wPickup:    ds 1   ; X of the next flying letter, 0 while carrying one
wAltitude:  ds 1
wFlightY:   ds 1
wEndMail:
    ASSERT wEndMail <= $d900

SECTION "Air mail", ROM0[$1d00]
OpenPostOffice:
    call LoadScene
    xor a
    ld hl, wPanel
    ld b, wEndMail - wPanel
.clear
    ld [hli], a
    dec b
    jr nz, .clear
    call BuildHarbor
    ld hl, Welcome
    call SetPanel
    ; Clear the hidden map before enabling the LCD for the very first frame.
    ld hl, wPanel
    FOR row, 5
        ld de, $9c00 + 32 * row
        ld bc, 20
        call Copy
    ENDR
    ret

; Edge detection for the face buttons. D-pad and B (dive) are continuous.
Pilot:
    ld a, $10
    ldh [rP1], a
    ldh a, [rP1]
    ldh a, [rP1]
    ldh a, [rP1]
    cpl
    and 15
    ld b, a
    ld hl, wPad
    xor [hl]
    and b
    ld [wNewKeys], a
    ld [hl], b
    ld a, $30
    ldh [rP1], a
    ld a, [wMode]
    cp Photo
    jp z, Steer
    cp Playing
    jr z, .steer
    cp Title
    ret nz
.steer
    call Steer
    ld hl, wY
    ld a, [hl]
    cp 53
    ret c
    ld [hl], 52
    ret

MailFrame:
    ld a, [wMode]
    cp Playing
    jp z, FlyRoute
    cp Photo
    jr z, .photo
    cp Title
    jr nz, .menu
    ld a, [wNewKeys]
    and $06                 ; B or Select: hide the title for a postcard
    jr z, .tryStart
    ld a, Photo
    ld [wMode], a
    ld [wWeather], a
    jp AnimateAndPlay
.tryStart
    ld a, [wNewKeys]
    bit 3, a
    jp z, PlayAndPost        ; A still prints from the title
    call AnimateAndPlay
    ld a, Briefing
    ld [wMode], a
    ld hl, Instructions
    jp SetPanel
.photo
    ld a, [wNewKeys]
    and $0e
    jp z, PlayAndPost
    call AnimateAndPlay
    jp ReturnHome
.menu
    call AnimateAndPlay
    ld a, [wMode]
    cp Home
    jr nz, .choose
    call Celebrate
    ld a, [wNewKeys]
    bit 0, a
    jp nz, PrintMail
.choose
    ld a, [wNewKeys]
    and a
    ret z
    and $06
    jp nz, ReturnHome
    ld a, [wMode]
    cp Paused
    jp z, ResumeRoute
    cp NextPort
    jr nz, .newGame
    ld hl, wLeg
    inc [hl]
    jp CastOff
.newGame
    ld a, 1
    ld [wLeg], a
    xor a
    ld [wScore], a
CastOff:
    ld a, 40
    ld [wX], a
    ld a, 27
    ld [wY], a
    ld a, 18
    ld [wBoat], a
    ; Border uploads and time spent at the title must not affect the
    ; bob of the basket, the wind or the timing of the first letter.
    xor a
    ld [wFrame], a
    ld [wChain], a
    ld [wPickup], a
    ld [wFraction], a
    ld [wSail], a
    ld [wMailY], a
    ld [wFX], a
    ld [wDelay], a
    ld [wFlash], a
    ld a, 60
    ld [wSecond], a
    ld a, [wLeg]
    ld [wWeather], a
    add 2
    ld [wLeft], a
    ld a, $30
    ld [wTime], a
    call WeatherVane
    call DrawBalloon
ResumeRoute:
    ld a, Playing
    ld [wMode], a
    jp DrawPort

ReturnHome:
    xor a
    ld [wMode], a
    ld [wMailY], a
    inc a
    ld [wWeather], a
    ld hl, Welcome
    jp SetPanel

FlyRoute:
    call AnimateAndPlay
    ld a, [wNewKeys]
    bit 3, a
    jr z, .tick
    ld a, Paused
    ld hl, PauseCard
    jp StopClock
.tick
    ld hl, wDelay
    ld a, [hl]
    and a
    jr z, .clock
    dec [hl]
    jp nz, DrawPort
    ld a, [wLeg]
    cp 3
    ld a, NextPort
    ld hl, Docked
    jp nz, StopClock
    ld a, Home
    ld hl, Victory
    call StopClock
    ld a, [wScore]
    ld hl, Bronze
    cp $34
    jr c, .award
    ld hl, Silver
    cp $45
    jr c, .award
    ld hl, Gold
    cp $54
    jr c, .award
    ld hl, Perfect
.award
    ld de, wPanel
    ld bc, 20
    jp Copy
.clock
    ld hl, wSecond
    dec [hl]
    jr nz, .sail
    ld [hl], 60
    ld a, [wTime]
    sub 1
    daa
    ld [wTime], a
    and a
    jr nz, .sail
    ld a, Late
    ld hl, Overdue
    jp StopClock
.sail
    call Sail
    ld hl, wFlash
    ld a, [hl]
    and a
    jr z, .drop
    dec [hl]
.drop
    ld a, [wPickup]
    and a
    jr z, .loaded
    call Catch
    jp DrawPort
.loaded
    ld a, [wMailY]
    and a
    jr nz, .fall
    ld a, [wNewKeys]
    bit 0, a
    jr z, .draw
    ; Release from the animated basket, including its vertical bob.
    ld a, [wShadowOAM]
    add 47
    ld [wMailY], a
    ld a, [wX]
    add 12
    ld [wMailX], a
    xor a
    ld [wBlow], a
    ld [wFolded], a
    ld [wFlash], a
    jr .draw
.fall
    call Letter
.draw
    jp DrawPort

Sail:
    ld a, [wLeg]
    ld b, 88
    dec a
    jr z, .step
    ld b, 144
    dec a
    jr z, .step
    ld b, 196
.step
    ld hl, wFraction
    ld a, [hl]
    add b
    ld [hl], a
    ret nc
    ld a, [wSail]
    ld hl, wBoat
    and a
    jr nz, .west
    inc [hl]
    ld a, [hl]
    cp 145
    ret c
    ld a, 1
    ld [wSail], a
    ret
.west
    dec [hl]
    ld a, [hl]
    cp 16
    ret nc
    xor a
    ld [wSail], a
    ret

; New bearings apply only after the previous letter has landed. A player
; can watch the pennant at any time and predict the full flight.
WeatherVane:
    ld a, [wLeg]
    dec a
    ld a, 0
    jr z, .set
    ld b, 2
    ld a, [wLeg]
    bit 0, a
    jr z, .direction
    ld b, 4
.direction
    ld a, [wLeft]
    and 1
    ld a, b
    jr nz, .set
    cpl
    inc a
.set
    ld [wWind], a
    ret

Letter:
    ld a, [wPad]
    bit 1, a
    jr z, .drift
    ld a, 1
    ld [wFolded], a
    ld b, 3
    jr .fall
.drift
    ld hl, wBlow
    ld a, [wWind]
    add [hl]
    ld b, a
    and 3
    ld [hl], a
    sra b
    sra b
    ld hl, wMailX
    ld a, [hl]
    add b
    ld [hl], a
    cp 160
    jr nc, Missed
    ld b, 1
.fall
    ld hl, wMailY
    ld a, [hl]
    add b
    ld [hl], a
    cp 113
    ret c
    ; Touch the deck, with a small allowance for the edge of the stamp.
    ld a, [wBoat]
    ld b, a
    ld a, [wMailX]
    sub b
    jr nc, .distance
    cpl
    inc a
.distance
    cp 14
    jr nc, Missed
    ; A clean centre, open wings and up to three links in the chain
    ; each add ten points. One delivery is worth 10..60.
    ld b, 1
    cp 5
    jr nc, .wing
    inc b
.wing
    ld a, [wFolded]
    and a
    jr nz, .chain
    inc b
.chain
    ld hl, wChain
    ld a, [hl]
    add b
    ld [wReward], a
    ld b, a
    ld a, [hl]
    cp 3
    jr nc, .score
    inc [hl]
.score
    ld a, [wScore]
    add b
    daa
    ld [wScore], a
    ld hl, wBest
    cp [hl]
    jr c, .quiver
    ld [hl], a
.quiver
    ld a, 1
    ld [wFX], a
    ld hl, wLeft
    dec [hl]
    jr nz, .again
    ld a, 45
    ld [wDelay], a
.again
    ld a, [wLeft]
    and a
    call nz, Dispatch
    call WeatherVane
    ld a, $9b
    ldh [rNR23], a
    ld a, $87
    ldh [rNR24], a
    jr Impact
Missed:
    call Dispatch
    xor a
    ld [wFX], a
    ld [wChain], a
    ld a, $44
    ldh [rNR43], a
    ld a, $80
    ldh [rNR44], a
Impact:
    xor a
    ld [wMailY], a
    ld a, 28
    ld [wFlash], a
    ret

; Between drops a winged envelope crosses the bay. Send it to the far
; side so the player must leave the boat. Touch it with the balloon or basket.
Dispatch:
    ld a, [wX]
    cp 68
    ld a, 116
    jr c, .edge
    ld a, 36
.edge
    ld [wPickup], a
    ld a, [wLeft]
    ld hl, wLeg
    add [hl]
    and 1
    ld a, 20
    jr z, .height
    ld a, 82
.height
    ld [wAltitude], a
    ld [wFlightY], a
    ret

Catch:
    ld a, [wFrame]
    srl a
    and 63
    ld l, a
    ld h, HIGH(Sine)
    ld a, [wAltitude]
    add [hl]
    ld [wFlightY], a
    ld a, [wPickup]
    ld b, a
    ld a, [wX]
    add 12
    sub b
    add 21
    cp 43
    ret nc
    ld a, [wShadowOAM] ; 16 pixel OAM bias, 64 pixel balloon
    ld hl, wFlightY
    sub [hl]
    add 46
    cp 61
    ret nc
    xor a
    ld [wPickup], a
    ld a, $50
    ldh [rNR23], a
    ld a, $87
    ldh [rNR24], a
    ret

StopClock:
    ld [wMode], a
    push af
    call SetPanel
    pop af
    cp Paused
    ret z
    ld de, wPanel + 2 * 20 + 5
    ld a, [wScore]
    call TwoDigits
    ld de, wPanel + 2 * 20 + 15
    ld a, [wBest]
    jp TwoDigits

SetPanel:
    xor a
    FOR i, 6
        ld [wShadowOAM + 92 + i * 4], a
    ENDR
    ld de, wPanel
    ld bc, 100
    jp Copy

; A burst either side of the tower. The last sparkle flies off before
; the next burst starts. All eight objects use the same twinkle tile.
Celebrate:
    ld a, [wFrame]
    ld b, a
    and 31
    ld e, a
    ld c, 30
    bit 5, b
    jr z, .west
    ld c, 136
.west
    ld d, 51
    bit 6, b
    jr z, .rise
    ld d, 72
.rise
    ld hl, wShadowOAM + 80
    FOR point, 8
        ld a, d
        IF point == 7 || point == 5
            ld a, e
            srl a
            cpl
            add d
        ELIF point == 1 || point == 3
            ld a, e
            srl a
            add d
        ELIF point == 6
            sub e
        ELIF point == 2
            add e
        ENDC
        ld [hli], a
        ld a, c
        IF point == 3 || point == 5
            ld a, e
            srl a
            cpl
            add c
        ELIF point == 1 || point == 7
            ld a, e
            srl a
            add c
        ELIF point == 0
            add e
        ELIF point == 4
            sub e
        ENDC
        ld [hli], a
        ld a, 56
        ld [hli], a
        ld a, 5
        ld [hli], a
    ENDR
    ret

; The route card and printer use exactly the same stamp. White paper
; has the opposite contrast to the HUD, so copy ink without inverting.
Endorse:
    ld a, [wMode]
    cp Home
    ret nz
    ld de, wPaper + 16 * 320
    ld hl, wPanel
    call .line
    ld hl, wPanel + 2 * 20
.line
    ld b, 20
.tile
    ld a, [hli]
    push hl
    push bc
    sub Letter0
    ld l, a
    ld h, 0
    REPT 4
        add hl, hl
    ENDR
    ld bc, TypeCase
    add hl, bc
    ld bc, 16
    call Copy
    pop bc
    pop hl
    dec b
    jr nz, .tile
    ret

PUSHC
SETCHARMAP Post
Welcome:
    ds 4, LetterSpace
    FOR col, 12
        db Masthead + 0 + col
    ENDR
    ds 4, LetterSpace
    ds 4, LetterSpace
    FOR col, 12
        db Masthead + 12 + col
    ENDR
    ds 4, LetterSpace
    db "                    "
    db "  START  AIR MAIL   "
    db "  A PRINT    B FLY  "
    ASSERT @ - Welcome == 100
Instructions:
    db "   CATCH THE MAIL   "
    db " A DROP ONTO BOAT   "
    db " B DIVE PAST WIND   "
    db "                    "
    db "  START  TAKE OFF   "
    ASSERT @ - Instructions == 100
PauseCard:
    db "       PAUSED       "
    db "                    "
    db "  START   CONTINUE  "
    db " B   RETURN TO PORT "
    db "                    "
    ASSERT @ - PauseCard == 100
Docked:
    db "   ROUTE COMPLETE   "
    db "                    "
    db " PTS 000  BEST 000  "
    db "                    "
    db " START  NEXT ROUTE  "
    ASSERT @ - Docked == 100
Victory:
    ds 20, LetterSpace
    db "                    "
    db " PTS 000  BEST 000  "
    db "                    "
    db " A PRINT  START FLY "
    ASSERT @ - Victory == 100
Overdue:
    db "    OUT OF TIME     "
    db "                    "
    db " PTS 000  BEST 000  "
    db "                    "
    db " A RETRY   B PORT   "
    ASSERT @ - Overdue == 100
RouteHud:
    db " 1/3  MAIL 0    30S "
    db "             PT 000 "
    ASSERT @ - RouteHud == 40
Bronze:  db "    BRONZE WINGS    "
Silver:  db "    SILVER WINGS    "
Gold:    db "     GOLD WINGS     "
Perfect: db "   PERFECT FLIGHT!  "
SplashText: db "MISS"
FetchText:  db "GET MAIL  "
ReadyText:  db "A  DROP   "
POPC
