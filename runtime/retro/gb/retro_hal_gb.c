/*
 * Vectrune Retro Game Boy / Game Boy Color / SMS / Game Gear HAL
 * Target SDK: GBDK-2020 (https://github.com/gbdk-2020/gbdk-2020)
 */

#include <stdint.h>
#include <gbdk/platform.h>
#if !defined(SEGA)
#include <gb/cgb.h>
/* GBDK uses LCDC.4=0 (BG 0..127 at 0x9000, Sprites 0..127 at 0x8000),
 * leaving shared tiles 128..255 (0x8800..0x8FFF) free for pictures. */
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
    OBP0_REG = 0x2C; /* sprites: 1=black, 2=dark, 3=white */
    OBP1_REG = 0x1C; /* fighters: the same with 2=light */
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
        o->prop = pal_slot; /* a color palette, or 0x10 for OBP1 */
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

/* Text uses palette 0, whatever was under it. */
static void retro_gb_text_palette(uint8_t col, uint8_t row, uint8_t n) {
#if !defined(SEGA)
    static const uint8_t plain[20] = { 0 };
    if (_cpu != CGB_TYPE) return;
    VBK_REG = 1;
    set_bkg_tiles(col, row, n, 1, plain);
    VBK_REG = 0;
#else
    (void)col; (void)row; (void)n;
#endif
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
        retro_gb_text_palette(0, row, 20);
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
        if (ch < 0x20) ch += 128; /* window tiles */ else if (ch > 0x5F) ch = 0x20;
        buf[n] = ch;
        ++n;
    }
    if (n > 0) {
        set_bkg_tiles(col, row, n, 1, buf);
        retro_gb_text_palette(col, row, n);
    }
}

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
