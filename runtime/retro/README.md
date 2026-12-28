# Vectrune Retro Runtime HAL

This directory holds the per-chipset C Hardware Abstraction Layer (HAL) used by
`vectrune retro build` when lowering declarative `.rune` games into classic
console ROMs:

- `nes/` — NES (6502 / 2A03 / PPU) HAL targeting `llvm-mos` (and `cc65` fallback).
- `genesis/` — Sega Genesis / Mega Drive (68000 / VDP / YM2612+PSG) HAL targeting `SGDK`.
- `snes/` — Super Nintendo (65c816 / PPU / SPC700) HAL targeting `PVSnesLib`.

## Shared HAL Contract (Phase 2/3)

Every chipset HAL implements the same minimal fixed-point C header (`retro_hal.h`):

- `void retro_init(void);` — Initialize video, palettes, tile banks, audio, and controllers.
- `void retro_wait_vblank(void);` — Sync to 60Hz (NTSC) or 50Hz (PAL) vertical blank.
- `uint16_t retro_read_pad(uint8_t port);` — Read classic gamepad bitmask (`UP`, `DOWN`, `LEFT`, `RIGHT`, `A`, `B`, `START`, `SELECT`, plus 16-bit extras).
- `void retro_load_palette(uint8_t slot, const uint8_t *entries);`
- `void retro_load_room(uint8_t room_id);`
- `void retro_set_scroll(int16_t x, int16_t y);`
- `void retro_oam_begin(void);` / `void retro_oam_sprite(int16_t x, int16_t y, uint16_t tile, uint8_t attr);` / `void retro_oam_end(void);`
- `void retro_hud_print(uint8_t col, uint8_t row, const char *text);`
- `void retro_sfx_play(uint8_t sfx_id);` / `void retro_music_play(uint8_t track_id);`
