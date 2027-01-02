/*
 * Vectrune Retro Super Nintendo (SNES) HAL (65c816 / PPU Mode 1 / SPC700)
 * Target SDK: PVSnesLib (https://github.com/alekmaul/pvsneslib)
 */

#include <snes.h>
#include <stdint.h>

#define RETRO_BTN_UP     KEY_UP
#define RETRO_BTN_DOWN   KEY_DOWN
#define RETRO_BTN_LEFT   KEY_LEFT
#define RETRO_BTN_RIGHT  KEY_RIGHT
#define RETRO_BTN_A      (KEY_A | KEY_B)
#define RETRO_BTN_B      (KEY_Y | KEY_X)
#define RETRO_BTN_START  KEY_START
#define RETRO_BTN_SELECT KEY_SELECT

static u16 retro_snes_bg_map[1024];
static u8 retro_snes_bg_dirty = 1;
static u8 retro_snes_oam_slot = 0;

/* ------------------------------------------------------------------
 * SPC700 BRR chiptune sequencer (4 pitched square-wave BRR samples)
 * ------------------------------------------------------------------ */
static brrsamples retro_snes_snd;
static const u8 *retro_snes_lead = 0;
static u16 retro_snes_lead_len = 0;
static u16 retro_snes_lead_pos = 0;
static u8 retro_snes_lead_wait = 0;
static u8 retro_snes_music_loop = 1;
static u8 retro_snes_music_on = 0;

static void retro_snes_audio_init(
    const u8 *b0, u16 l0,
    const u8 *b1, u16 l1,
    const u8 *b2, u16 l2,
    const u8 *b3, u16 l3
) {
    (void)b1; (void)l1; (void)b2; (void)l2; (void)b3; (void)l3;
    spcAllocateSoundRegion(16);
    spcSetSoundEntry(14, 8, 4, l0, (u8 *)b0, &retro_snes_snd);
}

static void retro_snes_music_start(const u8 *lead, u16 lead_len, u8 loop) {
    retro_snes_lead = lead;
    retro_snes_lead_len = lead_len;
    retro_snes_lead_pos = 0;
    retro_snes_lead_wait = 1;
    retro_snes_music_loop = loop;
    retro_snes_music_on = (lead && lead_len > 0) ? 1 : 0;
}

static void retro_snes_music_tick(void) {
    u8 note;
    u8 dur;
    if (!retro_snes_music_on || !retro_snes_lead || retro_snes_lead_len == 0) {
        return;
    }
    if (retro_snes_lead_wait > 0) {
        retro_snes_lead_wait--;
        if (retro_snes_lead_wait > 0) return;
    }
    if (retro_snes_lead_pos + 1 >= retro_snes_lead_len) {
        if (retro_snes_music_loop) {
            retro_snes_lead_pos = 0;
        } else {
            retro_snes_music_on = 0;
            return;
        }
    }
    note = retro_snes_lead[retro_snes_lead_pos];
    dur = retro_snes_lead[retro_snes_lead_pos + 1];
    retro_snes_lead_pos += 2;
    retro_snes_lead_wait = dur ? dur : 8;
    if (note > 0) {
        retro_snes_snd.pitch = (u8)(2 + ((note - 1) & 3));
        spcPlaySound(0);
    }
}

static void retro_snes_beep(void) {
    retro_snes_snd.pitch = 5;
    spcPlaySound(0);
}

/* ------------------------------------------------------------------
 * PPU Mode 1 BG1 + OAM helpers
 * ------------------------------------------------------------------ */
static void retro_snes_init(void) {
    u16 i;
    spcBoot();
    bgSetGfxPtr(0, 0x2000);
    bgSetMapPtr(0, 0x0000, SC_32x32);
    setMode(BG_MODE1, 0);
    bgSetDisable(1);
    bgSetDisable(2);
    oamInit();
    for (i = 0; i < 1024; ++i) {
        retro_snes_bg_map[i] = 0;
    }
    retro_snes_bg_dirty = 1;
}

static void retro_snes_clear_screen(void) {
    u16 i;
    for (i = 0; i < 1024; ++i) {
        retro_snes_bg_map[i] = 0;
    }
    retro_snes_bg_dirty = 1;
}

static void retro_snes_set_tile(u16 col, u16 row, u16 tile) {
    if (col < 32 && row < 32) {
        retro_snes_bg_map[(row << 5) + col] = tile;
        retro_snes_bg_dirty = 1;
    }
}

/* Window tiles for the characters below 32, and a font two tiles high. */
#define RETRO_SNES_UI 448
#define RETRO_SNES_TALL 640
static u16 retro_snes_ink = 0; /* the palette of text, as the map has it */

static void retro_snes_print_tall(u16 col, u16 row, const char *text) {
    u16 *d = &retro_snes_bg_map[(row << 5) + col];
    u16 c = col, t;
    u8 ch;
    if (row >= 27) return;
    while (*text && c < 32) {
        ch = (u8)*text;
        if (ch < 0x20) {
            d[0] = RETRO_SNES_UI + 5;
            d[32] = (u16)(RETRO_SNES_UI + ch) | retro_snes_ink;
        } else {
            t = (u16)(RETRO_SNES_TALL + ((u16)(ch - 0x20) << 1)) | retro_snes_ink;
            d[0] = t;
            d[32] = (u16)(t + 1);
        }
        ++d;
        ++c;
        ++text;
    }
    retro_snes_bg_dirty = 1;
}

static void retro_snes_print(u16 col, u16 row, const char *text) {
    u16 c = col;
    if (!text || row >= 28) return;
    while (*text && c < 32) {
        u8 ch = (u8)(*text);
        if (ch >= 'a' && ch <= 'z') ch = (u8)(ch - 32);
        if (ch > 0x5F) ch = 0x20;
        retro_snes_bg_map[(row << 5) + c] = ((ch < 0x20) ? (u16)(RETRO_SNES_UI + ch) : (u16)ch) | retro_snes_ink;
        c++;
        text++;
    }
    retro_snes_bg_dirty = 1;
}

static void retro_snes_print_u16(u16 col, u16 row, u16 val, u8 digits) {
    char buf[8];
    s8 i;
    if (digits > 6) digits = 6;
    buf[digits] = '\0';
    for (i = (s8)digits - 1; i >= 0; --i) {
        buf[i] = (char)('0' + (val % 10));
        val = (u16)(val / 10);
    }
    retro_snes_print(col, row, buf);
}

static void retro_snes_flush_vblank(void) {
    spcProcess();
    WaitForVBlank();
    if (retro_snes_bg_dirty) {
        dmaCopyVram((u8 *)retro_snes_bg_map, 0x0000, 2048);
        retro_snes_bg_dirty = 0;
    }
}

static void retro_snes_oam_begin(void) {
    retro_snes_oam_slot = 0;
}

static void retro_snes_oam_sprite(s16 x, s16 y, u16 tile_id, u8 pal_slot) {
    if (retro_snes_oam_slot >= 64) {
        return;
    }
    if (x < -16 || x >= 256 || y < -16 || y >= 224) {
        return;
    }
    oamSet(
        (u16)(retro_snes_oam_slot * 4),
        (u16)x,
        (u16)y,
        3,
        0,
        0,
        tile_id,
        (u8)(pal_slot & 7)
    );
    oamSetEx((u16)(retro_snes_oam_slot * 4), OBJ_SMALL, OBJ_SHOW);
    retro_snes_oam_slot++;
}

static void retro_snes_oam_end(void) {
    while (retro_snes_oam_slot < 32) {
        oamSetVisible((u16)(retro_snes_oam_slot * 4), OBJ_HIDE);
        retro_snes_oam_slot++;
    }
}

static u16 retro_snes_read_pad1(void) {
    return padsCurrent(0);
}
