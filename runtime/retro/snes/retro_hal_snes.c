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
#define RETRO_BTN_A      KEY_A
#define RETRO_BTN_B      KEY_B
#define RETRO_BTN_START  KEY_START
#define RETRO_BTN_SELECT KEY_SELECT

static u8 retro_snes_oam_slot = 0;

static void retro_snes_init(void) {
    consoleInit();
    setMode(BG_MODE1, 0);
    bgSetDisable(1);
    bgSetDisable(2);
    oamInit();
}

static void retro_snes_oam_begin(void) {
    retro_snes_oam_slot = 0;
}

static void retro_snes_oam_sprite(u16 x, u16 y, u16 tile_id, u8 pal_slot) {
    if (retro_snes_oam_slot >= 128) {
        return;
    }
    oamSet(
        retro_snes_oam_slot * 4,
        x,
        y,
        3,
        0,
        0,
        tile_id,
        pal_slot & 7
    );
    oamSetEx(retro_snes_oam_slot * 4, OBJ_SMALL, OBJ_SHOW);
    retro_snes_oam_slot++;
}

static void retro_snes_oam_end(void) {
    while (retro_snes_oam_slot < 32) {
        oamSetVisible(retro_snes_oam_slot * 4, OBJ_HIDE);
        retro_snes_oam_slot++;
    }
}

static u16 retro_snes_read_pad1(void) {
    return padsCurrent(0);
}
