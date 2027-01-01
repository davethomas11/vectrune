//! Shared C for the console backends: platformer physics (Genesis, SNES, GBA), and the enemy
//! movement and `@Rule` handling that every backend except the NES and Atari 2600 uses.
//!
//! Matches the NES, Game Boy, and PC Engine backends: gravity is applied every
//! `gravity_interval` frames, falls are capped at `max_fall`, and both feet and head
//! corners are probed against solid tiles.

use crate::apps::retro::nes_assets::{
    NesCompiledGame, NesRule, NesRuleAction, BEHAV_BOUNCE, BEHAV_PATROL, BEHAV_PLATFORMER_PLAYER,
    BEHAV_TOPDOWN_PLAYER, COLL_HAZARD, COLL_SOLID,
};
use std::fmt::Write as _;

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

/// Emit `step_topdown()`: eight-way walking against solid tiles, with the same corner assist as
/// the web preview and NES. Walking straight into the edge of an opening slides the player into
/// line with it. Returns 1 if the player moved. `tile_flags_at()` must report `COLL_SOLID`
/// outside the room.
pub fn topdown_step_c(u8_ty: &str, s16_ty: &str) -> String {
    r#"static U8 td_clear(const RetroActorDef *def, S16 x, S16 y) {
    S16 r = x + (def->hitbox_w ? def->hitbox_w : 8) - 2;
    S16 b = y + (def->hitbox_h ? def->hitbox_h : 8) - 2;
    return ((tile_flags_at(x + 1, y + 1) | tile_flags_at(r, y + 1) |
             tile_flags_at(x + 1, b) | tile_flags_at(r, b)) & COLL_SOLID) ? 0 : 1;
}

static U8 step_topdown(Entity *e, const RetroActorDef *def, U8 left, U8 right, U8 up, U8 down) {
    S16 spd = def->speed ? def->speed : 1;
    S16 x = e->x, y = e->y, dx = 0, dy = 0, off, step;
    U8 k, moved = 0;
    if (left) dx = 0 - spd; else if (right) dx = spd;
    if (up) dy = 0 - spd; else if (down) dy = spd;
    if (dx != 0 && td_clear(def, x + dx, y)) { x += dx; moved = 1; }
    if (dy != 0 && td_clear(def, x, y + dy)) { y += dy; moved = 1; }
    if (!moved && (dx == 0) != (dy == 0)) {
        for (k = 2; k < 14; ++k) {
            off = k >> 1;
            step = (off > spd) ? spd : off;
            if (k & 1) { off = 0 - off; step = 0 - step; }
            if (dx != 0) {
                if (!td_clear(def, x + dx, y + off) || !td_clear(def, x, y + step)) continue;
                y += step;
            } else {
                if (!td_clear(def, x + off, y + dy) || !td_clear(def, x + step, y)) continue;
                x += step;
            }
            moved = 1;
            break;
        }
    }
    e->x = x;
    e->y = y;
    return moved;
}
"#
    .replace("U8", u8_ty)
    .replace("S16", s16_ty)
}

/// `@Rule` blocks as C, split by what triggers them.
pub struct RulesC {
    pub stomp: String,
    pub touch: String,
    pub hazard: String,
}

/// Translate `@Rule` blocks to C for the player `entities[i]` and the other actor `entities[j]`.
///
/// Room changes only set `level_req` (1 = next level, 2 + n = room n), because the caller is
/// still looping over the entities that loading a room replaces.
///
/// `beep` is the C call for `play <sound>`, where `{n}` stands for the sound's number.
pub fn rules_c(rules: &[NesRule], u8_ty: &str, invuln: &str, beep: &str) -> RulesC {
    let mut out = RulesC { stomp: String::new(), touch: String::new(), hazard: String::new() };
    for rule in rules {
        let mut body = String::new();
        for act in &rule.actions {
            let line = match act {
                NesRuleAction::AddScore(n) => format!("score += {n};"),
                NesRuleAction::DamagePlayer(n) => format!(
                    "if ({invuln} == 0) {{ player_hp = (player_hp > {n}) ? ({u8_ty})(player_hp - {n}) : 0; {invuln} = 45; }}"
                ),
                NesRuleAction::HealPlayer(n) => {
                    format!("if (player_hp < 9) player_hp = ({u8_ty})(player_hp + {n});")
                }
                NesRuleAction::PlaySfx(n) => format!("{};", beep.replace("{n}", &n.to_string())),
                NesRuleAction::DestroyOther => "entities[j].active = 0;".to_string(),
                NesRuleAction::BouncePlayer => "entities[i].vy = -5;".to_string(),
                NesRuleAction::Respawn => {
                    "entities[i].x = spawn_x; entities[i].y = spawn_y; entities[i].vy = 0;".to_string()
                }
                NesRuleAction::GotoRoom(rid) => format!("level_req = {};", u16::from(*rid) + 2),
                NesRuleAction::NextLevel => "level_req = 1;".to_string(),
            };
            let _ = writeln!(body, "                {line}");
        }
        let (dst, cond) = if rule.target_is_hazard {
            (&mut out.hazard, format!("entities[i].def == {}", rule.subject_actor))
        } else {
            let dst = if rule.is_stomp {
                body.push_str("                stomped = 1;\n");
                &mut out.stomp
            } else {
                &mut out.touch
            };
            (dst, format!("entities[i].def == {} && entities[j].def == {}", rule.subject_actor, rule.target_id))
        };
        let _ = writeln!(dst, "            if ({cond}) {{\n{body}            }}");
    }
    out
}

/// Emit `step_enemy()`: patrolling actors turn at walls, hazards, and ledges; bouncing actors
/// turn at walls and bob 6 pixels around their spawn height. Both match the NES backend.
///
/// `Entity` needs `base_y`, and a new room must set `vx` and `vy` to 1 for these actors: here
/// they are only directions (1 = right or down, 0 = left or up).
pub fn enemy_step_c(u8_ty: &str, s16_ty: &str) -> String {
    format!(
        r#"#if !RETRO_HAS_RPG
#define IS_ENEMY(d) (RETRO_ACTOR_DEFS[d].behavior == {BEHAV_PATROL} || RETRO_ACTOR_DEFS[d].behavior == {BEHAV_BOUNCE})
static U8 enemy_tick = 0;
static void step_enemy(Entity *e, const RetroActorDef *def) {{
    U8 patrol = (def->behavior == {BEHAV_PATROL});
    if ((enemy_tick & 1) == 0) {{
        S16 nx = e->x;
        S16 probe;
        U8 hit;
        if (e->vx) {{ nx = nx + 1; probe = nx + def->hitbox_w; }}
        else {{ nx = nx - 1; probe = nx; }}
        hit = tile_flags_at(probe, e->y + 4);
        if (patrol) {{
            hit = hit & {wall};
            if (!hit && !(tile_flags_at(probe, e->y + def->hitbox_h + 1) & {floor})) hit = 1;
        }} else {{
            hit = hit & {COLL_SOLID};
        }}
        if (hit) e->vx = e->vx ? 0 : 1;
        else e->x = nx;
    }}
    if (!patrol && (enemy_tick & 3) == 0) {{
        S16 ny = e->y;
        if (e->vy) ny = ny + 1; else ny = ny - 1;
        if (ny + 6 <= e->base_y || ny >= e->base_y + 6) e->vy = e->vy ? 0 : 1;
        else e->y = ny;
    }}
}}
#endif
"#,
        wall = COLL_SOLID | COLL_HAZARD,
        floor = COLL_SOLID | 0x04,
    )
    .replace("U8", u8_ty)
    .replace("S16", s16_ty)
}

/// Emit `apply_rules(i)`: run the game's `@Rule` blocks for the player in `entities[i]`.
/// Returns 1 if the player touched another actor.
pub fn apply_rules_c(rules: &RulesC, u8_ty: &str, s16_ty: &str) -> String {
    format!(
        r#"static {u8_ty} level_req = 0; /* set by rules: 1 = next level, 2 + n = room n */
static {u8_ty} apply_rules({u8_ty} i) {{
    {u8_ty} j, stomped, touched = 0;
    const RetroActorDef *def = &RETRO_ACTOR_DEFS[entities[i].def];
    const RetroActorDef *odef;
    const Entity *o = entities;
    {s16_ty} left, right, top, bottom;
    if (def->behavior != {BEHAV_PLATFORMER_PLAYER} && def->behavior != {BEHAV_TOPDOWN_PLAYER}) return 0;
    if (tile_flags_at(entities[i].x + 3, entities[i].y + 4) & {COLL_HAZARD}) {{
{hazard}    }}
    left = entities[i].x;
    top = entities[i].y;
    right = left + def->hitbox_w;
    bottom = top + def->hitbox_h;
    for (j = 0; j < MAX_ENTITIES; ++j, ++o) {{
        if (!o->active || o->y >= bottom || o->x >= right || i == j) continue;
        odef = &RETRO_ACTOR_DEFS[o->def];
        if (top < o->y + odef->hitbox_h && left < o->x + odef->hitbox_w) {{
            stomped = 0;
            touched = 1;
            if (entities[i].vy > 0 && top < o->y) {{
{stomp}            }}
            if (!stomped) {{
{touch}            }}
        }}
    }}
    return touched;
}}
"#,
        hazard = rules.hazard,
        stomp = rules.stomp,
        touch = rules.touch,
    )
}

/// `#define`s for the game-over and victory screens, from their `@Menu` blocks.
pub fn end_screen_defines(ir: &NesCompiledGame) -> String {
    let mut out = String::new();
    for (key, menu, title, subtitle) in [
        ("GAMEOVER", ir.gameover_menu, "GAME OVER", ""),
        ("VICTORY", ir.victory_menu, "VICTORY!", ""),
    ] {
        let menu = menu.and_then(|i| ir.menus.get(i as usize));
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let title = menu.map_or(title, |m| m.title.as_str());
        let subtitle = menu.map_or(subtitle, |m| m.subtitle.as_str());
        let _ = writeln!(out, "#define RETRO_{key}_TITLE \"{}\"", esc(title));
        let _ = writeln!(out, "#define RETRO_{key}_TITLE_LEN {}", title.chars().count());
        let _ = writeln!(out, "#define RETRO_{key}_SUBTITLE \"{}\"", esc(subtitle));
        let _ = writeln!(out, "#define RETRO_{key}_SUBTITLE_LEN {}", subtitle.chars().count());
        let _ = writeln!(out, "#define RETRO_{key}_MUSIC {}", menu.map_or(-1, |m| m.music_index));
    }
    out
}
