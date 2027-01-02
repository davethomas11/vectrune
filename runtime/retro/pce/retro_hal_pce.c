/* Vectrune Retro — PC Engine / TurboGrafx-16 (HuC6280 / HuC6270 VDC / HuC6260 VCE / PSG) HAL */
#include <stdint.h>
#include <pce.h>

#define RETRO_SCR_W 32
#define RETRO_SCR_H 28

/* Normalized joypad bits matching Vectrune retro conventions */
#define RETRO_BTN_UP     KEY_UP
#define RETRO_BTN_DOWN   KEY_DOWN
#define RETRO_BTN_LEFT   KEY_LEFT
#define RETRO_BTN_RIGHT  KEY_RIGHT
#define RETRO_BTN_A      KEY_1
#define RETRO_BTN_B      KEY_2
#define RETRO_BTN_START  KEY_RUN
#define RETRO_BTN_SELECT KEY_SELECT

/* VRAM map (32K words total):
 * 0x0000..0x03FF : 32x32 BAT (Background Attribute Table)
 * 0x1000..0x1FFF : 256 4bpp BG tiles (16 words each) -> BAT pattern = 0x100 + tile
 * 0x2000..0x20FF : SATB (64 sprites x 4 words)
 * 0x3000..0x4FFF : 128 16x16 4bpp sprite patterns (64 words each) -> SAT pattern = 0x180 + (tile << 1)
 */
#define PCE_VRAM_BAT  0x0000u
#define PCE_VRAM_BG   0x1000u
#define PCE_VRAM_SATB 0x2000u
#define PCE_VRAM_SPR  0x3000u

static volatile uint8_t retro_vbl_flag = 0;
static vdc_sprite_t retro_satb[64];
static uint8_t retro_oam_idx = 0;

/* 2-channel PSG music sequencer + CH2 SFX timer driven from 60 Hz VBlank ISR */
static uint8_t pce_mus_active = 0;
static uint8_t pce_mus_loop = 1;
static const uint16_t *pce_mus_lead_lut = 0;
static const uint16_t *pce_mus_bass_lut = 0;
static const uint8_t *pce_mus_lead_seq = 0;
static uint8_t pce_mus_lead_len = 0;
static uint8_t pce_mus_lead_idx = 0;
static uint8_t pce_mus_lead_tmr = 0;
static const uint8_t *pce_mus_bass_seq = 0;
static uint8_t pce_mus_bass_len = 0;
static uint8_t pce_mus_bass_idx = 0;
static uint8_t pce_mus_bass_tmr = 0;
static uint8_t pce_sfx_tmr = 0;

static void pce_psg_set_ch(uint8_t ch, uint16_t period, uint8_t vol) {
    *IO_PSG_CH_SELECT = ch;
    if (period == 0 || vol == 0) {
        *IO_PSG_CH_CONTROL = PSG_CH_OFF;
    } else {
        *IO_PSG_CH_FREQ_FINE = (uint8_t)(period & 0xFFu);
        *IO_PSG_CH_FREQ_COARSE = (uint8_t)((period >> 8) & 0x0Fu);
        *IO_PSG_CH_CONTROL = (uint8_t)(PSG_CH_ON | (vol & 0x1Fu));
    }
}

static void pce_music_vbl_step(void) {
    if (pce_sfx_tmr > 0) {
        --pce_sfx_tmr;
        if (pce_sfx_tmr == 0) {
            pce_psg_set_ch(2, 0, 0);
        }
    }
    if (!pce_mus_active || !pce_mus_lead_seq) return;

    if (pce_mus_lead_tmr == 0) {
        if (pce_mus_lead_idx >= pce_mus_lead_len) {
            if (pce_mus_loop) {
                pce_mus_lead_idx = 0;
                pce_mus_bass_idx = 0;
                pce_mus_bass_tmr = 0;
            } else {
                pce_mus_active = 0;
                pce_psg_set_ch(0, 0, 0);
                pce_psg_set_ch(1, 0, 0);
                return;
            }
        }
        {
            uint8_t off = (uint8_t)(pce_mus_lead_idx << 1);
            uint8_t ni = pce_mus_lead_seq[off];
            uint8_t fr = pce_mus_lead_seq[off + 1];
            uint16_t per = pce_mus_lead_lut ? pce_mus_lead_lut[ni] : 0;
            pce_psg_set_ch(0, per, per ? 24u : 0u);
            pce_mus_lead_tmr = fr ? fr : 1u;
            ++pce_mus_lead_idx;
        }
    }
    if (pce_mus_lead_tmr > 0) --pce_mus_lead_tmr;

    if (pce_mus_bass_seq && pce_mus_bass_len > 0) {
        if (pce_mus_bass_tmr == 0) {
            if (pce_mus_bass_idx >= pce_mus_bass_len) {
                pce_mus_bass_idx = 0;
            }
            {
                uint8_t off = (uint8_t)(pce_mus_bass_idx << 1);
                uint8_t ni = pce_mus_bass_seq[off];
                uint8_t fr = pce_mus_bass_seq[off + 1];
                uint16_t per = pce_mus_bass_lut ? pce_mus_bass_lut[ni] : 0;
                pce_psg_set_ch(1, per, per ? 21u : 0u);
                pce_mus_bass_tmr = fr ? fr : 1u;
                ++pce_mus_bass_idx;
            }
        }
        if (pce_mus_bass_tmr > 0) --pce_mus_bass_tmr;
    }
}

__attribute__((interrupt)) void irq_vdc(void) {
    uint8_t st = *IO_VDC_STATUS;
    if (st & VDC_FLAG_VBLANK) {
        retro_vbl_flag = 1;
    }
}

static void retro_pce_psg_init(void) {
    uint8_t i;
    pce_psg_reset();
    *IO_PSG_VOLUME = 0xFFu;

    /* CH0: 50% square wave for lead melody */
    *IO_PSG_CH_SELECT = 0;
    *IO_PSG_CH_CONTROL = 0x40u; /* reset waveform index */
    *IO_PSG_CH_CONTROL = 0x00u;
    for (i = 0; i < 32; ++i) *IO_PSG_CH_SAMPLE = (i < 16) ? 26u : 5u;
    *IO_PSG_CH_VOLUME = 0xFFu;

    /* CH1: Triangle wave for bass */
    *IO_PSG_CH_SELECT = 1;
    *IO_PSG_CH_CONTROL = 0x40u;
    *IO_PSG_CH_CONTROL = 0x00u;
    for (i = 0; i < 16; ++i) *IO_PSG_CH_SAMPLE = (uint8_t)(i << 1);
    for (i = 0; i < 16; ++i) *IO_PSG_CH_SAMPLE = (uint8_t)(30u - (i << 1));
    *IO_PSG_CH_VOLUME = 0xDDu;

    /* CH2: 25% pulse wave for SFX */
    *IO_PSG_CH_SELECT = 2;
    *IO_PSG_CH_CONTROL = 0x40u;
    *IO_PSG_CH_CONTROL = 0x00u;
    for (i = 0; i < 32; ++i) *IO_PSG_CH_SAMPLE = (i < 8) ? 28u : 4u;
    *IO_PSG_CH_VOLUME = 0xEEu;
}

static void retro_pce_music_stop(void) {
    pce_mus_active = 0;
    pce_psg_set_ch(0, 0, 0);
    pce_psg_set_ch(1, 0, 0);
}

static void retro_pce_music_start(
    const uint16_t *lead_lut,
    const uint16_t *bass_lut,
    const uint8_t *lead_seq, uint8_t lead_len,
    const uint8_t *bass_seq, uint8_t bass_len,
    uint8_t loop
) {
    pce_mus_active = 0;
    pce_mus_lead_lut = lead_lut;
    pce_mus_bass_lut = bass_lut;
    pce_mus_lead_seq = lead_seq;
    pce_mus_lead_len = lead_len;
    pce_mus_lead_idx = 0;
    pce_mus_lead_tmr = 0;
    pce_mus_bass_seq = bass_seq;
    pce_mus_bass_len = bass_len;
    pce_mus_bass_idx = 0;
    pce_mus_bass_tmr = 0;
    pce_mus_loop = loop;
    pce_mus_active = (lead_seq && lead_len > 0) ? 1u : 0u;
}

static void retro_pce_beep(void) {
    pce_psg_set_ch(2, 160u, 26u);
    pce_sfx_tmr = 6u;
}

static inline void vdc_reg(uint8_t reg, uint16_t val) {
    *IO_VDC_INDEX = reg;
    *IO_VDC_DATA_LO = (uint8_t)(val & 0xFFu);
    *IO_VDC_DATA_HI = (uint8_t)(val >> 8);
}

static inline void pce_vram_write16(uint16_t w) {
    *IO_VDC_DATA_LO = (uint8_t)(w & 0xFFu);
    *IO_VDC_DATA_HI = (uint8_t)(w >> 8);
}

/* Data past the 48 KB that stay mapped: the build appends it to the HuCard from bank 6 on. */
#define PCE_FAR_BANK 6u
/* Where far offsets count from; pictures move it, and put it back. */
static uint8_t pce_far_base = PCE_FAR_BANK;

/* Copy far data to RAM through the windows at 0x4000-0x7FFF. It runs from RAM, because code
 * and constants of any size may sit in that window. Interrupts are always off. */
__attribute__((noinline, section(".data.pce_far"))) static void pce_far_copy(uint8_t *dst, uint16_t off, uint8_t n) {
    const volatile uint8_t *src = (const volatile uint8_t *)(0x4000u + (off & 0x1FFFu));
    uint8_t bank = (uint8_t)(pce_far_base + (uint8_t)(off >> 13));
    uint8_t i;
    __asm__ volatile("lda %0\n\ttam #4\n\tinc\n\ttam #8" : : "r"(bank) : "a", "p");
    for (i = 0; i != n; ++i) ((volatile uint8_t *)dst)[i] = src[i];
    __asm__ volatile("lda #1\n\ttam #4\n\tinc\n\ttam #8" : : : "a", "p");
}

static uint8_t pce_tile_buf[32];

/* Upload 4bpp BG tiles: 8 words of planes 0 and 1, then 8 words of planes 2 and 3 */
static void retro_pce_upload_bg_tiles(uint16_t far, uint16_t count) {
    uint16_t t;
    uint8_t r;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, PCE_VRAM_BG);
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    for (t = 0; t < count; ++t) {
        pce_far_copy(pce_tile_buf, (uint16_t)(far + (t << 5)), 32);
        for (r = 0; r < 32; r += 2) pce_vram_write16((uint16_t)pce_tile_buf[r] | ((uint16_t)pce_tile_buf[r + 1] << 8));
    }
}

/* Upload 8x8 sprite tiles in the same format into 16x16 sprite patterns (top-left 8x8) */
static void retro_pce_upload_spr_tiles(uint16_t far, uint16_t count) {
    static const uint8_t plane_at[4] = { 0, 1, 16, 17 };
    uint16_t t;
    uint8_t r, p;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, PCE_VRAM_SPR);
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    for (t = 0; t < count; ++t) {
        pce_far_copy(pce_tile_buf, (uint16_t)(far + (t << 5)), 32);
        /* Each plane is 16 words, with the left 8 pixels in the high byte */
        for (p = 0; p < 4; ++p) {
            for (r = 0; r < 16; r += 2) pce_vram_write16((uint16_t)pce_tile_buf[(uint8_t)(plane_at[p] + r)] << 8);
            for (r = 0; r < 8; ++r) pce_vram_write16(0x0000u);
        }
    }
}

static inline void pce_vce_write(uint16_t idx, uint16_t val) {
    *IO_VCE_COLOR_INDEX = idx;
    *IO_VCE_COLOR_DATA = val;
}

/* Text in palette 0, then six room palettes from 10 and all eight of the sprites, kept far */
static void retro_pce_load_palettes(const uint16_t *text, uint16_t far) {
    uint16_t color[16];
    uint8_t p, c;
    /* Overscan / backdrop color = BG palette 0 color 0 */
    pce_vce_write(0x0100u, text[0]);
    for (c = 0; c < 4; ++c) pce_vce_write(VCE_COLOR_INDEX(0, c), text[c]);
    for (p = 10; p < 24; ++p) {
        pce_far_copy((uint8_t *)color, far, 32);
        for (c = 1; c < 16; ++c) pce_vce_write(VCE_COLOR_INDEX(p, c), color[c]);
        far += 32;
    }
}

/* What an empty cell holds, and the palette of text, as the map has them. */
static uint16_t retro_pce_blank = 0x0100u, retro_pce_ink = 0;

static void retro_pce_clear(void) {
    uint16_t i;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, PCE_VRAM_BAT);
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    for (i = 0; i < 1024u; ++i) {
        pce_vram_write16(retro_pce_blank);
    }
}

static void retro_pce_tile(uint8_t x, uint8_t y, uint8_t tile, uint8_t pal) {
    if (x >= 32u || y >= 32u) return;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, (uint16_t)(((uint16_t)y << 5) + x));
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    pce_vram_write16((uint16_t)(((uint16_t)(pal & 0x0Fu) << 12) | (0x0100u + tile)));
}

static uint8_t retro_pce_read_pad(void) {
    uint8_t d, b;
    *IO_JOYPAD = 0x03u;
    *IO_JOYPAD = 0x01u;
    d = (uint8_t)((~(*IO_JOYPAD)) & 0x0Fu);
    *IO_JOYPAD = 0x00u;
    b = (uint8_t)((~(*IO_JOYPAD)) & 0x0Fu);
    return (uint8_t)(
        ((d & 0x01u) ? RETRO_BTN_UP     : 0u) |
        ((d & 0x02u) ? RETRO_BTN_RIGHT  : 0u) |
        ((d & 0x04u) ? RETRO_BTN_DOWN   : 0u) |
        ((d & 0x08u) ? RETRO_BTN_LEFT   : 0u) |
        ((b & 0x01u) ? RETRO_BTN_A      : 0u) |
        ((b & 0x02u) ? RETRO_BTN_B      : 0u) |
        ((b & 0x04u) ? RETRO_BTN_SELECT : 0u) |
        ((b & 0x08u) ? RETRO_BTN_START  : 0u)
    );
}

static void retro_pce_text(uint8_t x, uint8_t y, const char *s) {
    uint8_t col = x;
    if (y >= 32u) return;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, (uint16_t)(((uint16_t)y << 5) + x));
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    while (*s && col < 32u) {
        unsigned char c = (unsigned char)*s++;
        if (c >= 'a' && c <= 'z') c = (unsigned char)(c - 32u);
        if (c == 31u) pce_vram_write16(retro_pce_blank);
        else {
            if (c < 0x20u) c += 128u; /* window tiles */
            else if (c > 0x5Fu) c = 0x20u;
            pce_vram_write16((uint16_t)((0x0100u + c) | retro_pce_ink));
        }
        ++col;
    }
}

static void retro_pce_oam_begin(void) {
    retro_oam_idx = 0;
}

static void retro_pce_oam_sprite(uint8_t x, uint8_t y, uint8_t tile, uint8_t pal) {
    if (retro_oam_idx >= 64u) return;
    retro_satb[retro_oam_idx].y = (uint16_t)y + 64u;
    retro_satb[retro_oam_idx].x = (uint16_t)x + 32u;
    retro_satb[retro_oam_idx].pattern = (uint16_t)(0x0180u + ((uint16_t)tile << 1));
    retro_satb[retro_oam_idx].attr = (uint16_t)(VDC_SPRITE_FG | (pal & 0x0Fu));
    ++retro_oam_idx;
}

static void retro_pce_oam_end(void) {
    uint8_t i;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, PCE_VRAM_SATB);
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    for (i = 0; i < retro_oam_idx; ++i) {
        pce_vram_write16(retro_satb[i].y);
        pce_vram_write16(retro_satb[i].x);
        pce_vram_write16(retro_satb[i].pattern);
        pce_vram_write16(retro_satb[i].attr);
    }
    for (; i < 64u; ++i) {
        pce_vram_write16(0u);
        pce_vram_write16(0u);
        pce_vram_write16(0u);
        pce_vram_write16(0u);
    }
}

static void retro_pce_hide_sprites(void) {
    retro_oam_idx = 0;
    retro_pce_oam_end();
}

static void retro_pce_wait_vblank(void) {
    while (((*IO_VDC_STATUS) & VDC_FLAG_VBLANK) == 0u) {}
    pce_music_vbl_step();
}

/* Give initialized variables (and pce_far_copy) their contents. Call this first in main: the
 * llvm-mos PC Engine startup has the source and destination of this copy swapped. */
static inline void retro_pce_init_data(void) {
    __asm__ volatile("tii __data_load_start, __data_start, #__data_size" : : : "memory");
}

static void retro_pce_init(void) {
    pce_cpu_irq_disable();
    pce_vdc_set_resolution(256, 240, 0);
    vdc_reg(VDC_REG_CONTROL, 0x0000u);
    vdc_reg(VDC_REG_MEMORY, VDC_BG_SIZE_32_32);
    vdc_reg(VDC_REG_BG_SCROLL_X, 0);
    vdc_reg(VDC_REG_BG_SCROLL_Y, 0);
    vdc_reg(VDC_REG_DMA_CONTROL, VDC_DMA_REPEAT_SATB);
    vdc_reg(VDC_REG_SATB_START, PCE_VRAM_SATB);
    retro_pce_clear();
    retro_pce_hide_sprites();
    retro_pce_psg_init();
}

static void retro_pce_display_off(void) {
    vdc_reg(VDC_REG_CONTROL, VDC_CONTROL_IRQ_VBLANK);
}

static void retro_pce_display_on(void) {
    (void)*IO_VDC_STATUS;
    vdc_reg(VDC_REG_CONTROL, VDC_CONTROL_ENABLE_BG | VDC_CONTROL_ENABLE_SPRITE | VDC_CONTROL_IRQ_VBLANK);
}
