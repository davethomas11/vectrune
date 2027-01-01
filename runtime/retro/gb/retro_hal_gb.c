/*
 * Vectrune Retro Game Boy / Game Boy Color / SMS / Game Gear HAL
 * Target SDK: GBDK-2020 (https://github.com/gbdk-2020/gbdk-2020)
 */

#include <stdint.h>
#include <gbdk/platform.h>
#if !defined(SEGA)
#include <gb/cgb.h>
/* GBDK uses LCDC.4=0 (BG 0..127 at 0x9000, Sprites 0..127 at 0x8000),
 * leaving shared tiles 128..255 (0x8800..0x8FFF) free for dynamic 4x6 small-font rendering. */
#define RETRO_SPR_TILE_BASE 0u
#define RETRO_SCR_W 20u
#define RETRO_SCR_H 18u
#else
#define RETRO_SPR_TILE_BASE 0u
#if defined(__TARGET_sms)
#define RETRO_SCR_W 32u
#define RETRO_SCR_H 24u
#else
#define RETRO_SCR_W 20u
#define RETRO_SCR_H 18u
#endif
#endif
#define RETRO_VIEW_H (RETRO_SCR_H - 1u)

static uint8_t retro_gb_oam_cursor = 0, retro_gb_oam_shown = 40;

static void retro_gb_init(void) {
#if !defined(SEGA)
    /* High-contrast palette: 0=darkest backdrop, 3=brightest text/highlight */
    BGP_REG  = 0x1B;
    OBP0_REG = 0x1B;
    OBP1_REG = 0x1E;
    NR52_REG = 0x80;
    NR51_REG = 0xFF;
    NR50_REG = 0x77;
    /* Load 4-bit triangle wave into Channel 3 Wave RAM for warm bass */
    NR30_REG = 0x00;
    {
        static const uint8_t tri_wave[16] = {
            0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF,
            0xFE, 0xDC, 0xBA, 0x98, 0x76, 0x54, 0x32, 0x10
        };
        uint8_t wi;
        for (wi = 0; wi < 16; ++wi) {
            ((volatile uint8_t *)0xFF30u)[wi] = tri_wave[wi];
        }
    }
    NR30_REG = 0x80;
#else
    set_2bpp_palette(COMPAT_PALETTE(0, 1, 2, 3));
    /* Background palette 0: deep midnight backdrop, lush green, warm 90s gold, crisp white */
    set_palette_entry(0, 0, RGB8(0x10, 0x18, 0x24));
    set_palette_entry(0, 1, RGB8(0x3C, 0xA3, 0x4B));
    set_palette_entry(0, 2, RGB8(0xF0, 0xC2, 0x59));
    set_palette_entry(0, 3, RGB8(0xF5, 0xFB, 0xFF));
    /* Sprite palette 1: distinct crimson/coral + bright cyan/gold + white so actors pop! */
    set_palette_entry(1, 0, RGB8(0x10, 0x18, 0x24));
    set_palette_entry(1, 1, RGB8(0xD9, 0x46, 0x3E));
    set_palette_entry(1, 2, RGB8(0x54, 0xF4, 0xFF));
    set_palette_entry(1, 3, RGB8(0xFF, 0xF7, 0xE6));
    /* Mute all 4 SN76489 PSG channels on boot */
    PSG = 0x9Fu;
    PSG = 0xBFu;
    PSG = 0xDFu;
    PSG = 0xFFu;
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
#if !defined(SEGA)
    {
        OAM_item_t *o = &shadow_OAM[retro_gb_oam_cursor];
        o->y = (uint8_t)(y + 16);
        o->x = (uint8_t)(x + 8);
        o->tile = tile;
        o->prop = pal_slot & 0x07;
    }
#else
    set_sprite_tile(retro_gb_oam_cursor, (uint8_t)(RETRO_SPR_TILE_BASE + tile));
    (void)pal_slot;
    /* Game Gear shows a 160x144 window inside the SMS frame, so sprites need the device offset. */
    move_sprite(retro_gb_oam_cursor, (uint8_t)(x + DEVICE_SPRITE_PX_OFFSET_X), (uint8_t)(y + DEVICE_SPRITE_PX_OFFSET_Y));
#endif
    retro_gb_oam_cursor++;
}

static void retro_gb_oam_end(void) {
    uint8_t used = retro_gb_oam_cursor;
    /* Only sprites shown last time need hiding. */
    while (retro_gb_oam_cursor < retro_gb_oam_shown) {
#if defined(SEGA)
        hide_sprite(retro_gb_oam_cursor); /* (0, 0) is on screen here, unlike on the Game Boy */
#else
        move_sprite(retro_gb_oam_cursor, 0, 0);
#endif
        retro_gb_oam_cursor++;
    }
    retro_gb_oam_shown = used;
}

static void retro_gb_clear_screen(void) {
    uint8_t row;
#if defined(SEGA)
    static const uint8_t blank[32] = {
        0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
        0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0
    };
    for (row = 0; row < 24; ++row) {
        set_bkg_tiles(0, row, 32, 1, blank);
    }
#else
    static const uint8_t blank[20] = {
        0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0
    };
    for (row = 0; row < 18; ++row) {
        set_bkg_tiles(0, row, 20, 1, blank);
    }
#endif
}

static void retro_gb_print_text(uint8_t col, uint8_t row, const char *text) {
    uint8_t buf[32];
    uint8_t n = 0;
    if (row >= RETRO_SCR_H || col >= RETRO_SCR_W) return;
    while (text[n] != '\0' && (uint8_t)(col + n) < RETRO_SCR_W && n < 32) {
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

#if !defined(SEGA) && RETRO_GB_SMALL_FONT
/* Compact 3x5 (+1px gap = 4px wide) uppercase ASCII font for 0x20..0x5F.
 * Packed 2 rows per byte (3 bytes/glyph = 192 bytes total): high nibble = even row, low nibble = odd row. */
static const uint8_t RETRO_GB_FONT4X6[64][3] = {
    {0x00,0x00,0x00}, /* 0x20 ' ' */
    {0x44,0x40,0x40}, /* 0x21 '!' */
    {0xAA,0x00,0x00}, /* 0x22 '"' */
    {0xAE,0xAE,0xA0}, /* 0x23 '#' */
    {0x6C,0x63,0xC0}, /* 0x24 '$' */
    {0xA2,0x48,0xA0}, /* 0x25 '%' */
    {0x4A,0x4A,0x60}, /* 0x26 '&' */
    {0x44,0x00,0x00}, /* 0x27 ''' */
    {0x24,0x44,0x20}, /* 0x28 '(' */
    {0x84,0x44,0x80}, /* 0x29 ')' */
    {0x0A,0x4A,0x00}, /* 0x2A '*' */
    {0x04,0xE4,0x00}, /* 0x2B '+' */
    {0x00,0x04,0x48}, /* 0x2C ',' */
    {0x00,0xE0,0x00}, /* 0x2D '-' */
    {0x00,0x00,0x40}, /* 0x2E '.' */
    {0x22,0x48,0x80}, /* 0x2F '/' */
    {0x4A,0xAA,0x40}, /* 0x30 '0' */
    {0x4C,0x44,0xE0}, /* 0x31 '1' */
    {0xC2,0x48,0xE0}, /* 0x32 '2' */
    {0xC2,0x42,0xC0}, /* 0x33 '3' */
    {0xAA,0xE2,0x20}, /* 0x34 '4' */
    {0xE8,0xC2,0xC0}, /* 0x35 '5' */
    {0x68,0xEA,0xE0}, /* 0x36 '6' */
    {0xE2,0x44,0x40}, /* 0x37 '7' */
    {0xEA,0xEA,0xE0}, /* 0x38 '8' */
    {0xEA,0xE2,0xC0}, /* 0x39 '9' */
    {0x04,0x04,0x00}, /* 0x3A ':' */
    {0x04,0x04,0x48}, /* 0x3B ';' */
    {0x24,0x84,0x20}, /* 0x3C '<' */
    {0x0E,0x0E,0x00}, /* 0x3D '=' */
    {0x84,0x24,0x80}, /* 0x3E '>' */
    {0xC2,0x40,0x40}, /* 0x3F '?' */
    {0x6A,0xE8,0x60}, /* 0x40 '@' */
    {0x4A,0xEA,0xA0}, /* 0x41 'A' */
    {0xCA,0xCA,0xC0}, /* 0x42 'B' */
    {0x68,0x88,0x60}, /* 0x43 'C' */
    {0xCA,0xAA,0xC0}, /* 0x44 'D' */
    {0xE8,0xC8,0xE0}, /* 0x45 'E' */
    {0xE8,0xC8,0x80}, /* 0x46 'F' */
    {0x68,0xAA,0x60}, /* 0x47 'G' */
    {0xAA,0xEA,0xA0}, /* 0x48 'H' */
    {0xE4,0x44,0xE0}, /* 0x49 'I' */
    {0x22,0x2A,0x40}, /* 0x4A 'J' */
    {0xAA,0xCA,0xA0}, /* 0x4B 'K' */
    {0x88,0x88,0xE0}, /* 0x4C 'L' */
    {0xAE,0xEA,0xA0}, /* 0x4D 'M' */
    {0xCA,0xAA,0xA0}, /* 0x4E 'N' */
    {0x4A,0xAA,0x40}, /* 0x4F 'O' */
    {0xCA,0xC8,0x80}, /* 0x50 'P' */
    {0x4A,0xAA,0x62}, /* 0x51 'Q' */
    {0xCA,0xCA,0xA0}, /* 0x52 'R' */
    {0x68,0x42,0xC0}, /* 0x53 'S' */
    {0xE4,0x44,0x40}, /* 0x54 'T' */
    {0xAA,0xAA,0x60}, /* 0x55 'U' */
    {0xAA,0xAA,0x40}, /* 0x56 'V' */
    {0xAA,0xEE,0xA0}, /* 0x57 'W' */
    {0xAA,0x4A,0xA0}, /* 0x58 'X' */
    {0xAA,0x44,0x40}, /* 0x59 'Y' */
    {0xE2,0x48,0xE0}, /* 0x5A 'Z' */
    {0x64,0x44,0x60}, /* 0x5B '[' */
    {0x88,0x42,0x20}, /* 0x5C '\' */
    {0xC4,0x44,0xC0}, /* 0x5D ']' */
    {0x4A,0x00,0x00}, /* 0x5E '^' */
    {0x00,0x00,0xE0}  /* 0x5F '_' */
};

static uint8_t retro_gb_vfont_cursor = 128;

static void retro_gb_small_reset(void) {
    retro_gb_vfont_cursor = 128;
}

static uint8_t retro_gb_norm_ch(uint8_t ch) {
    if (ch >= 'a' && ch <= 'z') ch = (uint8_t)(ch - 32);
    if (ch < 0x20 || ch > 0x5F) ch = 0x20;
    return (uint8_t)(ch - 0x20);
}

static void retro_gb_print_small(uint8_t col, uint8_t row, const char *text) {
    uint8_t row_tiles[20];
    uint8_t tile_buf[16];
    uint8_t t = 0, i = 0, p;
    if (row >= 18 || col >= 20) return;
    while (text[i] != '\0' && (uint8_t)(col + t) < 20 && retro_gb_vfont_cursor >= 128) {
        uint8_t c0 = retro_gb_norm_ch((uint8_t)text[i++]);
        uint8_t c1 = (text[i] != '\0') ? retro_gb_norm_ch((uint8_t)text[i++]) : 0;
        const uint8_t *g0 = RETRO_GB_FONT4X6[c0];
        const uint8_t *g1 = RETRO_GB_FONT4X6[c1];
        uint8_t tid = retro_gb_vfont_cursor++;
        tile_buf[0] = 0; tile_buf[1] = 0;
        for (p = 0; p < 3; ++p) {
            uint8_t b0 = (uint8_t)((g0[p] & 0xF0u) | (g1[p] >> 4));
            uint8_t b1 = (uint8_t)(((g0[p] & 0x0Fu) << 4) | (g1[p] & 0x0Fu));
            uint8_t off = (uint8_t)(2 + (p << 2));
            tile_buf[off]     = b0; tile_buf[off + 1] = b0;
            tile_buf[off + 2] = b1; tile_buf[off + 3] = b1;
        }
        tile_buf[14] = 0; tile_buf[15] = 0;
        set_bkg_data(tid, 1, tile_buf);
        row_tiles[t++] = tid;
        if (retro_gb_vfont_cursor == 0) break; /* wrapped past 255 */
    }
    if (t > 0) {
        set_bkg_tiles(col, row, t, 1, row_tiles);
    }
}
#else
static void retro_gb_small_reset(void) {}
static void retro_gb_print_small(uint8_t col, uint8_t row, const char *text) {
    retro_gb_print_text(col, row, text);
}
#endif

#if defined(SEGA)
static uint8_t retro_sms_sfx_timer = 0;
#endif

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
    if (kind == 0) {
        /* SN76489 CH2 crisp blip (~587 Hz) */
        PSG = 0xCEu;
        PSG = 0x0Bu;
        PSG = 0xD3u;
    } else if (kind == 1) {
        /* SN76489 CH2 bright chime (~880 Hz) */
        PSG = 0xCFu;
        PSG = 0x07u;
        PSG = 0xD2u;
    } else {
        /* SN76489 CH3 white noise burst */
        PSG = 0xE5u;
        PSG = 0xF3u;
    }
    retro_sms_sfx_timer = 6;
#endif
}

static void retro_gb_beep(void) {
    retro_gb_sfx(0);
}

#ifndef RETRO_GB_MUSIC_DUTY
#define RETRO_GB_MUSIC_DUTY 0x80u
#endif
#ifndef RETRO_GB_MUSIC_VOL
#define RETRO_GB_MUSIC_VOL 9u
#endif

static void retro_gb_music_lead(uint16_t period) {
#if !defined(SEGA)
    if (period == 0) {
        NR22_REG = 0x00;
        NR24_REG = 0x80;
    } else {
        NR21_REG = RETRO_GB_MUSIC_DUTY;
        NR22_REG = (uint8_t)(((RETRO_GB_MUSIC_VOL & 0x0Fu) << 4) | 0x02u);
        NR23_REG = (uint8_t)(period & 0xFFu);
        NR24_REG = (uint8_t)(0x80u | ((period >> 8) & 0x07u));
    }
#else
    if (period == 0) {
        PSG = 0x9Fu;
    } else {
        uint8_t att = (uint8_t)(15u - (RETRO_GB_MUSIC_VOL & 0x0Fu));
        if (att > 14u) att = 14u;
        PSG = (uint8_t)(0x80u | (period & 0x0Fu));
        PSG = (uint8_t)((period >> 4) & 0x3Fu);
        PSG = (uint8_t)(0x90u | att);
    }
#endif
}

static void retro_gb_music_bass(uint16_t period) {
#if !defined(SEGA)
    if (period == 0) {
        NR32_REG = 0x00;
    } else {
        NR30_REG = 0x00; /* stop CH3 cleanly before re-triggering to avoid DMG Wave RAM corruption */
        NR30_REG = 0x80;
        NR31_REG = 0x00;
        NR32_REG = 0x20; /* 100% triangle wave output */
        NR33_REG = (uint8_t)(period & 0xFFu);
        NR34_REG = (uint8_t)(0x80u | ((period >> 8) & 0x07u));
    }
#else
    if (period == 0) {
        PSG = 0xBFu;
    } else {
        PSG = (uint8_t)(0xA0u | (period & 0x0Fu));
        PSG = (uint8_t)((period >> 4) & 0x3Fu);
        PSG = 0xB6u; /* warm bass balance under lead */
    }
#endif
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
