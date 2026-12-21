; Cloudrise • Super Game Boy border, drawn in 8-pixel strips.
; Each SNES tile stores two pairs of bitplanes. Read the strips like
; pixel art, with hex digits indexing the palettes below the map.
SECTION "Coastline tiles", ROMX[$4000], BANK[1]
BorderTiles:

MACRO band
    DEF \1 EQU (@ - BorderTiles) / 32
    SHIFT
    ASSERT _NARG == 8 && STRLEN(\1) % 8 == 0
    FOR col, 0, STRLEN(\1), 8
        FOR plane, 0, 4, 2
            FOR row, 1, 9
                ASSERT STRLEN(\<row>) == STRLEN(\1)
                DEF packed = 0
                FOR x, col, col+8
                    DEF ink = STRFIND("0123456789ABCDEF", STRSLICE(\<row>, x, x+1))
                    ASSERT ink >= 0
                    REDEF packed = (packed << 1) | ((ink >> plane) & 1) | (((ink >> (plane+1)) & 1) << 8)
                    PURGE ink
                ENDR
                dw packed
                PURGE packed
            ENDR
        ENDR
    ENDR
ENDM

MACRO wash
    band \1, \2, \2, \2, \2, \2, \2, \2, \2
ENDM

    wash ClearTile, "00000000"
    wash BlackLine, "FFFFFFFF"
    wash Deep,      "11111111"
    wash Air,       "22222222"
    wash Violet,    "33333333"
    wash Blue,      "44444444"
    wash Lilac,     "55555555"
    wash Mauve,     "66666666"
    wash Rose,      "77777777"
    wash Peach,     "88888888"
    wash Blush,     "99999999"
    wash Honey,     "AAAAAAAA"
    wash GlowTile,  "BBBBBBBB"

; Three sizes of star and the two falling stars either side of the title.
    band Stars, \
    "2222222222222222222222222222222222222222", \
    "2222222222222222222B22222222222222222B22", \
    "22222222222A2222222C2222222222222222ACB2", \
    "2222222222BCB22222BCB2222222222222252A22", \
    "2222C222222A22222BCCCBB22222222222522222", \
    "222222222222222222BCB2222222222352222222", \
    "2222222222222222222C22222222235222222222", \
    "2222222222222222222B22222223522222222222"

; A small hand-lettered wordmark. Double each dot, darken the lower
; half, and drop the shadow two pixels beneath each stroke.
DEF type0 EQUS "\"........................................................\""
DEF type1 EQUS "\"...###..#......###..#...#.####..####..###...####.#####..\""
DEF type2 EQUS "\"..#...#.#.....#...#.#...#.#...#.#...#..#...#.....#......\""
DEF type3 EQUS "\"..#.....#.....#...#.#...#.#...#.#...#..#...#.....#......\""
DEF type4 EQUS "\"..#.....#.....#...#.#...#.#...#.####...#....###..####...\""
DEF type5 EQUS "\"..#.....#.....#...#.#...#.#...#.#.#....#.......#.#......\""
DEF type6 EQUS "\"..#...#.#.....#...#.#...#.#...#.#..#...#.......#.#......\""
DEF type7 EQUS "\"...###..#####..###...###..####..#...#.###..####..#####..\""
DEF type8 EQUS "\"........................................................\""

    FOR half, 0, 2
        FOR line, 1, 5
            DEF cur = half * 4 + line
            DEF prev = cur - 1
            DEF stroke EQUS "\"\""
            FOR bitX, 0, 56
                IF STRCMP(STRSLICE(type{d:cur}, bitX, bitX+1), "#") == 0
                    IF cur <= 4
                        REDEF stroke EQUS STRFMT("\"%sCC\"", stroke)
                    ELSE
                        REDEF stroke EQUS STRFMT("\"%sBB\"", stroke)
                    ENDC
                ELIF STRCMP(STRSLICE(type{d:prev}, bitX, bitX+1), "#") == 0
                    REDEF stroke EQUS STRFMT("\"%sDD\"", stroke)
                ELSE
                    REDEF stroke EQUS STRFMT("\"%s22\"", stroke)
                ENDC
            ENDR
            DEF text{d:line} EQUS STRFMT("\"%s\"", stroke)
            PURGE stroke, cur, prev
        ENDR
        band Letters{d:half}, text1, text1, text2, text2, text3, text3, text4, text4
        PURGE text1, text2, text3, text4
    ENDR

; A slim inset gilded picture frame with bright corner pins.
    band Edge, \
    "33333333333333333333333333333333", \
    "33333333333333333333333333333333", \
    "33333333333333333333333333333333", \
    "33333111111111111111111111111111", \
    "33331BBBBBBBBBBBBBBCCBBBBBBBBBBA", \
    "3331BCBAAAAAAAAAAABCCBAAAAAAAAA8", \
    "3331BBB1111111111111111111111111", \
    "3331BA11111111111111111111111111"
    wash NightRail, "1111BA11"
    wash Rail, "3331BA114441BA115551BA116661BA117771BA118881BA119991BA11AAA1BA11BBB1BA112221BA11"

    band SgbHaze, \
    "22222222222222222222222222222222", \
    "22222222222222222222B22222222222", \
    "22222222222222222222222222222222", \
    "22222222222222222222222222222333", \
    "22223333333333222222222222222222", \
    "22222222333333333332222222223333", \
    "33333333333333333333333333333333", \
    "33333333333333333333333333333333"

    band SgbCloud, \
    "55555555555555555555555555555555", \
    "55555555555EEEEE5555555555555555", \
    "555555555EE99999EE55555555555555", \
    "55555EEEE999999999EEEE5555555555", \
    "555EE99999999999999999EEEE555555", \
    "55E99999999999999999999999E55555", \
    "EEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEE", \
    "55555555555555555555555555555555"
    band Finch, \
    "66666666666666666666666666666666", \
    "66666666666666666666666666666666", \
    "66666666666666666666666666666666", \
    "66333666663336666666666336633666", \
    "66666336636666666666666663366666", \
    "66666663366666666666666666666666", \
    "66666666666666666666666666666666", \
    "66666666666666666666666666666666"
    band Streamer, \
    "88888888888888888888888888888888", \
    "88888888888888888888888888888888", \
    "8888888888888888EEEEEE8888888888", \
    "88888888888888888888888888888888", \
    "88888EEEEEEEEEE88888888888888888", \
    "8EEEEEEEEEEEEEEEEEEEEEEEE8888888", \
    "88888888888888888888888888888888", \
    "88888888888888888888888888888888"

; A harbor town, two cypress groves and their reflections.
    band TownTop, \
    "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", \
    "AAAAAAAAAAAAAAAAAAAAAAAAAAAAA1AAAAAAAAAA", \
    "AAAAAAAAAAAAAA1AAAAAAAAAAAAAA1AAAAAAAAAA", \
    "AAAAAAAAAAAAAA1AAAAAAAAAAAAA111AAAAAAAAA", \
    "AAAAAA1AAAAAA111AAAAAAAAAAA31111AAAAAAAA", \
    "AAAAAA1AAAAA11111AAAAAAAAA3311111AAAAAAA", \
    "AAAAA111AAAAA1A1AAAAAAAAA333111111AAAAAA", \
    "AAAA11111AAAA1C1AAAAAAAA33331111111AAAAA"
    band Town, \
    "BBB1111111BB11111BBBBBB3333311111111BBBB", \
    "BB111111111B11111BBBBB111111111111111BBB", \
    "BB33441111BBB1313BBBBB43333311111111BBBB", \
    "BB3CC41B11BBB1313BBBBB43AA3311B11B11BBBB", \
    "113CC41111111111111BBB43AA3311111111111B", \
    "1133341111551111111111433333111111111111", \
    "1111111111111111111111111111111111111111", \
    "1111111111111111111111111111111111111111"
    band Pines, \
    "9999919999999999999999999999999999999999", \
    "9999919999999999999919999999999999999999", \
    "9999111999999999999919999999999999999999", \
    "9999111999991999999111999999999999999999", \
    "9991111199991999999111999999999999999999", \
    "9999111999911199991111199999999999999999", \
    "9991111199911199999111999999999999999999", \
    "9911111119111119911111999999999999999999"
    band Point, \
    "AAA11111AAA111AAA111111AAAAAAAAAAAAAAAAA", \
    "AA1111111A11111AA11111AAAAAAAAAAAAAAAAAA", \
    "A1111111111111111111111AAAAAAAAAAAAAAAAA", \
    "111111111111111111111111AAAAAAAAAAAAAAAA", \
    "11111111111111111111111111AAAAAAAAA11AAA", \
    "1111111111111111111111111111AAAAA111111A", \
    "1111111111111111111111111111111111111111", \
    "1111111111111111111111111111111111111111"
    band Coast, \
    "1111111111111111111111111111111111111111", \
    "7111111111711111111111171111111111111111", \
    "7771111777771111111117777711111177111111", \
    "8888888888888888888888888888888888888888", \
    "888A888888888888888888888888888888888888", \
    "8888BBB88888888888AAA88888888B8888888B88", \
    "8888888888888888888888888888888888888888", \
    "888B8888888888888888B8888888888888888888"

    band Glimmer, \
    "66666666666666666666666666666666", \
    "66666666666666666666666666666666", \
    "6668866666666666666666666AAA6666", \
    "66666666666666666666666666666666", \
    "66666666666666666666666886666666", \
    "66666666666888886666666666666666", \
    "66666666666666666666666666666666", \
    "66666666666666666666666666666666"
    band Waves, \
    "33333333333333333333333333333333", \
    "33333333333333333333333333333333", \
    "33333333333333333333333333333333", \
    "33333333666333333333333333333333", \
    "33333333333333333333333333333333", \
    "33333333333333333333555553333333", \
    "34444333333333333333333333333333", \
    "33333333333333333333333333333333"
    band Sailing, \
    "33333333333333331333333333333333", \
    "33333333333333331CC3333333333333", \
    "333333333333333C1333333333333333", \
    "33333333333333CC1B33333333333333", \
    "3333333333333CCC1BB3333333333333", \
    "333333333333CCCC1BBB333333333333", \
    "33333333333CCCCC1BBBB33333333333", \
    "3333333333CCCCCC1BBBBB3333333333"
    band Hull, \
    "333333333CCCCCCC1BBBBBB333333333", \
    "33333333CCCCCCCC1BBBBBBB33333333", \
    "33333333333333331333333333333333", \
    "33333311111111111111111111133333", \
    "33333331111111111111111111333333", \
    "33333333111111111111111113333333", \
    "33333333333388888833333333333333", \
    "33333333355533333355555533333333"

    ASSERT @ - BorderTiles <= $1000
    ds $1000 - (@ - BorderTiles), 0

SECTION "Coastline map", ROMX[$5000], BANK[1]
BorderMap:
DEF FlipX EQU $4000
DEF FlipY EQU $8000
DEF SkyBank EQU 4 << 10
DEF LandBank EQU 5 << 10
DEF SeaBank EQU 6 << 10

MACRO cells
    REPT _NARG
        dw inkBank | (\1)
        SHIFT
    ENDR
ENDM
MACRO fillRow
    REPT \1
        cells \2
    ENDR
ENDM
MACRO runTiles
    FOR n, \2
        cells (\1) + n
    ENDR
ENDM
MACRO mirror
    FOR n, \2
        cells FlipX | ((\1) + \2 - 1 - n)
    ENDR
ENDM
MACRO window
    ; The 20 transparent columns belong to the live game.
    cells Rail + (\1)
    fillRow 20, ClearTile
    cells FlipX | (Rail + (\1))
ENDM
MACRO trim
    cells Edge | \1
    fillRow 9, (Edge+1) | \1
    cells (Edge+2) | \1, (Edge+2) | FlipX | \1
    fillRow 9, (Edge+1) | \1
    cells Edge | FlipX | \1
ENDM

    DEF inkBank = SkyBank
    cells Air, Air, Stars, Air, Air, Air, Air, Stars + 1
    cells Air, Air, Air, Air, Air, Stars, Air, Air
    cells Air, Air, Air, Air, Stars, Air, Air, Air
    cells Air, Air, Stars, Air, Air, Air, Stars, Air
    cells Air, Stars+1, Air, Air, Air, Air, Stars, Air, Air
    runTiles Letters0, 14
    cells Air, Stars, Air, Air, Stars+3, Stars+4, Air, Air, Air
    cells Air, Air, Air, Air, Stars+2, Air, Air, Air, Air
    runTiles Letters1, 14
    cells Air, Air, Air, Stars+1, Air, Air, Air, Stars, Air
    REPT 8
        runTiles SgbHaze, 4
    ENDR

    fillRow 5, Violet
    trim 0
    fillRow 5, Violet
    fillRow 5, Blue
    window 1
    fillRow 5, Blue
    cells Lilac
    runTiles SgbCloud, 4
    window 2
    fillRow 5, Lilac
    fillRow 5, Lilac
    window 2
    runTiles SgbCloud, 4
    cells Lilac
    runTiles Finch, 4
    cells Mauve
    window 3
    fillRow 5, Mauve
    fillRow 5, Mauve
    window 3
    cells Mauve
    mirror Finch, 4
    fillRow 5, Rose
    window 4
    fillRow 5, Rose
    cells Peach
    runTiles Streamer, 4
    window 5
    fillRow 5, Peach
    fillRow 5, Peach
    window 5
    mirror Streamer, 4
    cells Peach

    REDEF inkBank = LandBank
    fillRow 5, Blush
    window 6
    fillRow 5, Blush
    fillRow 5, Blush
    window 6
    mirror Pines, 5
    runTiles TownTop, 5
    window 7
    mirror Point, 5
    runTiles Town, 5
    window NightRail - Rail
    fillRow 5, Deep

    REDEF inkBank = SeaBank
    runTiles Coast, 5
    window 5
    mirror Coast, 5
    fillRow 5, Rose
    window 4
    fillRow 5, Rose
    runTiles Glimmer, 4
    cells Mauve
    window 3
    cells Mauve
    runTiles Glimmer, 4
    cells Mauve
    mirror Glimmer, 4
    window 3
    fillRow 5, Mauve
    fillRow 5, Lilac
    window 2
    fillRow 5, Lilac
    fillRow 5, Blue
    window 1
    fillRow 5, Blue
    runTiles Waves, 4
    cells Violet
    trim FlipY
    cells Violet
    mirror Waves, 4

    FOR seaY, 2
        fillRow seaY * 3, Violet
        runTiles Waves, 4
        fillRow 5 - seaY * 3, Violet
        mirror Waves, 4
        cells Violet
        IF seaY == 0
            runTiles Sailing, 4
        ELSE
            runTiles Hull, 4
        ENDC
        fillRow 4 - 2 * seaY, Violet
        mirror Waves, 4
        fillRow 1 + 2 * seaY, Violet
        runTiles Waves, 4
        cells Violet
    ENDR
    fillRow 32, Air
    fillRow 32, Deep
    ASSERT @ - BorderMap == 32 * 28 * 2
    fillRow 32, BlackLine
    ds $800 - (@ - BorderMap), 0
BorderColors:
    colors $000000, $201D46, $312964, $453C80
    colors $5751A2, $7063B8, $8874C7, $AA87D2
    colors $D990C0, $F7A9B1, $FFC48E, $FFE390
    colors $FFF5C3, $CC596C, $FFD8D1, $352342

    colors $000000, $201D46, $41205C, $67336E
    colors $87417A, $A55482, $C76883, $EB8189
    colors $F39398, $FFB180, $FFCE82, $FFE295
    colors $FFF3C4, $C55671, $FFE1CD, $352342

    colors $000000, $1E1838, $302052, $442B70
    colors $523885, $704990, $965497, $B75A88
    colors $DA6883, $F5868B, $FAAE85, $FFE294
    colors $FFF4C9, $70406D, $382248, $000000
    ASSERT @ - BorderColors == 96
    ds $1000 - (@ - BorderMap), 0
