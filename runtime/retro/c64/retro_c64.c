/* Vectrune Retro: Commodore 64 runtime.
 *
 * The VIC-II reads bank 3, from the RAM underneath the KERNAL ROM, so graphics take nothing away
 * from the program: charset at $E000, sprite shapes at $E800 and $F400, screen at $F000.
 * Moving actors are hardware sprites, one sprite per color. Everything that stands still (coins,
 * doors) is drawn with characters, which leaves all eight sprites for things that move.
 * Interrupts stay off: the main loop runs once per frame.
 */
#include <stdint.h>
#include "game_data.h"

#define POKE(a) (*(volatile uint8_t *)(a))
#define VIC_SPR_POS  ((volatile uint8_t *)0xD000)
#define VIC_SPR_MSB  POKE(0xD010)
#define VIC_CTRL1    POKE(0xD011)
#define VIC_RASTER   POKE(0xD012)
#define VIC_SPR_ON   POKE(0xD015)
#define VIC_CTRL2    POKE(0xD016)
#define VIC_MEMORY   POKE(0xD018)
#define VIC_BORDER   POKE(0xD020)
#define VIC_BG       POKE(0xD021)
#define VIC_MULTI_1  POKE(0xD022)
#define VIC_MULTI_2  POKE(0xD023)
#define VIC_SPR_COL  ((volatile uint8_t *)0xD027)
#define SID          ((volatile uint8_t *)0xD400)
#define COLOR_RAM    ((volatile uint8_t *)0xD800)
#define CIA1_PRA     POKE(0xDC00)
#define CIA2_PRA     POKE(0xDD00)
#define CHARSET_RAM  ((volatile uint8_t *)0xE000)
#define SCREEN_RAM   ((volatile uint8_t *)0xF000)
#define SPR_POINTERS ((volatile uint8_t *)0xF3F8)

#define JOY_UP    0x01
#define JOY_DOWN  0x02
#define JOY_LEFT  0x04
#define JOY_RIGHT 0x08
#define JOY_FIRE  0x10

#define COLS 40
#define ROWS 24 /* below the status line */
#define COLL_SOLID 0x01

enum { MODE_TITLE, MODE_PLAY, MODE_GAMEOVER, MODE_VICTORY };

typedef struct {
    uint8_t active, def, shown;
    int16_t x, y, base_y;
    int8_t vx, vy;
    uint8_t grounded;
} Entity;

static Entity entities[MAX_ENTITIES];
static uint8_t entity_count, mode, current_room, invuln, player_hp, hud_hp;
static uint16_t score, hud_score;
static int16_t spawn_x, spawn_y;
static uint8_t room_tiles[MAX_ROOM_TILES];
static uint8_t room_w, room_h, off_x, off_y, cam_x, cam_y;
static uint16_t row_start[MAX_ROOM_ROWS];
static uint16_t screen_row[25];
static uint8_t enemy_tick; /* counts steps; the game rules below use it too */
static uint8_t movers[MAX_ENTITIES], mover_count;
static uint8_t hero_rests; /* the walk cycle stops when the player stands still */
static uint8_t scrolled; /* the camera moved this step */
static uint8_t redraw; /* a still actor appeared, changed, or was collected */
static uint8_t frame, anim_tick, prev_joy, is_pal;

/* Sprite registers for the next frame, written out during vertical blank. */
static uint8_t spr_pos[16], spr_msb, spr_on, spr_shape[8], spr_color[8];
static uint8_t spr_entity[8], spr_layer[8], spr_used;
/* Looked up once per room, because eight sprites a frame add up at 1 MHz. */
static const Entity *spr_who[8];
static int16_t spr_dx[8], spr_dy[8];
static uint8_t spr_frames[8][4], spr_hero[8];

/* ---------- Sound: three SID voices. Sound effects borrow the third from the harmony. ---------- */

static const uint8_t *voice_data[3];
static uint16_t voice_len[3], voice_pos[3];
static uint8_t voice_wait[3];
static uint8_t music_loops;
static int8_t active_music = -2;
static const uint16_t *sfx_data;
static uint8_t sfx_left, sfx_wave;
static const uint8_t VOICE_WAVE[3] = { 0x40, 0x20, 0x10 }; /* pulse, sawtooth, triangle */

static void sid_freq(uint8_t reg, uint16_t f) {
    if (is_pal) f += (f >> 5) + (f >> 7); /* the PAL clock is 3.8% slower */
    SID[reg] = (uint8_t)f;
    SID[reg + 1] = (uint8_t)(f >> 8);
}

static void sid_init(void) {
    uint8_t i;
    for (i = 0; i < 25; ++i) SID[i] = 0;
    SID[3] = 0x04;                  /* lead: 25% pulse */
    SID[5] = 0x09; SID[6] = 0x60;
    SID[12] = 0x0A; SID[13] = 0x50; /* bass */
    SID[17] = 0x08;
    SID[19] = 0x09; SID[20] = 0x80; /* harmony and effects */
    SID[24] = 0x0F;
}

static void select_music(int8_t id) {
    uint8_t v;
    if (id == active_music) return;
    active_music = id;
    for (v = 0; v < 3; ++v) {
        voice_len[v] = 0;
        SID[v * 7 + 4] = VOICE_WAVE[v];
        if (id >= 0) {
            voice_data[v] = C64_MUSIC[(uint8_t)id][v];
            voice_len[v] = C64_MUSIC_LEN[(uint8_t)id][v];
            voice_pos[v] = 0;
            voice_wait[v] = 1;
        }
    }
    if (id >= 0) music_loops = C64_MUSIC_LOOPS[(uint8_t)id];
}

static void c64_sfx(uint8_t id) {
    sfx_data = C64_SFX[id];
    sfx_left = C64_SFX_LEN[id];
    sfx_wave = C64_SFX_WAVE[id];
}

static void sound_tick(void) {
    uint8_t v, reg = 0;
    for (v = 0; v < 3; ++v, reg += 7) {
        uint8_t wave = VOICE_WAVE[v];
        if (v == 2 && sfx_left) {
            sid_freq(14, *sfx_data++);
            SID[18] = (--sfx_left) ? (sfx_wave | 1) : sfx_wave;
        }
        if (!voice_len[v]) continue;
        if (--voice_wait[v] == 0) {
            uint8_t note;
            if (voice_pos[v] >= voice_len[v]) {
                if (!music_loops) { voice_len[v] = 0; continue; }
                voice_pos[v] = 0;
            }
            note = voice_data[v][voice_pos[v]];
            voice_wait[v] = voice_data[v][voice_pos[v] + 1];
            voice_pos[v] += 2;
            if (note && !(v == 2 && sfx_left)) {
                sid_freq(reg, C64_NOTES[note]);
                SID[reg + 4] = wave | 1;
            }
        } else if (voice_wait[v] == 1 && !(v == 2 && sfx_left)) {
            SID[reg + 4] = wave; /* release before the next note */
        }
    }
}

/* ---------- Screen ---------- */

static void put_char(uint8_t x, uint8_t y, uint8_t ch) {
    uint16_t at = screen_row[y] + x;
    SCREEN_RAM[at] = ch;
    COLOR_RAM[at] = C64_CHAR_COLOR[ch];
}

static void clear_screen(void) {
    uint16_t i;
    VIC_SPR_ON = spr_on = 0; /* a new screen takes a few frames to draw */
    for (i = 0; i < 1000; ++i) { SCREEN_RAM[i] = 0; COLOR_RAM[i] = 0; }
    spr_used = 0;
}

static void print(uint8_t x, uint8_t y, const char *s, uint8_t color) {
    uint16_t at = screen_row[y] + x;
    while (*s && x < COLS) {
        uint8_t ch = (uint8_t)*s++;
        if (ch >= 'a' && ch <= 'z') ch -= 32;
        if (ch < 0x20 || ch > 0x5F) ch = 0x20;
        SCREEN_RAM[at] = ch;
        COLOR_RAM[at] = color;
        ++at; ++x;
    }
}

static uint8_t text_len(const char *s) {
    uint8_t n = 0;
    while (s[n]) ++n;
    return n;
}

static void print_centered(uint8_t y, const char *s, uint8_t color) {
    uint8_t n = text_len(s);
    print(n < COLS ? (uint8_t)((COLS - n) >> 1) : 0, y, s, color);
}

static void print_number(uint8_t x, uint8_t y, uint16_t v, uint8_t digits, uint8_t color) {
    char buf[6];
    uint8_t i = digits;
    buf[digits] = 0;
    while (i) { buf[--i] = (char)('0' + v % 10); v /= 10; }
    print(x, y, buf, color);
}

/* Text at twice the size, made of 16 characters that each light some of their four quarters. */
static void print_big(uint8_t y, const char *s, uint8_t color) {
    uint8_t n = text_len(s), x, r, c;
    if (n > 10) { print_centered(y + 1, s, color); return; }
    x = (uint8_t)((COLS - (n << 2)) >> 1);
    for (; *s; ++s, x += 4) {
        uint8_t ch = (uint8_t)*s;
        const uint8_t *glyph;
        if (ch >= 'a' && ch <= 'z') ch -= 32;
        if (ch < 0x20 || ch > 0x5F) ch = 0x20;
        glyph = &C64_CHARSET[(uint16_t)ch << 3];
        for (r = 0; r < 4; ++r) {
            uint8_t top = glyph[r << 1], low = glyph[(r << 1) + 1];
            uint16_t at = screen_row[y + r] + x;
            for (c = 0; c < 4; ++c, ++at) {
                SCREEN_RAM[at] = (uint8_t)(0xF0 | ((top >> 4) & 0x0C) | (low >> 6));
                COLOR_RAM[at] = color;
                top <<= 2; low <<= 2;
            }
        }
    }
}

static void fill_row(uint8_t y, uint8_t ch) {
    uint8_t x;
    for (x = 0; x < COLS; ++x) put_char(x, y, ch);
}

/* ---------- Sprites ---------- */

static uint8_t is_mover(uint8_t d) { return C64_ACTOR_MOVES[d]; }

/* Share out the eight sprites: one per mover, then second colors, then dark outlines. */
static void assign_sprites(void) {
    uint8_t layer, i, k;
    spr_used = 0;
    mover_count = 0;
    for (i = 0; i < entity_count; ++i) if (is_mover(entities[i].def)) movers[mover_count++] = i;
    for (layer = 0; layer < 3; ++layer) {
        for (i = 0; i < entity_count && spr_used < 8; ++i) {
            uint8_t d = entities[i].def;
            if (!is_mover(d) || layer >= C64_ACTOR_LAYERS[d]) continue;
            spr_entity[spr_used] = i;
            spr_layer[spr_used] = (uint8_t)(layer + 1);
            ++spr_used;
        }
    }
    for (k = 0; k < spr_used; ++k) {
        uint8_t d = entities[spr_entity[k]].def, alone = 1;
        /* A mover that only got one sprite shows its whole outline in that color. */
        for (i = 0; i < spr_used; ++i) if (i != k && spr_entity[i] == spr_entity[k]) alone = 0;
        layer = alone ? 0 : spr_layer[k];
        spr_color[k] = C64_ACTOR_COLORS[d][layer];
        for (i = 0; i < 4; ++i) spr_frames[k][i] = C64_SHAPES[C64_ACTOR_FRAMES[d][i]][layer];
        spr_who[k] = &entities[spr_entity[k]];
        spr_hero[k] = IS_PLAYER(d);
        spr_dx[k] = ((int16_t)off_x << 3) + 24 - C64_ACTOR_DX[d];
        spr_dy[k] = ((int16_t)off_y << 3) + 50 - C64_ACTOR_DY[d];
    }
}

/* Work out where each sprite goes. An enemy moves every other step, so unless `all` is set
 * only the half that just moved is looked at. */
static void place_sprites(uint8_t all) {
    uint8_t k, bit = 1, on = spr_on, msb = spr_msb, phase = anim_tick & 3;
    int16_t scroll_x = (int16_t)cam_x << 3, scroll_y = (int16_t)cam_y << 3;
    for (k = 0; k < spr_used; ++k, bit <<= 1) {
        const Entity *e = spr_who[k];
        int16_t x, y;
        if (!all && !spr_hero[k] && !((enemy_tick + spr_entity[k]) & 1)) continue;
        on &= (uint8_t)~bit;
        if (!e->active) continue;
        if (spr_hero[k] && (invuln & 4)) continue; /* the hero blinks after a hit */
        x = e->x + spr_dx[k] - scroll_x;
        y = e->y + spr_dy[k] - scroll_y;
        if (x < 0 || x > 343 || y < 30 || y > 249) continue;
        spr_pos[k << 1] = (uint8_t)x;
        spr_pos[(k << 1) + 1] = (uint8_t)y;
        if (x > 255) msb |= bit; else msb &= (uint8_t)~bit;
        spr_shape[k] = spr_frames[k][spr_hero[k] && hero_rests ? 0 : phase];
        on |= bit;
    }
    spr_on = on;
    spr_msb = msb;
}

static void flush_sprites(void) {
    uint8_t i;
    for (i = 0; i < 16; ++i) VIC_SPR_POS[i] = spr_pos[i];
    for (i = 0; i < 8; ++i) { SPR_POINTERS[i] = spr_shape[i]; VIC_SPR_COL[i] = spr_color[i]; }
    VIC_SPR_MSB = spr_msb;
    VIC_SPR_ON = spr_on;
}

/* ---------- Rooms ---------- */

static uint8_t tile_at(int16_t tx, int16_t ty) {
    return room_tiles[row_start[(uint8_t)ty] + (uint8_t)tx];
}

static uint8_t tile_flags_at(int16_t px, int16_t py) {
    uint8_t tx, ty;
    if (px < 0 || py < 0) return COLL_SOLID;
    tx = (uint8_t)((uint16_t)px >> 3);
    ty = (uint8_t)((uint16_t)py >> 3);
    if (tx >= room_w || ty >= room_h) return COLL_SOLID;
    return RETRO_TILE_FLAGS[room_tiles[row_start[ty] + tx]];
}

/* Draw a still actor's characters, or put the room back where it was. */
static void draw_still(Entity *e, uint8_t show) {
    uint8_t d = e->def, n = C64_ACTOR_BIG[d] ? 2 : 1, r, c;
    uint8_t ch = (uint8_t)(C64_ACTOR_FRAMES[d][anim_tick & C64_ACTOR_ANIM_MASK[d]]);
    uint8_t tx = (uint8_t)(e->x >> 3), ty = (uint8_t)(e->y >> 3);
    for (r = 0; r < n; ++r) {
        for (c = 0; c < n; ++c, ++ch) {
            uint8_t x = tx + c, y = ty + r;
            if (x < cam_x || y < cam_y || x >= room_w || y >= room_h) continue;
            x = x - cam_x + off_x;
            y = y - cam_y + off_y;
            if (x < COLS && y < 25) put_char(x, y, show ? ch : tile_at(tx + c, ty + r));
        }
    }
    e->shown = show ? (uint8_t)(anim_tick + 1) : 0;
}

/* Draw at most `budget` still actors that changed. Returns 1 if some are left for the next frame,
 * because a room full of spinning coins is too much for one. */
static uint8_t draw_stills(uint8_t budget) {
    uint8_t i;
    Entity *e = entities;
    for (i = 0; i < entity_count; ++i, ++e) {
        uint8_t show = e->active;
        if (is_mover(e->def)) continue;
        if (show ? (e->shown && (!C64_ACTOR_ANIM_MASK[e->def] || e->shown == (uint8_t)(anim_tick + 1))) : !e->shown) continue;
        if (budget == 0) return 1;
        --budget;
        draw_still(e, show);
    }
    return 0;
}

static void draw_room(void) {
    uint8_t x, y, w, h;
    w = room_w < COLS ? room_w : COLS;
    h = room_h < ROWS ? room_h : ROWS;
    for (y = 0; y < h; ++y) {
        const uint8_t *src = &room_tiles[row_start[y + cam_y] + cam_x];
        uint16_t at = screen_row[y + off_y] + off_x;
        for (x = 0; x < w; ++x, ++at) {
            uint8_t t = src[x];
            SCREEN_RAM[at] = t;
            COLOR_RAM[at] = C64_CHAR_COLOR[t];
        }
    }
    for (x = 0; x < entity_count; ++x) entities[x].shown = 0;
    draw_stills(255);
}

/* Follow the hero through rooms bigger than the screen, one tile at a time. */
static uint8_t center_camera(int16_t px, int16_t py) {
    int16_t cx = 0, cy = 0;
    if (room_w > COLS) {
        cx = (px >> 3) - COLS / 2;
        if (cx < 0) cx = 0;
        if (cx > room_w - COLS) cx = room_w - COLS;
    }
    if (room_h > ROWS) {
        cy = (py >> 3) - ROWS / 2;
        if (cy < 0) cy = 0;
        if (cy > room_h - ROWS) cy = room_h - ROWS;
    }
    if (cx == cam_x && cy == cam_y) return 0;
    cam_x = (uint8_t)cx;
    cam_y = (uint8_t)cy;
    return 1;
}

static void draw_hud(void) {
    print(4, 0, "HP:", 7);
    print_number(7, 0, player_hp, 1, 1);
    print(28, 0, "SC:", 7);
    print_number(31, 0, score, 5, 1);
    hud_score = score;
    hud_hp = player_hp;
}

/*@GAME_RULES@*/

static void load_room(uint8_t id) {
    const uint8_t *src = RETRO_ROOM_MAPS[id];
    const RetroSpawn *sp = RETRO_ROOM_SPAWNS[id];
    uint16_t at = 0;
    uint8_t i;
    mode = MODE_PLAY;
    current_room = id;
    room_w = RETRO_ROOM_W[id];
    room_h = RETRO_ROOM_H[id];
    for (i = 0; i < room_h; ++i) { row_start[i] = at; at += room_w; }
    at = 0;
    for (;;) {
        uint8_t run = *src++, t;
        if (!run) break;
        t = *src++;
        do { room_tiles[at++] = t; } while (--run);
    }
    off_x = room_w < COLS ? (uint8_t)((COLS - room_w) >> 1) : 0;
    off_y = room_h < ROWS ? (uint8_t)(1 + ((ROWS - room_h) >> 1)) : 1;
    cam_x = cam_y = 0;
    for (i = 0; i < MAX_ENTITIES; ++i) entities[i].active = 0;
    entity_count = RETRO_ROOM_SPAWN_COUNTS[id];
    for (i = 0; i < entity_count; ++i) {
        Entity *e = &entities[i];
        uint8_t d = sp[i].actor_def;
        e->active = 1;
        e->def = d;
        e->x = (int16_t)sp[i].tx << 3;
        e->y = e->base_y = (int16_t)sp[i].ty << 3;
        e->vx = e->vy = IS_ENEMY(d) ? 1 : 0;
        e->grounded = 0;
        if (IS_PLAYER(d)) {
            spawn_x = e->x;
            spawn_y = e->y;
            if (player_hp == 0) player_hp = RETRO_ACTOR_DEFS[d].hp;
            center_camera(e->x, e->y);
        }
    }
    clear_screen();
    draw_hud();
    draw_room();
    assign_sprites();
    place_sprites(1);
    select_music(RETRO_ROOM_MUSIC[id]);
}

static void hero_on_ground(void) {
    /* One hero stands on the title's ground row, with the same sprites as in the game. */
    entity_count = 1;
    entities[0].active = 1;
    entities[0].def = C64_HERO;
    entities[0].x = 156;
    entities[0].y = 21 * 8;
    off_x = off_y = cam_x = cam_y = 0;
    off_y = 1;
    invuln = 0;
    assign_sprites();
    place_sprites(1);
}

static void load_screen(uint8_t which, const char *title, const char *subtitle, int8_t music) {
    hero_rests = 0;
    mode = which;
    clear_screen();
    fill_row(2, C64_GROUND_CHAR);
    fill_row(23, C64_GROUND_CHAR);
    print_big(6, title, 7);
    print_centered(12, subtitle, 3);
    print_centered(16, "PRESS FIRE", 1);
    if (which == MODE_TITLE) {
        print_centered(18, "JOYSTICK IN PORT 2", 4);
    } else {
        print(16, 14, "SC:", 7);
        print_number(19, 14, score, 5, 1);
    }
    hero_on_ground();
    select_music(music);
}

static void load_title(void) {
    load_screen(MODE_TITLE, RETRO_MENU_TITLE, RETRO_MENU_SUBTITLE, RETRO_TITLE_MUSIC);
}

static void start_game(void) {
    score = 0;
    player_hp = 0; /* load_room fills it from the hero's hp */
    invuln = 0;
    level_req = 0;
    load_room(RETRO_START_ROOM);
}

static void step_topdown(Entity *e, const RetroActorDef *def, uint8_t joy) {
    int16_t nx = e->x, ny = e->y;
    uint8_t bw = def->hitbox_w, bh = def->hitbox_h, spd = def->speed ? def->speed : 1;
    if (joy & JOY_LEFT) nx -= spd;
    if (joy & JOY_RIGHT) nx += spd;
    if (nx != e->x && !((tile_flags_at(nx + 1, ny + 1) | tile_flags_at(nx + bw - 2, ny + 1) |
                         tile_flags_at(nx + 1, ny + bh - 2) | tile_flags_at(nx + bw - 2, ny + bh - 2)) & COLL_SOLID)) e->x = nx;
    nx = e->x;
    if (joy & JOY_UP) ny -= spd;
    if (joy & JOY_DOWN) ny += spd;
    if (ny != e->y && !((tile_flags_at(nx + 1, ny + 1) | tile_flags_at(nx + bw - 2, ny + 1) |
                         tile_flags_at(nx + 1, ny + bh - 2) | tile_flags_at(nx + bw - 2, ny + bh - 2)) & COLL_SOLID)) e->y = ny;
}

static void step_play(uint8_t joy, uint8_t pressed) {
    uint8_t i, m;
    if (invuln) --invuln;
    for (m = 0; m < mover_count; ++m) {
        Entity *e;
        uint8_t d;
        const RetroActorDef *def;
        i = movers[m];
        e = &entities[i];
        if (!e->active) continue;
        d = e->def;
        def = &RETRO_ACTOR_DEFS[d];
        if (!IS_PLAYER(d)) {
            /* Enemies move every other step. Half of them on each keeps the load even. */
            if ((enemy_tick + i) & 1) continue;
            enemy_tick += i;
            step_enemy(e, def);
            enemy_tick -= i;
            continue;
        }
        if (def->behavior == BEHAV_PLATFORMER_PLAYER) {
            if ((pressed & JOY_FIRE) && e->grounded && C64_JUMP_SFX >= 0) c64_sfx((uint8_t)C64_JUMP_SFX);
            step_platformer(e, def, joy & JOY_LEFT, joy & JOY_RIGHT, pressed & JOY_FIRE);
        } else {
            step_topdown(e, def, joy);
        }
        if (center_camera(e->x, e->y)) { draw_room(); scrolled = 1; }
        redraw |= apply_rules(i);
    }
    ++enemy_tick;
    hero_rests = !(joy & 0x0F);
}

/* Room changes wait until every step of this frame has run. Returns 1 if the screen changed. */
static uint8_t after_step(void) {
    if (player_hp == 0) {
        load_screen(MODE_GAMEOVER, RETRO_GAMEOVER_TITLE, RETRO_GAMEOVER_SUBTITLE, RETRO_GAMEOVER_MUSIC);
        return 1;
    }
    if (level_req) {
        uint8_t next = level_req == 1 ? (uint8_t)(current_room + 1) : (uint8_t)(level_req - 2);
        level_req = 0;
        if (next < RETRO_ROOM_COUNT) load_room(next);
        else load_screen(MODE_VICTORY, RETRO_VICTORY_TITLE, RETRO_VICTORY_SUBTITLE, RETRO_VICTORY_MUSIC);
        return 1;
    }
    return 0;
}

static void video_init(void) {
    uint16_t i, at = 0;
    uint8_t r;
    VIC_CTRL1 = 0x0B; /* blank while loading */
    VIC_SPR_ON = 0;
    /* A PAL picture goes past raster line 263, an NTSC one never does. */
    while (!(VIC_CTRL1 & 0x80)) {}
    while (VIC_CTRL1 & 0x80) if (VIC_RASTER > 20) is_pal = 1;
    for (r = 0; r < 25; ++r) { screen_row[r] = at; at += COLS; }
    for (i = 0; i < 2048; ++i) CHARSET_RAM[i] = C64_CHARSET[i];
    for (i = 0; i < C64_SHAPE_COUNT; ++i) {
        uint8_t b = C64_SHAPE_BLOCK[i];
        volatile uint8_t *dst = (volatile uint8_t *)(0xC000 + ((uint16_t)b << 6));
        const uint8_t *src = C64_SHAPE_DATA[i];
        for (r = 0; r < 63; ++r) dst[r] = src[r];
    }
    POKE(0xDD02) |= 0x03;
    CIA2_PRA &= 0xFC;  /* VIC bank 3 */
    VIC_MEMORY = 0xC8; /* screen +$3000, charset +$2000 */
    VIC_CTRL2 = 0x18;  /* multicolor characters, 40 columns */
    VIC_BORDER = C64_BORDER;
    VIC_BG = 0;
    VIC_MULTI_1 = C64_SHARED_1;
    VIC_MULTI_2 = C64_SHARED_2;
    POKE(0xD01B) = 0;  /* sprites in front, single color, normal size */
    POKE(0xD01C) = 0;
    POKE(0xD017) = 0;
    POKE(0xD01D) = 0;
}

int main(void) {
    uint8_t pal_tick = 0;
    __asm__ volatile("sei");
    video_init();
    sid_init();
    if (RETRO_START_IS_MENU) load_title();
    else start_game();
    VIC_CTRL1 = 0x1B;

    for (;;) {
        uint8_t joy, pressed;
        /* Line 251 is just below the picture, so nothing tears. */
        while (VIC_RASTER >= 251) {}
        while (VIC_RASTER < 251) {}
        flush_sprites();
        CIA1_PRA = 0xFF;
        joy = (uint8_t)(~CIA1_PRA) & 0x1F;
        pressed = joy & (uint8_t)~prev_joy;
        prev_joy = joy;
        sound_tick();
        /* Music is written for 60 frames a second, so 50 Hz machines play six ticks in five.
         * The game itself moves one step per frame on both, which keeps movement smooth. */
        if (is_pal && ++pal_tick == 5) { pal_tick = 0; sound_tick(); }
        if ((++frame & 7) == 0) { ++anim_tick; redraw = 1; }
        if (mode == MODE_PLAY) {
            step_play(joy, pressed);
            if (after_step()) continue;
        } else if (pressed & JOY_FIRE) {
            if (mode == MODE_TITLE) start_game(); else load_title();
        }
        if (mode == MODE_PLAY) {
            /* One or the other, so that collecting a coin does not cost a frame. */
            if (score != hud_score || player_hp != hud_hp) draw_hud();
            else if (redraw) redraw = draw_stills(2);
        }
        place_sprites(scrolled);
        scrolled = 0;
    }
}
