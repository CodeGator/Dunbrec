; Counter: counts on a 4-digit display driven by a MAX7219.
; Join D11 to its DIN, D13 to its CLK and D10 to its LOAD, DIG0 to the
; display's rightmost digit (D4) up to DIG3 to the leftmost (D1), and the
; segments A to DP to a to dp. The display has common cathodes.

; ----------------------------------------------------------------------
; Settings: change these, then press Run.

; Time between counts, in milliseconds (1 to 65535).
        .equ    STEP_MS = 100
; Brightness, 0 (dim) to 15 (bright).
        .equ    BRIGHTNESS = 15
; ----------------------------------------------------------------------

; The three wires, all on port B.
        .equ    LOAD_BIT = 2            ; D10
        .equ    DIN_BIT  = 3            ; D11
        .equ    CLK_BIT  = 5            ; D13

        .equ    BLANK    = 15           ; the chip's number for an unlit digit

        ldi     r16, high(RAMEND)       ; set up the stack, for rcall
        out     SPH, r16
        ldi     r16, low(RAMEND)
        out     SPL, r16

        sbi     PORTB, LOAD_BIT         ; LOAD idles high
        sbi     DDRB, LOAD_BIT
        sbi     DDRB, DIN_BIT
        sbi     DDRB, CLK_BIT

        ldi     r16, 0x0F               ; display test off
        ldi     r17, 0
        rcall   send
        ldi     r16, 0x0B               ; scan four digits
        ldi     r17, 3
        rcall   send
        ldi     r16, 0x0A               ; brightness
        ldi     r17, BRIGHTNESS
        rcall   send
        ldi     r16, 0x09               ; the chip turns numbers into segments
        ldi     r17, 0x0F
        rcall   send
        ldi     r16, 0x0C               ; wake it
        ldi     r17, 1
        rcall   send

        clr     r20                     ; ones
        clr     r21                     ; tens
        clr     r22                     ; hundreds
        clr     r23                     ; thousands

; Show the count, thousands first. A zero with nothing but zeros to its
; left is left blank; the ones always show. r24 gathers the digits so far.
loop:   mov     r24, r23
        ldi     r16, 4                  ; digit register 4: the leftmost
        mov     r17, r23
        rcall   show
        or      r24, r22
        ldi     r16, 3
        mov     r17, r22
        rcall   show
        or      r24, r21
        ldi     r16, 2
        mov     r17, r21
        rcall   show
        ldi     r16, 1
        mov     r17, r20
        rcall   send

        ldi     r24, low(STEP_MS)
        ldi     r25, high(STEP_MS)
        rcall   delay_ms

        inc     r20                     ; add one, carrying between digits
        cpi     r20, 10
        brne    loop
        clr     r20
        inc     r21
        cpi     r21, 10
        brne    loop
        clr     r21
        inc     r22
        cpi     r22, 10
        brne    loop
        clr     r22
        inc     r23
        cpi     r23, 10
        brne    loop
        clr     r23
        rjmp    loop

; As send, but blank the digit if it and all to its left are zero.
show:   tst     r24
        brne    send
        ldi     r17, BLANK
        rjmp    send

; Send register r16 the value r17: 16 bits, then LOAD takes them.
send:   cbi     PORTB, LOAD_BIT
        mov     r18, r16
        rcall   send_byte
        mov     r18, r17
        rcall   send_byte
        sbi     PORTB, LOAD_BIT
        ret

; Send r18, most significant bit first.
send_byte:
        ldi     r19, 8
bit:    cbi     PORTB, DIN_BIT
        sbrc    r18, 7
        sbi     PORTB, DIN_BIT
        sbi     PORTB, CLK_BIT          ; the bit is taken as CLK rises
        cbi     PORTB, CLK_BIT
        lsl     r18
        dec     r19
        brne    bit
        ret

; Wait r25:r24 milliseconds at 16 MHz.
delay_ms:
        ldi     r26, low(3999)          ; 4000 turns of 4 clock cycles
        ldi     r27, high(3999)         ; make one millisecond
inner:  sbiw    r26, 1
        brne    inner
        sbiw    r24, 1
        brne    delay_ms
        ret
