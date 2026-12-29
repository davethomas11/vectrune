/*
 * Vectrune Retro Game Boy / Game Boy Color / SMS / Game Gear HAL
 * Target SDK: GBDK-2020 (https://github.com/gbdk-2020/gbdk-2020)
 */

#include <stdint.h>
#if defined(SEGA)
#include <sms/sms.h>
#else
#include <gb/gb.h>
#include <gb/cgb.h>
#endif

static uint8_t retro_gb_oam_cursor = 0;

static void retro_gb_init(void) {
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
    set_sprite_tile(retro_gb_oam_cursor, tile);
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

static void retro_gb_beep(void) {
#if !defined(SEGA)
    NR52_REG = 0x80;
    NR51_REG = 0xFF;
    NR50_REG = 0x77;
    NR10_REG = 0x16;
    NR11_REG = 0x80;
    NR12_REG = 0xF3;
    NR13_REG = 0x83;
    NR14_REG = 0x87;
#endif
}
