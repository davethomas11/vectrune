/*
 * Vectrune Retro Sega Genesis / Mega Drive HAL (Motorola 68000 / VDP / PSG)
 * Target SDK: SGDK (https://github.com/Stephane-D/SGDK)
 */

#include <genesis.h>
#include <stdint.h>

#define RETRO_BTN_UP     BUTTON_UP
#define RETRO_BTN_DOWN   BUTTON_DOWN
#define RETRO_BTN_LEFT   BUTTON_LEFT
#define RETRO_BTN_RIGHT  BUTTON_RIGHT
#define RETRO_BTN_A      BUTTON_A
#define RETRO_BTN_B      BUTTON_B
#define RETRO_BTN_C      BUTTON_C
#define RETRO_BTN_START  BUTTON_START

static u8 retro_spr_cursor = 0;

static void retro_gen_init(void) {
    VDP_setScreenWidth320();
    VDP_setPlaneSize(64, 32, TRUE);
    VDP_setTextPlane(BG_A);
    VDP_setTextPalette(PAL0);
    JOY_init();
}

static void retro_gen_load_palettes(const u16 *pal0_16, const u16 *pal1_16) {
    PAL_setColors(0, pal0_16, 16, CPU);
    PAL_setColors(16, pal1_16, 16, CPU);
}

static void retro_gen_clear_screen(void) {
    VDP_clearPlane(BG_A, TRUE);
    VDP_clearPlane(BG_B, TRUE);
}

static void retro_gen_print(u16 col, u16 row, const char *text) {
    VDP_drawText(text, col, row);
}

static void retro_gen_oam_begin(void) {
    retro_spr_cursor = 0;
}

static void retro_gen_oam_sprite(s16 x, s16 y, u16 tile_idx, u8 pal_slot) {
    if (retro_spr_cursor >= 80) {
        return;
    }
    VDP_setSpriteFull(
        retro_spr_cursor,
        x,
        y,
        SPRITE_SIZE(1, 1),
        TILE_ATTR_FULL(pal_slot & 3, 1, 0, 0, tile_idx),
        (u8)(retro_spr_cursor + 1)
    );
    retro_spr_cursor++;
}

static void retro_gen_oam_end(void) {
    if (retro_spr_cursor > 0) {
        VDP_setSpriteLink((u8)(retro_spr_cursor - 1), 0);
    } else {
        VDP_setSpriteFull(0, -16, -16, SPRITE_SIZE(1, 1), 0, 0);
    }
    VDP_updateSprites(retro_spr_cursor ? retro_spr_cursor : 1, DMA);
}

static u16 retro_gen_read_pad1(void) {
    return JOY_readJoypad(JOY_1);
}

static void retro_gen_play_sfx(u8 channel, u16 freq_hz) {
    u8 ch = (channel > 3) ? 0 : channel;
    if (ch == 3) {
        PSG_setNoise(PSG_NOISE_TYPE_WHITE, PSG_NOISE_FREQ_CLOCK4);
        PSG_setEnvelope(3, PSG_ENVELOPE_MAX);
    } else {
        PSG_setFrequency(ch, freq_hz ? freq_hz : 440);
        PSG_setEnvelope(ch, PSG_ENVELOPE_MAX);
    }
}

static void retro_gen_silence_sfx(void) {
    PSG_setEnvelope(0, PSG_ENVELOPE_MIN);
    PSG_setEnvelope(1, PSG_ENVELOPE_MIN);
    PSG_setEnvelope(2, PSG_ENVELOPE_MIN);
    PSG_setEnvelope(3, PSG_ENVELOPE_MIN);
}
