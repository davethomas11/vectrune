/* Vectrune Retro shared HAL header (Phase 1 placeholder, expanded in Phase 3). */
#ifndef VECTRUNE_RETRO_HAL_H
#define VECTRUNE_RETRO_HAL_H

#include <stdint.h>

#define RETRO_BTN_RIGHT  (1u << 0)
#define RETRO_BTN_LEFT   (1u << 1)
#define RETRO_BTN_DOWN   (1u << 2)
#define RETRO_BTN_UP     (1u << 3)
#define RETRO_BTN_START  (1u << 4)
#define RETRO_BTN_SELECT (1u << 5)
#define RETRO_BTN_B      (1u << 6)
#define RETRO_BTN_A      (1u << 7)

void retro_init(void);
void retro_wait_vblank(void);
uint16_t retro_read_pad(uint8_t port);
void retro_set_scroll(int16_t x, int16_t y);
void retro_oam_begin(void);
void retro_oam_sprite(int16_t x, int16_t y, uint16_t tile, uint8_t attr);
void retro_oam_end(void);
void retro_sfx_play(uint8_t sfx_id);
void retro_music_play(uint8_t track_id);

#endif /* VECTRUNE_RETRO_HAL_H */
