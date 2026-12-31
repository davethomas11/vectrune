/*
 * Vectrune Retro Sega Genesis / Mega Drive HAL (Motorola 68000 / VDP / SN76489 PSG)
 * Target SDK: SGDK (https://github.com/Stephane-D/SGDK)
 */

#include <genesis.h>
typedef u8 uint8_t;
typedef s8 int8_t;
typedef u16 uint16_t;
typedef s16 int16_t;
typedef u32 uint32_t;
typedef s32 int32_t;

#define RETRO_BTN_UP     BUTTON_UP
#define RETRO_BTN_DOWN   BUTTON_DOWN
#define RETRO_BTN_LEFT   BUTTON_LEFT
#define RETRO_BTN_RIGHT  BUTTON_RIGHT
#define RETRO_BTN_A      (BUTTON_A | BUTTON_B | BUTTON_C)
#define RETRO_BTN_B      BUTTON_B
#define RETRO_BTN_C      BUTTON_C
#define RETRO_BTN_START  BUTTON_START

static u8 retro_spr_cursor = 0;

/* 2-channel SN76489 PSG music sequencer + CH2 SFX timer */
static u8 gen_mus_active = 0;
static u8 gen_mus_loop = 1;
static const u16 *gen_mus_lead_lut = 0;
static const u16 *gen_mus_bass_lut = 0;
static const u8 *gen_mus_lead_seq = 0;
static u8 gen_mus_lead_len = 0;
static u8 gen_mus_lead_idx = 0;
static u8 gen_mus_lead_tmr = 0;
static const u8 *gen_mus_bass_seq = 0;
static u8 gen_mus_bass_len = 0;
static u8 gen_mus_bass_idx = 0;
static u8 gen_mus_bass_tmr = 0;
static u8 gen_sfx_tmr = 0;

static void retro_gen_music_stop(void) {
    gen_mus_active = 0;
    PSG_setEnvelope(0, PSG_ENVELOPE_MIN);
    PSG_setEnvelope(1, PSG_ENVELOPE_MIN);
}

static void retro_gen_music_step(void) {
    if (gen_sfx_tmr > 0) {
        --gen_sfx_tmr;
        if (gen_sfx_tmr == 0) PSG_setEnvelope(2, PSG_ENVELOPE_MIN);
    }
    if (!gen_mus_active || !gen_mus_lead_seq) return;

    if (gen_mus_lead_tmr == 0) {
        if (gen_mus_lead_idx >= gen_mus_lead_len) {
            if (gen_mus_loop) {
                gen_mus_lead_idx = 0;
                gen_mus_bass_idx = 0;
                gen_mus_bass_tmr = 0;
            } else {
                retro_gen_music_stop();
                return;
            }
        }
        {
            u16 off = (u16)gen_mus_lead_idx << 1;
            u8 ni = gen_mus_lead_seq[off];
            u8 fr = gen_mus_lead_seq[off + 1];
            u16 hz = gen_mus_lead_lut ? gen_mus_lead_lut[ni] : 0;
            if (hz > 0) {
                PSG_setFrequency(0, hz);
                PSG_setEnvelope(0, 3);
            } else {
                PSG_setEnvelope(0, PSG_ENVELOPE_MIN);
            }
            gen_mus_lead_tmr = fr ? fr : 1;
            ++gen_mus_lead_idx;
        }
    }
    if (gen_mus_lead_tmr > 0) --gen_mus_lead_tmr;

    if (gen_mus_bass_seq && gen_mus_bass_len > 0) {
        if (gen_mus_bass_tmr == 0) {
            if (gen_mus_bass_idx >= gen_mus_bass_len) gen_mus_bass_idx = 0;
            {
                u16 off = (u16)gen_mus_bass_idx << 1;
                u8 ni = gen_mus_bass_seq[off];
                u8 fr = gen_mus_bass_seq[off + 1];
                u16 hz = gen_mus_bass_lut ? gen_mus_bass_lut[ni] : 0;
                if (hz > 0) {
                    PSG_setFrequency(1, hz);
                    PSG_setEnvelope(1, 5);
                } else {
                    PSG_setEnvelope(1, PSG_ENVELOPE_MIN);
                }
                gen_mus_bass_tmr = fr ? fr : 1;
                ++gen_mus_bass_idx;
            }
        }
        if (gen_mus_bass_tmr > 0) --gen_mus_bass_tmr;
    }
}

static void retro_gen_music_start(
    const u16 *lead_lut, const u16 *bass_lut,
    const u8 *lead_seq, u8 lead_len,
    const u8 *bass_seq, u8 bass_len,
    u8 loop
) {
    gen_mus_active = 0;
    gen_mus_lead_lut = lead_lut;
    gen_mus_bass_lut = bass_lut;
    gen_mus_lead_seq = lead_seq;
    gen_mus_lead_len = lead_len;
    gen_mus_lead_idx = 0;
    gen_mus_lead_tmr = 0;
    gen_mus_bass_seq = bass_seq;
    gen_mus_bass_len = bass_len;
    gen_mus_bass_idx = 0;
    gen_mus_bass_tmr = 0;
    gen_mus_loop = loop;
    gen_mus_active = (lead_seq && lead_len > 0) ? 1 : 0;
    if (gen_mus_active) retro_gen_music_step();
}

static void retro_gen_beep(void) {
    PSG_setFrequency(2, 660);
    PSG_setEnvelope(2, 2);
    gen_sfx_tmr = 6;
}

static void retro_gen_init(void) {
    VDP_setScreenWidth320();
    VDP_setPlaneSize(64, 32, TRUE);
    VDP_setTextPlane(BG_A);
    VDP_setTextPalette(PAL0);
    JOY_init();
    PSG_reset();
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
    if (retro_spr_cursor >= 80) return;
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
        VDP_updateSprites(retro_spr_cursor, DMA);
    } else {
        VDP_setSpriteFull(0, -16, -16, SPRITE_SIZE(1, 1), 0, 0);
        VDP_updateSprites(1, DMA);
    }
}

static u16 retro_gen_read_pad1(void) {
    return JOY_readJoypad(JOY_1);
}
