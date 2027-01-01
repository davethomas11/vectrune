/* Vectrune Retro — Atari 2600 / VCS single-screen platformer runtime.
 *
 * The 2600 has no framebuffer: kernel() below feeds the TIA scanline by scanline while
 * the beam draws. A room is 20x10 tiles (8 color clocks x 16 scanlines each) built from
 * the playfield. Player 0 is the hero. Player 1 is repositioned once per tile row, so
 * every row can show one object (or one run of 1, 2, or 4 hazards).
 *
 * Vertical positions are in double scanlines, which makes a tile 8 units tall and lets
 * this runtime share speeds, gravity, and jump heights with the other consoles.
 */
#include <stdint.h>
#include <atari2600.h>

#define TIA_VSYNC  TIA.vsync
#define TIA_VBLANK TIA.vblank
#define TIA_WSYNC  TIA.wsync

#define ROWS 10
#define FLOOR_Y 64

#define NOINLINE __attribute__((noinline))

/* What happens when the hero touches or stomps an object. */
typedef struct { uint8_t score_lo, score_hi, sfx, flags, warp; } Rule;
#define RULE_DESTROY 1
#define RULE_RESPAWN 2
#define RULE_BOUNCE  4
#define RULE_DAMAGE  8
#define RULE_HEAL    16
#define RULE_SFX     32
#define RULE_ACTIVE  128
#define WARP_NEXT    255
#define GONE         255

#include "game_data.h"

/* Read by the kernel. */
uint8_t k_posb[ROWS + 1]; /* per row: high nibble = fine motion, low nibble = coarse delay */
uint8_t k_p1lo[ROWS];     /* per row: low byte of the object's sprite pointer */
uint8_t k_hud1[5], k_hud2[5];
const uint8_t *k_p0;
const uint8_t *k_p1;
uint8_t k_row, k_romx, k_y, k_next, k_pos0, k_hudmask;

static uint8_t obj_x[ROWS];
static uint8_t dirs;
static uint8_t hero_x, hero_y, spawn_y, moving, flip;
static int8_t hero_vy;
static uint8_t grounded, grav, hp, prev_fire, invuln, warp;
static uint8_t score_lo, score_hi, room, base, tick;
static uint8_t mus_i, mus_wait, mus_loop, sfx_t, sfx_v;



void kernel(void);

/* Cycle counts matter: each comment gives the cycle on which that store lands. */
__asm__(
    ".section .text.kernel,\"ax\",@progbits\n"
    ".p2align 8\n"
    ".globl kernel\n"
    "kernel:\n"
    "  sta 2\n"
    "  lda #0\n"
    "  sta 1\n" /* VBLANK off */
    /* --- HUD: hearts on the left, four score digits on the right (5 rows x 3 lines) --- */
    "  ldx #4\n"
    ".Lhud_row:\n"
    "  ldy #3\n"
    ".Lhud_line:\n"
    "  sta 2\n"
    "  lda RETRO_HEART,x\n"
    "  and mos8(k_hudmask)\n"
    "  sta 27\n" /* GRP0 */
    "  lda #0\n"
    "  sta 14\n"
    "  sta 15\n"
    "  nop\n  nop\n  nop\n  nop\n  nop\n  nop\n  nop\n  nop\n"
    "  lda mos8(k_hud1),x\n"
    "  sta 14\n" /* right PF1, 42 */
    "  lda mos8(k_hud2),x\n"
    "  nop\n  nop\n"
    "  sta 15\n" /* right PF2, 53 */
    "  dey\n"
    "  bne .Lhud_line\n"
    "  dex\n"
    "  bpl .Lhud_row\n"
    "  sta 2\n"
    "  lda #0\n"
    "  sta 27\n  sta 14\n  sta 15\n"
    "  sta 4\n" /* NUSIZ0: single hero */
    "  sta 43\n" /* HMCLR */
    "  lda mos8(k_color0)\n"
    "  sta 6\n"
    "  ldx #10\n"
    ".Lpad:\n"
    "  sta 2\n"
    "  dex\n"
    "  bne .Lpad\n"
    /* --- position the hero, then row 0's object --- */
    /* Both delays are loaded up front: at the right edge the strobe lands on cycle 71. */
    "  lda mos8(k_posb)\n"
    "  sta 33\n" /* HMP1 */
    "  and #15\n"
    "  tay\n"
    "  lda mos8(k_pos0)\n"
    "  sta 32\n" /* HMP0 */
    "  and #15\n"
    "  tax\n"
    "  sta 2\n"
    "  lda #0\n  sta 13\n  sta 14\n  sta 15\n  sta 28\n"
    ".Lcoarse0:\n"
    "  dex\n"
    "  bne .Lcoarse0\n"
    "  sta 16\n" /* RESP0 */
    "  sta 2\n"
    "  lda #0\n  sta 13\n  sta 14\n  sta 15\n  sta 28\n"
    ".Lcoarse1:\n"
    "  dey\n"
    "  bne .Lcoarse1\n"
    "  sta 17\n" /* RESP1 */
    "  sta 2\n"
    "  sta 42\n" /* HMOVE */
    "  lda #0\n"
    "  ldx #10\n"
    ".Lsettle:\n" /* motion registers must hold still for 24 cycles after HMOVE */
    "  dex\n"
    "  bne .Lsettle\n"
    "  sta 32\n  sta 33\n"
    "  jmp .Lrow\n"
    /* --- between rows: a blank line that strobes the next object, then falls into .Lrow --- */
    ".Lnext:\n"
    "  sty mos8(k_y)\n"
    "  ldy mos8(k_next)\n"
    "  sta 2\n"
    "  lda #0\n  sta 13\n  sta 14\n  sta 15\n  sta 28\n" /* 14 */
    ".Lcoarse2:\n"
    "  dey\n"
    "  bne .Lcoarse2\n"
    "  sta 17\n" /* RESP1 */
    /* --- row setup: latch motion, load this row's object, prepare the next one --- */
    ".Lrow:\n"
    "  sta 2\n"
    "  sta 42\n"                 /* 3 */
    "  ldy mos8(k_y)\n"
    "  lda (mos8(k_p0)),y\n"
    "  sta 27\n"                 /* 14 */
    "  iny\n"
    "  ldx mos8(k_row)\n"
    "  lda mos8(k_p1lo),x\n"
    "  sta mos8(k_p1)\n"         /* 26 */
    "  lda mos8(k_posb+1),x\n"
    "  sta 33\n"                 /* 33 */
    "  and #15\n"
    "  sta mos8(k_next)\n"
    "  inc mos8(k_row)\n"
    "  ldx mos8(k_romx)\n"
    "  inc mos8(k_romx)\n"       /* 51 */
    "  lda RETRO_OBJ_COLOR,x\n"
    "  sta 7\n"
    "  lda RETRO_PF_COLOR,x\n"
    "  sta 8\n"
    "  lda RETRO_OBJ_SIZE,x\n"
    "  sta 5\n"                  /* 72 */
    /* --- seven double scanlines of playfield + hero + object --- */
    ".Lline:\n"
    "  sta 2\n"
    "  lda (mos8(k_p0)),y\n"
    "  sta 27\n"                 /* 8 */
    "  lda RETRO_PF0L,x\n  sta 13\n" /* 15 */
    "  lda RETRO_PF1L,x\n  sta 14\n" /* 22 */
    "  lda RETRO_PF2L,x\n  sta 15\n" /* 29 */
    "  lda RETRO_PF0R,x\n  sta 13\n" /* 36 */
    "  lda RETRO_PF1R,x\n  sta 14\n" /* 43 */
    "  lda RETRO_PF2R,x\n  sta 15\n" /* 50 */
    "  sta 2\n"
    "  lda (mos8(k_p1)),y\n"
    "  sta 28\n"
    "  lda RETRO_PF0L,x\n  sta 13\n"
    "  lda RETRO_PF1L,x\n  sta 14\n"
    "  lda RETRO_PF2L,x\n  sta 15\n"
    "  lda RETRO_PF0R,x\n  sta 13\n"
    "  lda RETRO_PF1R,x\n  sta 14\n"
    "  lda RETRO_PF2R,x\n  sta 15\n"
    "  iny\n"
    "  tya\n"
    "  and #7\n"
    "  beq .Lrow_end\n"
    "  jmp .Lline\n"
    ".Lrow_end:\n"
    "  cpy #80\n"
    "  beq .Ldone\n"
    "  jmp .Lnext\n"
    ".Ldone:\n"
    "  sta 2\n"
    "  lda #0\n"
    "  sta 13\n  sta 14\n  sta 15\n  sta 27\n  sta 28\n"
    "  lda #2\n"
    "  sta 1\n"
    "  rts\n"
    ".text\n");

uint8_t k_color0;

/* Encode an x position (0-152) for the coarse loop + HMOVE. */
static NOINLINE uint8_t encode_x(uint8_t x) {
    uint8_t n = 1;
    if (x < 8) return (uint8_t)((uint8_t)((3 - x) << 4) | 1); /* strobes in HBLANK land on 3 */
    x -= 8;
    for (;;) {
        ++n;
        if (x < 15) break;
        x -= 15;
        __asm__ volatile("" : "+r"(x)); /* keep the loop: a real divide costs 90 bytes */
    }
    /* x is now 0-14, 7 meaning "no fine motion" */
    return (uint8_t)((uint8_t)((7 - x) << 4) | n);
}

static void add_score(uint8_t hi, uint8_t lo) {
    __asm__ volatile(
        "sed\n"
        "clc\n"
        "lda mos8(%[slo])\n adc %[lo]\n sta mos8(%[slo])\n"
        "lda mos8(%[shi])\n adc %[hi]\n sta mos8(%[shi])\n"
        "cld\n"
        :
        : [slo] "i"(&score_lo), [shi] "i"(&score_hi), [lo] "r"(lo), [hi] "r"(hi)
        : "a", "c", "v", "memory");
}

static NOINLINE void sfx(uint8_t id) {
    TIA.audc1 = RETRO_SFX_C[id];
    TIA.audf1 = RETRO_SFX_F[id];
    sfx_t = RETRO_SFX_T[id];
    sfx_v = 10;
}

static void play_music(uint8_t start) {
    mus_i = start;
    mus_loop = start;
    mus_wait = 0;
}

static void music_step(void) {
    if (sfx_t) {
        --sfx_t;
        if (sfx_v > 2 && (tick & 1)) --sfx_v;
        TIA.audv1 = sfx_t ? sfx_v : 0;
    }
    if (mus_wait) {
        --mus_wait;
        if (mus_wait == 1) TIA.audv0 = 0; /* re-articulate repeated notes */
        if (mus_wait) return;
    }
    {
        uint8_t n = RETRO_MUSIC[mus_i], d = RETRO_MUSIC[(uint8_t)(mus_i + 1)];
        if (!d) { /* end marker: byte 0 says whether the track loops */
            if (!n) { TIA.audv0 = 0; return; }
            mus_i = mus_loop;
            n = RETRO_MUSIC[mus_i];
            d = RETRO_MUSIC[(uint8_t)(mus_i + 1)];
        }
        mus_i += 2;
        mus_wait = d;
        if (n & 0x40) {
            TIA.audc0 = (n & 0x20) ? 4 : 12;
            TIA.audf0 = n & 0x1F;
            TIA.audv0 = 6;
        } else {
            TIA.audv0 = 0;
        }
    }
}

static NOINLINE void respawn(void) {
    hero_x = RETRO_SPAWN_X[room];
    hero_y = spawn_y;
    hero_vy = 0;
    grounded = 0;
    flip = 0;
}

static NOINLINE void start_room(uint8_t id) {
    uint8_t i;
    room = id;
    base = RETRO_BASE[id];
    dirs = 0;
    spawn_y = RETRO_SPAWN_Y[id];
    for (i = 0; i < ROWS; ++i) {
        obj_x[i] = (id < RETRO_LEVELS) ? RETRO_OBJ_LO[(uint8_t)(base + i)] : GONE;
        k_p1lo[i] = RETRO_BLANK_LO - (uint8_t)(i << 3);
        k_posb[i] = 1; /* a zero delay would spin the kernel for 17 extra lines */
    }
    k_posb[ROWS] = 1;
    play_music(RETRO_ROOM_MUSIC[id]);
    respawn();
    invuln = 0;
}

/* 1 = solid, 2 = one-way. The screen edges are solid, the sky is open. */
static NOINLINE uint8_t tile_at(uint8_t x, uint8_t y) {
    uint8_t r = y >> 3, i;
    if (x >= 160) return 1;
    if (r >= ROWS) return 0;
    r += base;
    i = r + RETRO_COLUMN[x >> 6];
    if (!(RETRO_SOLID[i] & RETRO_BIT[(x >> 3) & 7])) return 0;
    return (RETRO_SOLID[(uint8_t)(r + RETRO_COLUMN[2])] & 0x80) ? 2 : 1;
}

static NOINLINE void hurt(void) {
    if (invuln) return;
    invuln = RETRO_INVULN;
    if (!--hp) warp = RETRO_SCREEN_GAMEOVER + 1;
}

static void step_hero(uint8_t pad, uint8_t fire) {
    uint8_t nx = hero_x, ny;
    moving = 0;
    if (!(pad & 0x40)) { if (nx >= RETRO_SPEED) nx -= RETRO_SPEED; flip = 8; moving = 1; }
    if (!(pad & 0x80)) { if (nx <= 152 - RETRO_SPEED) nx += RETRO_SPEED; flip = 0; moving = 1; }
    if (nx != hero_x) {
        uint8_t edge = (uint8_t)((nx > hero_x) ? nx + 6 : nx + 1);
        if (!((tile_at(edge, hero_y + 1) | tile_at(edge, hero_y + 6)) & 1)) hero_x = nx;
    }
    if (fire && !prev_fire && grounded) { hero_vy = -RETRO_JUMP; sfx(RETRO_JUMP_SFX); }
    if (++grav >= RETRO_GRAVITY_INTERVAL) {
        grav = 0;
        if (hero_vy < RETRO_MAX_FALL) hero_vy += RETRO_GRAVITY;
    }
    grounded = 0;
    if (hero_vy >= 0) {
        uint8_t hit, top;
        ny = hero_y + (uint8_t)hero_vy;
        hit = tile_at(hero_x + 1, ny + 8) | tile_at(hero_x + 6, ny + 8);
        top = (uint8_t)(ny + 8) & 0xF8;
        if ((hit & 1) || ((hit & 2) && (uint8_t)(hero_y + 8) <= top)) {
            ny = top - 8;
            hero_vy = 0;
            grounded = 1;
        }
        if (ny > 72) { ny = 72; hurt(); respawn(); return; }
    } else {
        uint8_t up = (uint8_t)(-hero_vy);
        ny = (hero_y > up) ? (uint8_t)(hero_y - up) : 0;
        if ((tile_at(hero_x + 1, ny) | tile_at(hero_x + 6, ny)) & 1) { ny = hero_y; hero_vy = 0; }
    }
    hero_y = ny;
}

static NOINLINE void touch_row(uint8_t r) {
    uint8_t rx = base + r, ox, f;
    const Rule *rule;
    if (r >= ROWS) return;
    ox = obj_x[r];
    if (ox == GONE || (uint8_t)(hero_x + 6) < ox || hero_x > (uint8_t)(ox + RETRO_SIZE_W[RETRO_OBJ_SIZE[rx] & 3])) return;
    rule = (const Rule *)RETRO_RULES + RETRO_OBJ_KIND[rx];
    if (hero_vy > 0 && (uint8_t)(hero_y + 5) < (uint8_t)((r << 3) + 4) &&
        (rule[RETRO_KINDS].flags & RULE_ACTIVE)) rule += RETRO_KINDS;
    f = rule->flags;
    if (f & RULE_DAMAGE) {
        if (invuln) return;
        hurt();
    }
    if (f & RULE_SFX) sfx(rule->sfx);
    add_score(rule->score_hi, rule->score_lo);
    if (f & RULE_HEAL) { if (hp < 3) ++hp; }
    if (f & RULE_DESTROY) obj_x[r] = GONE;
    if (f & RULE_BOUNCE) hero_vy = -RETRO_JUMP;
    if (f & RULE_RESPAWN) respawn();
    /* The victory screen directly follows the last level. */
    if (rule->warp) warp = (rule->warp == WARP_NEXT) ? room + 2 : rule->warp;
}

/* Move patrols and refresh the kernel's per-row object tables. Even rows update on even
 * ticks and odd rows on odd ticks, which halves the work to fit in overscan. */
static void step_objects(void) {
    uint8_t r = tick & 1, rx = base + r, x, off = r << 3, frame = (tick & 8) ? 8 : 0;
    for (; r < ROWS; r += 2, rx += 2, off += 16) {
        uint8_t lo = RETRO_BLANK_LO, pos = 1;
        x = obj_x[r];
        if (x != GONE) {
            uint8_t b = RETRO_BIT[r & 7];
            if (RETRO_OBJ_LO[rx] != RETRO_OBJ_HI[rx]) {
                if (dirs & b) { if (--x == RETRO_OBJ_LO[rx]) dirs ^= b; }
                else { if (++x == RETRO_OBJ_HI[rx]) dirs ^= b; }
                obj_x[r] = x;
            }
            lo = RETRO_KIND_LO[RETRO_OBJ_KIND[rx]] + frame;
            pos = encode_x(x);
        }
        k_p1lo[r] = lo - off;
        k_posb[r] = pos;
    }
}

static void draw_score(void) {
    uint8_t j = 5;
    const uint8_t *a = RETRO_DIGIT + RETRO_TIMES5[score_hi >> 4], *b = RETRO_DIGIT + RETRO_TIMES5[score_hi & 15];
    const uint8_t *c = RETRO_DIGIT + RETRO_TIMES5[score_lo >> 4], *d = RETRO_DIGIT + RETRO_TIMES5[score_lo & 15];
    do { /* high nibble = digit, low nibble = mirrored digit for PF2 */
        --j;
        k_hud1[j] = (a[j] & 0xF0) | (b[j] >> 4);
        k_hud2[j] = (c[j] & 0x0F) | (uint8_t)(d[j] << 4);
    } while (j);
}

static void wait_timer(void) {
    while ((int8_t)RIOT.intim > 0) {}
    TIA_WSYNC = 0;
}

int main(void) {
    hp = 0;
    start_room(RETRO_SCREEN_TITLE);
    for (;;) {
        uint8_t fire, playing = room < RETRO_LEVELS;

        TIA_VBLANK = 2;
        TIA_VSYNC = 2;
        TIA_WSYNC = 0; TIA_WSYNC = 0; TIA_WSYNC = 0;
        TIA_VSYNC = 0;
        RIOT.tim64t = 45;
        ++tick;

        fire = !(TIA.inpt4 & 0x80);
        if (playing) {
            if (invuln) --invuln;
            step_hero(RIOT.swcha, fire);
            touch_row(hero_y >> 3);
            if (hero_y & 7) touch_row((hero_y >> 3) + 1);
        } else if ((fire && !prev_fire) || !(RIOT.swchb & 1)) {
            score_lo = score_hi = 0;
            hp = RETRO_HP;
            warp = 1;
        }
        prev_fire = fire;

        k_row = 0;
        k_romx = base;
        k_y = 0;
        k_p0 = RETRO_HERO + ((moving && (tick & 8)) ? RETRO_HERO_2 : RETRO_HERO_1) - 1 - hero_y;
        k_p1 = RETRO_SPRITES;
        k_color0 = (invuln & 4) ? RETRO_HURT_COLOR : RETRO_HERO_COLOR;
        k_pos0 = encode_x(hero_x);
        k_hudmask = hp ? 0xFF : 0;
        TIA.refp0 = flip;
        TIA.colup0 = RETRO_HEART_COLOR;
        TIA.colupf = RETRO_SCORE_COLOR;
        TIA.colubk = RETRO_BACK_COLOR;
        TIA.nusiz0 = hp ? RETRO_LIVES[hp] : 0;
        TIA.ctrlpf = 0;
        TIA.hmclr = 0;
        __asm__ volatile(
            "sta 2\n ldy #6\n"
            "1: dey\n bne 1b\n sta 16\n" /* hearts near the left edge */
            : : : "a", "y", "memory");
        wait_timer();

        kernel();

        TIA_WSYNC = 0; /* start the timer on a line so it always expires mid-line */
        RIOT.tim64t = 36;
        if (warp) { /* loading a room takes a whole overscan */
            start_room(warp - 1);
            warp = 0;
        } else {
            music_step();
            step_objects();
            if (tick & 1) draw_score();
        }
        wait_timer();
    }
}
