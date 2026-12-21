Row:
    ; Shift two copies of C in lockstep. The second call consumes
    ; the remaining four pixels. VRAM starts clear, so writing only
    ; the low plane selects palette entries 0 and 1.
    push de
    ld d, c
    ld e, 4
.pixel
    sla c
    rla
    sla d
    rla
    dec e
    jr nz, .pixel
    pop de
    ld [hli], a
    inc l ; The first pair always starts on a multiple of four.
    ld [hli], a
    inc hl
    ret
