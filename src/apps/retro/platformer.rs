//! Shared C platformer physics for the 16/32-bit backends (Genesis, SNES, GBA).
//!
//! Matches the NES, Game Boy, and PC Engine backends: gravity is applied every
//! `gravity_interval` frames, falls are capped at `max_fall`, and both feet and head
//! corners are probed against solid tiles.

/// Emit `step_platformer()`. The generated file must already define `Entity`,
/// `RetroActorDef`, `COLL_SOLID`, and `tile_flags_at()`.
pub fn platformer_step_c(u8_ty: &str, s8_ty: &str, s16_ty: &str) -> String {
    r#"#define RETRO_TILE_ONE_WAY 0x04
static U8 grav_tick = 0;

static void step_platformer(Entity *e, const RetroActorDef *def, U8 left, U8 right, U8 jump_pressed) {
    S16 bw = def->hitbox_w ? def->hitbox_w : 8;
    S16 bh = def->hitbox_h ? def->hitbox_h : 8;
    S16 spd = def->speed ? def->speed : 2;
    S16 max_fall = def->max_fall ? def->max_fall : 4;
    S16 vy = e->vy;
    S16 nx = e->x;
    S16 ny;
    if (left) nx -= spd;
    if (right) nx += spd;
    if (nx != e->x &&
        !(tile_flags_at(nx + 1, e->y + 1) & COLL_SOLID) &&
        !(tile_flags_at(nx + bw - 2, e->y + 1) & COLL_SOLID) &&
        !(tile_flags_at(nx + 1, e->y + bh - 2) & COLL_SOLID) &&
        !(tile_flags_at(nx + bw - 2, e->y + bh - 2) & COLL_SOLID)) {
        e->x = nx;
    }
    if (jump_pressed && e->grounded) vy = 0 - (S16)def->jump;
    ++grav_tick;
    if (grav_tick >= (def->gravity_interval ? def->gravity_interval : 1)) {
        grav_tick = 0;
        if (vy < max_fall) vy += def->gravity ? def->gravity : 1;
    }
    ny = e->y + vy;
    e->grounded = 0;
    if (vy >= 0) {
        S16 top = (ny + bh) & ~7;
        U8 under = tile_flags_at(e->x + 1, ny + bh) | tile_flags_at(e->x + bw - 2, ny + bh);
        /* One-way tiles only catch feet that were above them. */
        if ((under & COLL_SOLID) || ((under & RETRO_TILE_ONE_WAY) && e->y + bh <= top)) {
            ny = top - bh;
            vy = 0;
            e->grounded = 1;
        }
    } else {
        if (ny < 0) ny = 0;
        if ((tile_flags_at(e->x + 1, ny) & COLL_SOLID) ||
            (tile_flags_at(e->x + bw - 2, ny) & COLL_SOLID)) {
            ny = e->y;
            vy = 0;
        }
    }
    e->y = ny;
    e->vy = (S8)vy;
}
"#
    .replace("U8", u8_ty)
    .replace("S8", s8_ty)
    .replace("S16", s16_ty)
}
