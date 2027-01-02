/*
 * Vectrune Retro NES Hardware Abstraction Layer (6502 / 2C02 PPU / 2A03 APU)
 * Target compiler: llvm-mos (mos-nes-nrom-clang)
 */

#include <stdint.h>

#define PPUCTRL   (*(volatile uint8_t *)0x2000)
#define PPUMASK   (*(volatile uint8_t *)0x2001)
#define PPUSTATUS (*(volatile uint8_t *)0x2002)
#define OAMADDR   (*(volatile uint8_t *)0x2003)
#define PPUSCROLL (*(volatile uint8_t *)0x2005)
#define PPUADDR   (*(volatile uint8_t *)0x2006)
#define PPUDATA   (*(volatile uint8_t *)0x2007)
#define OAMDMA    (*(volatile uint8_t *)0x4014)

#define APU_PULSE1_CTRL (*(volatile uint8_t *)0x4000)
#define APU_PULSE1_SWP  (*(volatile uint8_t *)0x4001)
#define APU_PULSE1_LO   (*(volatile uint8_t *)0x4002)
#define APU_PULSE1_HI   (*(volatile uint8_t *)0x4003)
#define APU_PULSE2_CTRL (*(volatile uint8_t *)0x4004)
#define APU_PULSE2_SWP  (*(volatile uint8_t *)0x4005)
#define APU_PULSE2_LO   (*(volatile uint8_t *)0x4006)
#define APU_PULSE2_HI   (*(volatile uint8_t *)0x4007)
#define APU_TRI_CTRL    (*(volatile uint8_t *)0x4008)
#define APU_TRI_LO      (*(volatile uint8_t *)0x400A)
#define APU_TRI_HI      (*(volatile uint8_t *)0x400B)
#define APU_NOISE_CTRL  (*(volatile uint8_t *)0x400C)
#define APU_NOISE_LO    (*(volatile uint8_t *)0x400E)
#define APU_NOISE_HI    (*(volatile uint8_t *)0x400F)
#define APU_STATUS      (*(volatile uint8_t *)0x4015)

#define JOY1 (*(volatile uint8_t *)0x4016)

#define RETRO_BTN_A      (1u << 7)
#define RETRO_BTN_B      (1u << 6)
#define RETRO_BTN_SELECT (1u << 5)
#define RETRO_BTN_START  (1u << 4)
#define RETRO_BTN_UP     (1u << 3)
#define RETRO_BTN_DOWN   (1u << 2)
#define RETRO_BTN_LEFT   (1u << 1)
#define RETRO_BTN_RIGHT  (1u << 0)

/* 256-byte page-aligned OAM shadow buffer for hardware DMA ($4014). */
static uint8_t retro_oam_buf[256] __attribute__((aligned(256)));
static uint8_t retro_oam_cursor = 0;

static void retro_wait_vblank(void) {
    while ((PPUSTATUS & 0x80) == 0) {
    }
}

static void retro_ppu_off(void) {
    PPUMASK = 0x00;
    PPUCTRL = 0x00;
}

static void retro_ppu_on(void) {
    (void)PPUSTATUS;
    PPUADDR = 0x00;
    PPUADDR = 0x00;
    PPUSCROLL = 0x00;
    PPUSCROLL = 0x00;
    /* BG from pattern table 0 ($0000), Sprites from pattern table 1 ($1000). */
    PPUCTRL = 0x08;
    /* Show BG + Sprites including leftmost 8 pixels. */
    PPUMASK = 0x1E;
}

static void retro_init(void) {
    retro_ppu_off();
    /* Wait two VBlanks for PPU warm-up. */
    retro_wait_vblank();
    retro_wait_vblank();
    /* Enable Pulse 1, Pulse 2, Triangle, and Noise APU channels. */
    APU_STATUS = 0x0F;
    APU_PULSE2_SWP = 0x00;
}

static void retro_load_palettes(const uint8_t *bg16, const uint8_t *spr16) {
    uint8_t i;
    (void)PPUSTATUS;
    PPUADDR = 0x3F;
    PPUADDR = 0x00;
    for (i = 0; i < 16; ++i) {
        PPUDATA = bg16[i];
    }
    for (i = 0; i < 16; ++i) {
        PPUDATA = spr16[i];
    }
}

static void retro_clear_nametable(void) {
    uint16_t i;
    (void)PPUSTATUS;
    PPUADDR = 0x20;
    PPUADDR = 0x00;
    for (i = 0; i < 960; ++i) {
        PPUDATA = 0x00;
    }
    for (i = 0; i < 64; ++i) {
        PPUDATA = 0x00;
    }
}

static void retro_load_nametable(const uint8_t *nt960, const uint8_t *attr64) {
    uint16_t i;
    (void)PPUSTATUS;
    PPUADDR = 0x20;
    PPUADDR = 0x00;
    for (i = 0; i < 960; ++i) {
        PPUDATA = nt960[i];
    }
    for (i = 0; i < 64; ++i) {
        PPUDATA = attr64[i];
    }
}

static void retro_print_text(uint8_t col, uint8_t row, const char *text) {
    uint16_t addr = 0x2000u + ((uint16_t)row << 5) + (uint16_t)col;
    (void)PPUSTATUS;
    PPUADDR = (uint8_t)(addr >> 8);
    PPUADDR = (uint8_t)(addr & 0xFF);
    while (*text) {
        uint8_t ch = (uint8_t)*text++;
        if (ch >= 'a' && ch <= 'z') {
            ch = (uint8_t)(ch - 32);
        }
        if (ch < 0x20) {
            ch += 128; /* window tiles */
        } else if (ch > 0x5F) {
            ch = 0x20;
        }
        PPUDATA = ch;
    }
}

static void retro_oam_begin(void) {
    retro_oam_cursor = 0;
}

static void retro_oam_sprite(uint8_t x, uint8_t y, uint8_t tile, uint8_t pal_slot) {
    if (retro_oam_cursor >= 252) {
        return;
    }
    retro_oam_buf[retro_oam_cursor + 0] = (uint8_t)(y > 0 ? y - 1 : 0);
    retro_oam_buf[retro_oam_cursor + 1] = tile;
    retro_oam_buf[retro_oam_cursor + 2] = (uint8_t)(pal_slot & 0x03);
    retro_oam_buf[retro_oam_cursor + 3] = x;
    retro_oam_cursor = (uint8_t)(retro_oam_cursor + 4);
}

static void retro_oam_end(void) {
    uint8_t i = retro_oam_cursor;
    while (i < 252) {
        retro_oam_buf[i] = 0xF8; /* Move unused sprites off-screen */
        i = (uint8_t)(i + 4);
    }
    retro_oam_buf[252] = 0xF8;
}

static void retro_oam_dma_commit(void) {
    OAMADDR = 0x00;
    OAMDMA = (uint8_t)(((uintptr_t)retro_oam_buf) >> 8);
}

static uint8_t retro_read_pad1(void) {
    uint8_t buttons = 0;
    uint8_t i;
    JOY1 = 1;
    JOY1 = 0;
    for (i = 0; i < 8; ++i) {
        buttons = (uint8_t)((buttons << 1) | (JOY1 & 1));
    }
    return buttons;
}

static void retro_music_set_lead(uint16_t timer) {
    if (timer == 0) {
        APU_PULSE2_CTRL = 0x30; /* Silence (constant volume 0) */
    } else {
        APU_PULSE2_CTRL = 0xB5; /* 50% duty, constant volume 5 */
        APU_PULSE2_SWP  = 0x00;
        APU_PULSE2_LO   = (uint8_t)(timer & 0xFF);
        APU_PULSE2_HI   = (uint8_t)(0x08 | ((timer >> 8) & 0x07));
    }
}

static void retro_music_set_bass(uint16_t timer) {
    if (timer == 0) {
        APU_TRI_CTRL = 0x80; /* Silence triangle */
    } else {
        APU_TRI_CTRL = 0xFF; /* Continuous triangle note */
        APU_TRI_LO   = (uint8_t)(timer & 0xFF);
        APU_TRI_HI   = (uint8_t)(0x08 | ((timer >> 8) & 0x07));
    }
}

static void retro_play_apu_sfx(uint8_t channel, uint16_t timer, uint8_t duration) {
    (void)duration;
    if (channel == 2) {
        APU_NOISE_CTRL = 0x1F;
        APU_NOISE_LO   = (uint8_t)(timer & 0x0F);
        APU_NOISE_HI   = 0x28;
    } else {
        /* Route melodic SFX to Pulse 1 so Triangle bass music keeps playing cleanly. */
        APU_PULSE1_CTRL = 0x9F; /* 50% duty, constant volume */
        APU_PULSE1_SWP  = 0x00;
        APU_PULSE1_LO   = (uint8_t)(timer & 0xFF);
        APU_PULSE1_HI   = (uint8_t)(0x28 | ((timer >> 8) & 0x07));
    }
}
