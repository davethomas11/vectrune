/*
 * Vectrune Retro Game Boy / Game Boy Color / SMS / Game Gear HAL
 * Target SDK: GBDK-2020 (https://github.com/gbdk-2020/gbdk-2020)
 */

#include <stdint.h>
#include <gbdk/platform.h>
#if !defined(SEGA)
#include <gb/cgb.h>
#define RETRO_SPR_TILE_BASE 128u
#else
#define RETRO_SPR_TILE_BASE 0u
#endif

static uint8_t retro_gb_oam_cursor = 0;

static void retro_gb_init(void) {
#if !defined(SEGA)
    /* High-contrast palette: 0=darkest backdrop, 3=brightest text/highlight */
    BGP_REG  = 0x1B;
    OBP0_REG = 0x1B;
    OBP1_REG = 0x1E;
    NR52_REG = 0x80;
    NR51_REG = 0xFF;
    NR50_REG = 0x77;
#endif
    SHOW_BKG;
    SHOW_SPRITES;
    DISPLAY_ON;
}

static void retro_gb_oam_begin(void) {
    retro_gb_oam_cursor = 0;
}

static void retro_gb_oam_sprite(uint8_t x, uint8_t y, uint8_t tile, uint8_t pal_slot) {
    if (retro_gb_oam_cursor >= 40) {
        return;
    }
    set_sprite_tile(retro_gb_oam_cursor, (uint8_t)(RETRO_SPR_TILE_BASE + tile));
#if !defined(SEGA)
    set_sprite_prop(retro_gb_oam_cursor, pal_slot & 0x07);
    move_sprite(retro_gb_oam_cursor, (uint8_t)(x + 8), (uint8_t)(y + 16));
#else
    (void)pal_slot;
    move_sprite(retro_gb_oam_cursor, x, y);
#endif
    retro_gb_oam_cursor++;
}

static void retro_gb_oam_end(void) {
    while (retro_gb_oam_cursor < 40) {
        move_sprite(retro_gb_oam_cursor, 0, 0);
        retro_gb_oam_cursor++;
    }
}

static void retro_gb_clear_screen(void) {
    uint8_t row;
    static const uint8_t blank[20] = {
        0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0
    };
    for (row = 0; row < 18; ++row) {
        set_bkg_tiles(0, row, 20, 1, blank);
    }
}

static void retro_gb_print_text(uint8_t col, uint8_t row, const char *text) {
    uint8_t buf[20];
    uint8_t n = 0;
    if (row >= 18 || col >= 20) return;
    while (text[n] != '\0' && (uint8_t)(col + n) < 20) {
        uint8_t ch = (uint8_t)text[n];
        if (ch >= 'a' && ch <= 'z') ch = (uint8_t)(ch - 32);
        if (ch < 0x20 || ch > 0x5F) ch = 0x20;
        buf[n] = ch;
        ++n;
    }
    if (n > 0) {
        set_bkg_tiles(col, row, n, 1, buf);
    }
}

static void retro_gb_sfx(uint8_t kind) {
#if !defined(SEGA)
    if (kind == 0) {
        /* Crisp UI / hit pulse */
        NR10_REG = 0x16;
        NR11_REG = 0x80;
        NR12_REG = 0xF3;
        NR13_REG = 0x83;
        NR14_REG = 0x87;
    } else if (kind == 1) {
        /* Rising fanfare / skill / heal chime */
        NR10_REG = 0x12;
        NR11_REG = 0x80;
        NR12_REG = 0xF4;
        NR13_REG = 0xC0;
        NR14_REG = 0x86;
    } else {
        /* Noise burst (battle start / hit / flee) */
        NR41_REG = 0x10;
        NR42_REG = 0xF2;
        NR43_REG = 0x55;
        NR44_REG = 0x80;
    }
#else
    (void)kind;
#endif
}

static void retro_gb_beep(void) {
    retro_gb_sfx(0);
}

static void retro_gb_voice_step(uint8_t vt) {
#if !defined(SEGA)
    if (vt == 0) {
        NR12_REG = 0x00;
        NR42_REG = 0x00;
        return;
    }
    if (vt > 16) {
        /* Syllable 1 ("YAK!"): sharp rising pulse + noise grit */
        NR10_REG = 0x00;
        NR11_REG = 0x80;
        NR12_REG = 0xF1;
        NR13_REG = (uint8_t)(0x40 + ((vt - 16) << 3));
        NR14_REG = 0x86;
        if (vt > 22) {
            NR41_REG = 0x08;
            NR42_REG = 0xC1;
            NR43_REG = 0x35;
            NR44_REG = 0x80;
        }
    } else if (vt > 13) {
        NR12_REG = 0x00;
    } else {
        /* Syllable 2 ("BOOOY!"): raspy pitch-bending shout */
        NR10_REG = 0x00;
        NR11_REG = (vt & 1) ? 0x40 : 0x80;
        NR12_REG = 0xF1;
        NR13_REG = (uint8_t)(0x90 - ((13 - vt) << 3));
        NR14_REG = 0x85;
        if (vt > 9) {
            NR41_REG = 0x08;
            NR42_REG = 0x91;
            NR43_REG = 0x47;
            NR44_REG = 0x80;
        }
    }
#else
    (void)vt;
#endif
}
