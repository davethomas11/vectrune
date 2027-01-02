#if RETRO_HAS_RPG
/* ---- Shared RPG engine (src/apps/retro/rpg_core.c). C89, no libc. ----
   The SNES compiler (816-tcc) cannot take `cond ? "text" : table[i].name`: use if/else. */
/* The engine can be split over switched ROM banks. Code after a "@bank" comment goes to that
   bank; the rest, and every table without a bank of its own, must always be mapped. "home"
   holds dialogs and room tables and is mapped whenever common or backend code runs. "fight"
   and "menus" are entered only through rpg_run and rpg_frame, and leave by setting rpg_go. */
#ifndef RPG_FAR
#define RPG_FAR
#define RPG_BANK_HOME()
#define RPG_BANK_FIGHT()
#define RPG_BANK_MENUS()
#endif
/* Where the party state lives; it is always set by code, never by startup. */
#ifndef RPG_SAVE
#define RPG_SAVE
#endif
#define RPG_GO_FIGHT  1
#define RPG_GO_SCREEN 2
#define RPG_GO_OVER   3
#define RPG_GO_LOSE   4
#define RPG_GO_CLOSE  5
#define RPG_GO_DISK   6
#define RPG_GO_SAY    7
#define RPG_GO_BATTLE 8
#define RPG_GO_WIN    9
#define RPG_NONE 255
#define RPG_EXPLORE 0
#define RPG_DIALOG  1
#define RPG_NOTICE  2
#define RPG_BATTLE  3
#define RPG_MENU    4
#define RPG_SHOP    5
#define RPG_DISK    6
#define RPG_SAY     7
#define RPG_ROLL    8
#define RPG_WIPE    9
#define RPG_MAXHP 0
#define RPG_MAXMP 1
#define RPG_ATK   2
#define RPG_DEF   3
#define RPG_SPD   4
#define RPG_SQUAD 4
#define RPG_ATB_FULL 10000
/* Handheld screens (20 columns) get shorter lines, taller messages, and one panel at a time.
   Their panels have a line on top in place of a whole frame, to leave the text more room. */
#if RPG_COLS < 28
#define RPG_NARROW 1
#define RPG_LOG_ROWS 3
#define RPG_PANEL_ROWS 5
#define RPG_IN 0
#define RPG_COMMAND_W 7
#define RPG_LIST_ROWS (RPG_ROWS - RPG_TOP - 9)
#else
#define RPG_NARROW 0
#define RPG_LOG_ROWS 2
#define RPG_PANEL_ROWS 4
#define RPG_IN 1
#if RPG_COLS > 35
#define RPG_COMMAND_W 13
#else
#define RPG_COMMAND_W 10
#endif
#define RPG_LIST_ROWS ((RPG_ROWS - RPG_TOP - 11) / RPG_LIST_STEP)
#endif
/* A tall font spreads lists out where the screen has the rows. */
#if RPG_TALL && RPG_ROWS > 24
#define RPG_LIST_STEP 2
#else
#define RPG_LIST_STEP 1
#endif
/* Characters below 32 are window tiles (see look.rs): nine pieces of a frame from the top left,
   a bar from empty to full, the cursor, and the mark that a list goes on. */
#define RPG_BAR    10
#define RPG_CURSOR 15
#define RPG_MORE   16
#define RPG_BAR_FULL 12
/* Where a talk window goes if the player stands at the bottom. */
#ifndef RPG_BOX_TOP
#define RPG_BOX_TOP (RPG_TOP + 1)
#endif
/* Between windows, on a console where that is not the same as a blank in one. */
#ifndef RPG_DARK
#define RPG_DARK 32
#endif
/* Text in the highlight color, from RPG_INK(1) to RPG_INK(0). */
#ifndef RPG_INK
#define RPG_INK(on)
#endif
/* Window `n` of two now has these rows, for a console whose fill fades from top to bottom. */
#ifndef RPG_SHADE
#define RPG_SHADE(n, row, rows)
#endif
/* Pictures are drawn, animated, and taken down by the backend, always with the home bank mapped. */
#ifndef RPG_PICTURE
#define RPG_PICTURE(n, row)
#define RPG_PICTURE_STEP()
#endif
/* What the pad calls the two action buttons. */
/* One dialog, and what one actor does. A backend may hand out a copy that the next call replaces. */
#ifndef RPG_DIALOG_AT
#define RPG_DIALOG_AT(n) (&RPG_DIALOGS[n])
#define RPG_HOOK_AT(n) (&RPG_HOOKS[n])
#endif
#ifndef RPG_BTN_A
#define RPG_BTN_A "A"
#define RPG_BTN_B "B"
#endif

typedef struct {
    uint8_t on; uint8_t level; uint8_t job; uint8_t sub;
    int16_t hp; int16_t mp; uint16_t xp; uint16_t next_xp;
    uint8_t gear[3]; uint8_t jp[RPG_JOB_N];
} RpgHero;
typedef struct {
    RpgHero hero[RPG_PARTY_N];
    uint8_t qty[RPG_ITEM_N + 1];
    uint8_t job_on[RPG_JOB_N];
    uint8_t flags[RPG_FLAG_BYTES];
    uint16_t gold;
    uint8_t plus; /* in a new game+, the level the first hero started it with */
} RpgState;
/* What goes before the party state in a battery save. */
typedef struct { uint16_t id; uint16_t sum; int16_t x; int16_t y; uint16_t room; } RpgSaveHead;
typedef struct { uint8_t who; uint8_t haste; uint8_t flash; uint8_t bar; int16_t atb; int16_t st[5]; } RpgAlly;
typedef struct { uint8_t def; uint8_t slow; uint8_t flash; uint8_t guarded; uint8_t hits; int16_t atb; int16_t hp; } RpgFoe;

#if RPG_TALL
#define RPG_BIG(on) rpg_big = (on)
#define RPG_LINE_H (uint8_t)(1 + rpg_big)
#else
#define rpg_put(col, row, t) RPG_PRINT(col, row, t)
#define RPG_BIG(on)
#define RPG_LINE_H 1
#endif
RPG_SAVE static RpgState rpg;
/* The last safe point: a wipe-out restarts there instead of losing the adventure. Its room is
   RPG_NONE once the game is finished, and the title offers a new game+ in place of LOAD. */
RPG_SAVE static RpgState rpg_ck;
RPG_SAVE static RpgSaveHead rpg_sv;
static uint8_t rpg_ck_on = 0, rpg_ck_room = 0;
static int16_t rpg_ck_x = -1, rpg_ck_y = -1;
static int16_t rpg_in_x = -1, rpg_in_y = -1;

static uint8_t rpg_mode = RPG_EXPLORE;
static uint16_t rpg_rng = 0xACE1;
static char rpg_buf[120];
static uint8_t rpg_len = 0;
static uint16_t rpg_danger = 0, rpg_danger_max = 21000;
static uint8_t rpg_warp_latch = 0;
static uint8_t rpg_go = 0, rpg_player = 0;
static int16_t rpg_go_id = 0;

static int16_t rpg_dlg = -1, rpg_then = -1;
static uint8_t rpg_dlg_line = 0, rpg_after = 0;
static uint8_t rpg_box_row = 0;
/* The cut scene being told, and its panels still to show, counting the one on screen. */
static uint8_t rpg_cut = 0, rpg_story = 0;
/* What a friend says in battle: lines still to show, and a pause before the next credit. */
static uint16_t rpg_say_line = 0;
static uint8_t rpg_say_n = 0, rpg_roll_wait = 0;
/* The credit roll: its next line, and how many are left. */
static uint16_t rpg_roll_line = 0;
static uint8_t rpg_roll_at = 0, rpg_roll_n = 0;
/* A guard's hint takes the place of the message about the hit. */
static const char *rpg_tip = 0;
static uint8_t rpg_note_kind[12], rpg_note_a[12], rpg_note_b[12];
static uint8_t rpg_note_n = 0, rpg_note_i = 0;
static uint16_t rpg_note_gold = 0;
/* The text adventure on screen: 0 intro, 1 listing, 2 choices, 3 what happened, 4 the end. */
static uint8_t rpg_adv = 0, rpg_adv_phase = 0, rpg_adv_scene = 0, rpg_adv_replay = 0;
static uint8_t rpg_adv_row[4];

static const RpgEncDef *rpg_enc = 0;
static int16_t rpg_enc_dialog = -1;
static RpgAlly rpg_ally[RPG_SQUAD];
static RpgFoe rpg_foe[4];
static uint8_t rpg_ally_n = 0, rpg_foe_n = 0;
/* What the last battle paid, and each ally's level before it. */
static uint16_t rpg_won_xp = 0, rpg_won_jp = 0, rpg_won_gold = 0;
static uint8_t rpg_was[RPG_SQUAD];
static uint8_t rpg_active = RPG_NONE, rpg_sub = 0, rpg_cur = 0, rpg_phase = 0, rpg_wait = 0, rpg_blink = 0;
/* Which battle menu the frames on screen were drawn for. */
static uint8_t rpg_framed = RPG_NONE;
/* Who is talking: the name at the start of the line, and the party member it belongs to. */
static const char *rpg_name = "";
static uint8_t rpg_name_n = 0, rpg_face = RPG_NONE;
static uint8_t rpg_act = 0, rpg_act_id = 0, rpg_act_side = 0, rpg_sub_job = 0;

static uint8_t rpg_list[RPG_LIST_MAX];
static uint8_t rpg_list_n = 0;
static uint8_t rpg_tab = 0, rpg_stage = 0, rpg_member = 0, rpg_slot = 0;
static int16_t rpg_shop = 0;

/* ---- text ---- */
static void rpg_b(void) { rpg_len = 0; rpg_buf[0] = 0; }
static void rpg_ch(char c) {
    if (rpg_len < 118) { rpg_buf[rpg_len] = c; ++rpg_len; rpg_buf[rpg_len] = 0; }
}
static void rpg_s(const char *s) { while (*s) { rpg_ch(*s); ++s; } }
static void rpg_n(int16_t v) {
    char d[6];
    uint8_t k = 0;
    if (v < 0) { rpg_ch('-'); v = (int16_t)(-v); }
    do { d[k] = (char)('0' + (v % 10)); v = (int16_t)(v / 10); ++k; } while (v > 0 && k < 6);
    while (k > 0) { --k; rpg_ch(d[k]); }
}
/* Cut or pad the line to exactly `w` characters, so it replaces what was there before. */
static void rpg_pad(uint8_t w) {
    while (rpg_len < w) rpg_ch(' ');
    rpg_len = w;
    rpg_buf[w] = 0;
}
/* Right-align a number in `w` columns that start at the current length. */
static void rpg_nr(int16_t v, uint8_t w) {
    int16_t lim = 10;
    uint8_t digits = 1;
    while (v >= lim && digits < 4) { lim = (int16_t)(lim * 10); ++digits; }
    while (digits < w) { rpg_ch(' '); ++digits; }
    rpg_n(v);
}
#if RPG_TALL
/* While this is set, text is two rows high. */
static uint8_t rpg_big = 0;
static void rpg_put(uint8_t col, uint8_t row, const char *t) { if (rpg_big) RPG_PRINT_TALL(col, row, t); else RPG_PRINT(col, row, t); }
#endif
static void rpg_out(uint8_t col, uint8_t row, uint8_t w) { rpg_pad(w); rpg_put(col, row, rpg_buf); }
/* Word-wrap `t` into `rows` rows, blanking the rest. Returns how many rows have text. */
static uint8_t rpg_wrap(uint8_t col, uint8_t row, uint8_t w, uint8_t rows, const char *t) {
    char line[44];
    uint8_t i, n, sp, used = 0;
    while (rows > 0) {
        while (*t == ' ') ++t;
        n = 0;
        while (n < w && t[n]) ++n;
        if (t[n] && t[n] != ' ') {
            sp = n;
            while (sp > 0 && t[sp - 1] != ' ') --sp;
            if (sp > 0) n = sp;
        }
        for (i = 0; i < w; ++i) line[i] = (i < n) ? t[i] : ' ';
        line[w] = 0;
        rpg_put(col, row, line);
        t += n;
        if (n) ++used;
        row = (uint8_t)(row + RPG_LINE_H);
        --rows;
    }
    return used;
}
/* ---- windows ---- */
/* One row of a window: `piece` at the left, the next one along, and the one after at the right. */
static void rpg_edge(uint8_t col, uint8_t row, uint8_t w, char piece) {
    char line[44];
    uint8_t i;
    for (i = 0; i < w; ++i) line[i] = (char)(piece + 1);
    line[0] = piece;
    line[w - 1] = (char)(piece + 2);
    line[w] = 0;
    RPG_PRINT(col, row, line);
}
/* A whole, empty window. */
static void rpg_panel(uint8_t col, uint8_t row, uint8_t w, uint8_t h) {
    char piece = 1;
    while (h > 0) {
        --h;
        if (!h) piece = 7;
        rpg_edge(col, row, w, piece);
        piece = 4;
        ++row;
    }
}
/* A frame for text that fills the inside itself. */
static void rpg_open(uint8_t col, uint8_t row, uint8_t w, uint8_t h) {
    char side[2];
    side[1] = 0;
    rpg_edge(col, row, w, 1);
    while (h > 2) {
        --h;
        ++row;
        side[0] = 4;
        RPG_PRINT(col, row, side);
        side[0] = 6;
        RPG_PRINT((uint8_t)(col + w - 1), row, side);
    }
    rpg_edge(col, (uint8_t)(row + 1), w, 7);
}
#if RPG_NARROW
/* The edge of a window as wide as the screen: 2 is an upper one, and 8 a lower one. */
static void rpg_rule(uint8_t row, char piece) {
    char line[44];
    uint8_t i;
    for (i = 0; i < RPG_COLS; ++i) line[i] = piece;
    line[RPG_COLS] = 0;
    RPG_PRINT(0, row, line);
}
#endif
/* For screens that are all text. */
static void rpg_page(void) {
    RPG_CLEAR();
#if !RPG_NARROW
    rpg_panel(0, RPG_TOP, RPG_COLS, RPG_ROWS - RPG_TOP);
#endif
    RPG_SHADE(0, RPG_TOP, RPG_ROWS - RPG_TOP);
    RPG_SHADE(1, 0, 0);
}
/* `n` characters of `t` on the edge of a window, with room around them. */
static void rpg_tag(uint8_t col, uint8_t row, const char *t, uint8_t n) {
    char line[20];
    uint8_t i;
    line[0] = ' ';
    for (i = 0; i < n && i < 16; ++i) line[i + 1] = t[i];
    line[i + 1] = ' ';
    line[i + 2] = 0;
    RPG_INK(1);
    RPG_PRINT(col, row, line);
    RPG_INK(0);
}
static uint8_t rpg_length(const char *t) { uint8_t n = 0; while (t[n]) ++n; return n; }
/* The window for what happens in a battle. */
static void rpg_open_log(void) {
#if RPG_NARROW
    rpg_rule(RPG_TOP + RPG_LOG_ROWS, 8);
#else
    rpg_open(0, RPG_TOP, RPG_COLS, RPG_LOG_ROWS + 2);
#endif
    RPG_SHADE(0, RPG_TOP, RPG_LOG_ROWS + 2);
}
static void rpg_log_text(const char *t) {
#if RPG_TALL
    /* Small print only if the message needs two lines. */
    if (rpg_length(t) <= RPG_COLS - 2) rpg_big = 1;
#endif
    rpg_wrap(1, RPG_TOP + RPG_IN, RPG_COLS - 2, RPG_LOG_ROWS / RPG_LINE_H, t);
    RPG_BIG(0);
}
static void rpg_log(void) { rpg_log_text(rpg_buf); }

/* Leave for another part of the engine as soon as the current one returns. */
static void rpg_goto(uint8_t where, int16_t id) { rpg_go = where; rpg_go_id = id; }

/* ---- state ---- */
static uint16_t rpg_rnd(uint16_t n) {
    rpg_rng ^= (uint16_t)(rpg_rng << 7);
    rpg_rng ^= (uint16_t)(rpg_rng >> 9);
    rpg_rng ^= (uint16_t)(rpg_rng << 8);
    return (uint16_t)(rpg_rng % n);
}
static uint8_t rpg_flag(int16_t f) {
    return (f >= 0 && (rpg.flags[f >> 3] & (uint8_t)(1 << (f & 7)))) ? 1 : 0;
}
static void rpg_set_flag(int16_t f) {
    if (f >= 0) rpg.flags[f >> 3] |= (uint8_t)(1 << (f & 7));
}
static uint8_t rpg_mastered(const RpgHero *h) {
    uint8_t j, k, n = 0, need, s;
    for (j = 0; j < RPG_JOB_N; ++j) {
        need = 0;
        for (k = 0; k < 4; ++k) {
            s = RPG_JOBS[j].skills[k];
            if (s != RPG_NONE && RPG_SKILLS[s].jp > need) need = RPG_SKILLS[s].jp;
        }
        if (need == 0) need = 10;
        if (h->jp[j] >= need) ++n;
    }
    return n;
}
static int16_t rpg_stat(uint8_t who, uint8_t k) {
    const RpgHero *h = &rpg.hero[who];
    int16_t lv = (int16_t)(h->level - 1);
    int16_t m = rpg_mastered(h);
    int16_t v = (int16_t)(RPG_PARTY[who].st[k] + RPG_JOBS[h->job].st[k]);
    int16_t lo = 2;
    uint8_t g;
    for (g = 0; g < 3; ++g) if (h->gear[g] != RPG_NONE) v = (int16_t)(v + RPG_ITEMS[h->gear[g]].st[k]);
    if (k == RPG_MAXHP) { v = (int16_t)(v + lv * 8 + m * 5); lo = 10; }
    else if (k == RPG_MAXMP) { v = (int16_t)(v + lv * 3 + m * 2); lo = 0; }
    else if (k == RPG_ATK) v = (int16_t)(v + lv * 2 + m);
    else if (k == RPG_DEF) { v = (int16_t)(v + (lv * 3) / 2 + m); lo = 1; }
    else v = (int16_t)(v + (lv * 9) / 10 + m);
    return v < lo ? lo : v;
}
static void rpg_heal(uint8_t who, int16_t hp, int16_t mp) {
    RpgHero *h = &rpg.hero[who];
    int16_t mx = rpg_stat(who, RPG_MAXHP);
    h->hp = (int16_t)(h->hp + hp);
    if (h->hp > mx) h->hp = mx;
    mx = rpg_stat(who, RPG_MAXMP);
    h->mp = (int16_t)(h->mp + mp);
    if (h->mp > mx) h->mp = mx;
}
static void rpg_heal_all(int16_t hp, int16_t mp) {
    uint8_t i;
    for (i = 0; i < RPG_PARTY_N; ++i) if (rpg.hero[i].on) rpg_heal(i, hp, mp);
}
static void rpg_add_gold(int16_t g) {
    rpg.gold = (uint16_t)(rpg.gold + g);
    if (rpg.gold > 30000) rpg.gold = 30000;
}
static void rpg_copy(uint8_t *dst, const uint8_t *src, uint16_t n) {
    while (n > 0) { *dst = *src; ++dst; ++src; --n; }
}
static void rpg_checkpoint(void) {
    rpg_copy((uint8_t *)&rpg_ck, (const uint8_t *)&rpg, sizeof(RpgState));
    rpg_ck_on = 1;
    rpg_ck_room = current_room;
    rpg_ck_x = rpg_in_x;
    rpg_ck_y = rpg_in_y;
    rpg_save();
}
static void rpg_hud(uint8_t row) {
#if RPG_STATUS
#ifdef RPG_HUD_BOX
    rpg_open(0, (uint8_t)(row - 1), RPG_COLS, 3);
    RPG_SHADE(0, (uint8_t)(row - 1), 3);
#else
    RPG_SHADE(0, row, 2);
#endif
#if RPG_TALL && defined(RPG_HUD_TALL)
    rpg_big = 1;
#endif
    rpg_b();
#if !RPG_NARROW && !defined(RPG_HUD_BOX)
    rpg_ch(' ');
#endif
    rpg_s("HP:"); rpg_nr(rpg.hero[0].hp, 3);
    rpg_s(" LV:"); rpg_n(rpg.hero[0].level);
    rpg_s(" G:"); rpg_n((int16_t)rpg.gold);
#ifdef RPG_HUD_BOX
    rpg_out(1, row, RPG_COLS - 2);
#else
    rpg_out(0, row, RPG_COLS);
#endif
    RPG_BIG(0);
#endif
}

/* ---- rooms ---- */
static void rpg_refresh_actors(void) {
    uint8_t i;
    for (i = 0; i < MAX_ENTITIES; ++i) {
        const RpgHookDef *h;
        if (entities[i].def == RPG_NONE) continue;
        if (RETRO_ACTOR_DEFS[entities[i].def].behavior == BEHAV_TOPDOWN_PLAYER) { rpg_player = i; continue; }
        h = RPG_HOOK_AT(entities[i].def);
        entities[i].active = ((h->hide >= 0 && rpg_flag(h->hide)) || (h->req >= 0 && !rpg_flag(h->req))) ? 0 : 1;
    }
}
static void rpg_note(uint8_t kind, uint8_t a, uint8_t b) {
    if (rpg_note_n >= 12) return;
    rpg_note_kind[rpg_note_n] = kind;
    rpg_note_a[rpg_note_n] = a;
    rpg_note_b[rpg_note_n] = b;
    ++rpg_note_n;
}
static uint8_t rpg_hidden(int16_t sy) {
    if (rpg_mode != RPG_DIALOG && rpg_mode != RPG_NOTICE) return 0;
    return (sy + 16 > ((int16_t)rpg_box_row << 3) && sy < ((int16_t)(rpg_box_row + RPG_BOX_ROWS) << 3)) ? 1 : 0;
}
/* @bank home */
/* Take "ANNA: HELLO!" apart into who speaks and what they say (see `speaker` in screen.rs). */
static const char *rpg_named(const char *t) {
    uint8_t i, k;
    rpg_name_n = 0;
    rpg_face = RPG_NONE;
    for (i = 0; i < 15 && t[i]; ++i) if (i && t[i] == ':' && t[i + 1] == ' ') {
        rpg_name = t;
        rpg_name_n = i;
        for (k = 0; k < RPG_PARTY_N; ++k) {
            const char *n = RPG_PARTY[k].name;
            uint8_t c = 0;
            while (c < i && n[c] == t[c]) ++c;
            if (c == i && !n[c]) rpg_face = k;
        }
        return t + i + 2;
    }
    return t;
}
/* ---- new games and safe points ---- */
RPG_FAR static void rpg_new_game(void) {
    uint8_t i, k;
    for (i = 0; i < RPG_FLAG_BYTES; ++i) rpg.flags[i] = 0;
    for (i = 0; i < RPG_JOB_N; ++i) rpg.job_on[i] = RPG_JOBS[i].open;
    for (i = 0; i < RPG_ITEM_N; ++i) rpg.qty[i] = RPG_ITEMS[i].qty;
    for (i = 0; i < RPG_PARTY_N; ++i) {
        RpgHero *h = &rpg.hero[i];
        h->on = RPG_PARTY[i].on;
        h->level = RPG_PARTY[i].level;
        h->job = RPG_PARTY[i].job;
        h->sub = RPG_PARTY[i].sub;
        h->xp = 0;
        h->next_xp = 30;
        for (k = 0; k < 3; ++k) h->gear[k] = RPG_NONE;
        for (k = 0; k < RPG_JOB_N; ++k) h->jp[k] = 0;
        h->hp = rpg_stat(i, RPG_MAXHP);
        h->mp = rpg_stat(i, RPG_MAXMP);
    }
    rpg.gold = 30;
    rpg.plus = 0;
    rpg_mode = RPG_EXPLORE;
    rpg_ck_on = 0;
    rpg_danger = 0;
}
/* After a wipe-out: back to the last safe point, rested. Returns 0 if there is none. */
static uint8_t rpg_continue(void) {
    int16_t x = rpg_ck_x, y = rpg_ck_y;
    if (!rpg_ck_on) return 0;
    rpg_copy((uint8_t *)&rpg, (const uint8_t *)&rpg_ck, sizeof(RpgState));
    rpg_heal_all(9999, 9999);
    rpg_mode = RPG_EXPLORE;
    RPG_LOAD_ROOM(rpg_ck_room, x, y);
    return 1;
}
#if RPG_LOST_CUT != 255
/* After the scene of a lost battle: the title, where LOAD brings a rested party back. */
RPG_FAR static void rpg_lost(void) {
    if (rpg_ck_on) {
        rpg_copy((uint8_t *)&rpg, (const uint8_t *)&rpg_ck, sizeof(RpgState));
        rpg_heal_all(9999, 9999);
        rpg_copy((uint8_t *)&rpg_ck, (const uint8_t *)&rpg, sizeof(RpgState));
        rpg_save();
    }
    rpg_mode = RPG_EXPLORE;
    RPG_TITLE();
}
#endif
/* A new story for the party that finished the last one: levels, jobs, gear, gold, and supplies
   stay. Friends, flags, and story items come back as the story does. */
RPG_FAR static void rpg_new_plus(void) {
    uint8_t i;
    for (i = 0; i < RPG_FLAG_BYTES; ++i) rpg.flags[i] = 0;
    for (i = 0; i < RPG_ITEM_N; ++i) if (RPG_ITEMS[i].kind == 4) rpg.qty[i] = RPG_ITEMS[i].qty;
    for (i = 0; i < RPG_PARTY_N; ++i) { rpg_heal(i, 9999, 9999); rpg.hero[i].on = RPG_PARTY[i].on; }
    rpg.plus = rpg.hero[0].level;
    rpg_ck_on = 0;
    rpg_danger = 0;
}
/* The title's second choice is a new game+ instead of LOAD. */
static uint8_t rpg_finished(void) { return (rpg_ck_on && rpg_ck_room == RPG_NONE) ? 1 : 0; }
/* LOAD on the title screen: the last safe point as it was. Returns 0 if there is none. */
static uint8_t rpg_resume(void) {
    if (!rpg_load()) return 0;
    rpg_copy((uint8_t *)&rpg, (const uint8_t *)&rpg_ck, sizeof(RpgState));
    rpg_mode = RPG_EXPLORE;
    if (rpg_finished()) { rpg_new_plus(); rpg_tell_opening(); return 1; }
    RPG_LOAD_ROOM(rpg_ck_room, rpg_ck_x, rpg_ck_y);
    return 1;
}
RPG_FAR static void rpg_room_entered(int16_t px, int16_t py) {
    rpg_mode = RPG_EXPLORE;
    rpg_warp_latch = 1;
    rpg_danger = 0;
    rpg_in_x = px;
    rpg_in_y = py;
    rpg_refresh_actors();
    rpg_checkpoint();
}
RPG_FAR static void rpg_close(void) {
    rpg_mode = RPG_EXPLORE;
    rpg_warp_latch = 1;
    RPG_REDRAW_ROOM();
    RPG_DRAW_ACTORS();
}
/* ---- battery saves ---- */
static uint16_t rpg_add_up(uint16_t sum, const uint8_t *p, uint16_t n) {
    while (n > 0) {
        sum = (uint16_t)((uint16_t)(sum << 1) | (uint16_t)(sum >> 15));
        sum = (uint16_t)(sum + *p);
        ++p;
        --n;
    }
    return sum;
}
static uint16_t rpg_sum(void) {
    return rpg_add_up(rpg_add_up(1, (const uint8_t *)&rpg_sv.x, 6), (const uint8_t *)&rpg_ck, sizeof(RpgState));
}
/* Every safe point is saved twice, so switching off during one copy leaves the other. */
RPG_FAR static void rpg_save(void) {
#ifdef RPG_STORE
    uint8_t i;
    uint16_t at = 0;
    rpg_sv.id = RPG_SAVE_ID;
    rpg_sv.x = rpg_ck_x;
    rpg_sv.y = rpg_ck_y;
    rpg_sv.room = rpg_ck_room;
    rpg_sv.sum = rpg_sum();
    for (i = 0; i < 2; ++i) {
        RPG_STORE(at, (const uint8_t *)&rpg_sv, sizeof(RpgSaveHead));
        at = (uint16_t)(at + sizeof(RpgSaveHead));
        RPG_STORE(at, (const uint8_t *)&rpg_ck, sizeof(RpgState));
        at = (uint16_t)(at + sizeof(RpgState));
    }
#endif
}
/* Read the saved safe point back. Without a battery, the one from this session still counts. */
RPG_FAR static uint8_t rpg_load(void) {
#ifdef RPG_STORE
    uint8_t i;
    uint16_t at = 0;
    rpg_ck_on = 0;
    for (i = 0; i < 2 && !rpg_ck_on; ++i) {
        RPG_FETCH(at, (uint8_t *)&rpg_sv, sizeof(RpgSaveHead));
        at = (uint16_t)(at + sizeof(RpgSaveHead));
        RPG_FETCH(at, (uint8_t *)&rpg_ck, sizeof(RpgState));
        at = (uint16_t)(at + sizeof(RpgState));
        if (rpg_sv.id == RPG_SAVE_ID && rpg_sv.sum == rpg_sum()) {
            rpg_ck_room = (uint8_t)rpg_sv.room;
            rpg_ck_x = rpg_sv.x;
            rpg_ck_y = rpg_sv.y;
            rpg_ck_on = 1;
        }
    }
#endif
    return rpg_ck_on;
}
/* ---- dialogs and notices ---- */
static void rpg_box(const char *t, const char *foot) {
    uint8_t n = rpg_length(foot), left = 1;
#if RPG_FACES
    uint8_t i;
    if (rpg_face != RPG_NONE) left = 1 + RPG_FACE_COLS;
#endif
    /* Text first: it may sit in rpg_buf or in a buffer that is used again. */
    RPG_BIG(1);
    rpg_wrap(left, (uint8_t)(rpg_box_row + 1), (uint8_t)(RPG_COLS - 1 - left), (RPG_BOX_ROWS - 2) / RPG_LINE_H, t);
    RPG_BIG(0);
    rpg_open(0, rpg_box_row, RPG_COLS, RPG_BOX_ROWS);
#if RPG_FACES
    if (left > 1) for (i = 1; i < RPG_BOX_ROWS - 1; ++i) { rpg_b(); rpg_out(1, (uint8_t)(rpg_box_row + i), RPG_FACE_COLS); }
#endif
    if (rpg_name_n) rpg_tag(2, rpg_box_row, rpg_name, rpg_name_n);
    RPG_PRINT((uint8_t)(RPG_COLS - 2 - n), (uint8_t)(rpg_box_row + RPG_BOX_ROWS - 1), foot);
    RPG_SHADE(1, rpg_box_row, RPG_BOX_ROWS);
}
static void rpg_place_box(void) {
    rpg_box_row = RPG_ROWS - RPG_BOX_ROWS;
    if (RPG_TALK_AT == 2 || (RPG_TALK_AT == 0 && RPG_PLAYER_SY(entities[rpg_player].y) + 16 > ((int16_t)rpg_box_row << 3))) rpg_box_row = RPG_BOX_TOP;
}
#if RPG_FACES
/* Called by the backend between RPG_OAM_BEGIN and RPG_OAM_END of a room's actors. */
static void rpg_draw_face(void) {
    if (rpg_mode == RPG_DIALOG && rpg_face != RPG_NONE) RPG_FACE(12, (int16_t)(((int16_t)rpg_box_row << 3) + (RPG_BOX_ROWS * 4) - 16), rpg_face);
}
#endif
RPG_FAR static void rpg_show_line(void) {
    const RpgDialogDef *d = RPG_DIALOG_AT(rpg_dlg);
    uint8_t last = (rpg_dlg_line + 1 >= d->n) ? 1 : 0;
    rpg_box(rpg_named(RPG_LINE(d->line + rpg_dlg_line)), (last && d->inn > 0) ? " " RPG_BTN_A ":REST " RPG_BTN_B ":NO " : " " RPG_BTN_A " ");
#if RPG_FACES
    if (d->art != RPG_NONE || rpg_story) { RPG_OAM_BEGIN(); rpg_draw_face(); RPG_OAM_END(); }
    else RPG_DRAW_ACTORS();
#endif
}
/* A cut scene: the picture, its title, and room for the dialog box below. */
RPG_FAR static void rpg_show_scene(uint8_t pic) {
    const char *t;
    uint8_t n, gap, row = RPG_TOP + RPG_SCENE_ROWS;
    RPG_OAM_BEGIN(); RPG_OAM_END();
    RPG_CLEAR();
    if (pic == RPG_NONE) return;
    RPG_PICTURE(pic, RPG_TOP);
    t = RPG_LINE(RPG_BANNERS[pic]);
    n = rpg_length(t);
    if (n > RPG_COLS) return;
    gap = RPG_ROWS - RPG_BOX_ROWS - (RPG_TOP + RPG_SCENE_ROWS);
#if !RPG_NARROW
    if (gap >= 3 && n && n < RPG_COLS - 3) rpg_panel((uint8_t)(((RPG_COLS - n) >> 1) - 2), (uint8_t)(row + ((gap - 3) >> 1)), (uint8_t)(n + 4), 3);
#endif
#if RPG_DARK != 32
    /* A strip as wide as the window below. */
    if (gap && gap < 3) {
        rpg_b(); rpg_pad((uint8_t)((RPG_COLS - n) >> 1)); rpg_s(t);
        RPG_SHADE(0, row, gap);
        RPG_BIG(gap - 1); rpg_out(0, row, RPG_COLS); RPG_BIG(0);
        return;
    }
#endif
    RPG_PRINT((uint8_t)((RPG_COLS - n) >> 1), (uint8_t)(row + ((gap - 1) >> 1)), t);
}
static void rpg_open_dialog(int16_t id) {
    const RpgDialogDef *d = RPG_DIALOG_AT(id);
    /* An alternate can have its own alternate, so a character can step through a story. */
    while (d->alt >= 0 && ((d->set >= 0 && rpg_flag(d->set)) || (d->req >= 0 && !rpg_flag(d->req))
        || (d->until >= 0 && rpg_flag(d->until)) || (d->until2 >= 0 && rpg_flag(d->until2)))) {
        id = d->alt;
        d = RPG_DIALOG_AT(id);
    }
    rpg_dlg = id;
    rpg_dlg_line = 0;
    rpg_mode = RPG_DIALOG;
    if (d->art != RPG_NONE || rpg_story) {
        rpg_box_row = RPG_ROWS - RPG_BOX_ROWS;
        rpg_show_scene(d->art);
    } else {
        rpg_place_box();
        RPG_DRAW_ACTORS();
    }
    rpg_show_line();
    RPG_BEEP();
}
/* A cut scene is told as dialogs, one for each panel. */
RPG_FAR static void rpg_start_cut(uint8_t n) {
    rpg_cut = n;
    rpg_story = RPG_CUTS[n].n;
    if (RPG_CUTS[n].music >= 0) RPG_MUSIC(RPG_CUTS[n].music);
    rpg_open_dialog(RPG_CUTS[n].first);
}
RPG_FAR static void rpg_tell_opening(void) {
    if (RPG_HAS_OPENING) rpg_start_cut(0);
    else RPG_LOAD_ROOM(RPG_START_ROOM, -1, -1);
}
/* A new adventure: the opening, or straight into `room`. */
static void rpg_begin(uint8_t room) {
    rpg_new_game();
    if (RPG_HAS_OPENING) rpg_start_cut(0);
    else RPG_LOAD_ROOM(room, -1, -1);
}
/* ---- credits ---- */
/* The lines up to the next empty one share the screen. */
static void rpg_roll_card(void) {
    uint8_t i, n = 0, w, col, row;
    while (rpg_roll_n && !*RPG_LINE(rpg_roll_line)) { ++rpg_roll_line; ++rpg_roll_at; --rpg_roll_n; }
    while (n < rpg_roll_n && *RPG_LINE(rpg_roll_line + n)) ++n;
    rpg_page();
    if (n * 2 > RPG_ROWS - RPG_TOP - 2 * RPG_IN) n = (RPG_ROWS - RPG_TOP - 2 * RPG_IN) >> 1;
    row = (uint8_t)(RPG_TOP + ((RPG_ROWS - RPG_TOP - n * 2) >> 1));
    RPG_OAM_BEGIN();
    for (i = 0; i < n; ++i) {
        const char *t = RPG_LINE(rpg_roll_line);
        const RpgRollDef *a = &RPG_ROLL_ART[rpg_roll_at];
        w = 0;
        while (t[w]) ++w;
        if (w > RPG_COLS - 2) col = 1; else col = (uint8_t)((RPG_COLS - w) >> 1);
        if (a->on) {
            if (col < 3) col = 3;
            RPG_SPRITE((int16_t)((col << 3) - 20), (int16_t)((row << 3) - (a->is16 ? 4 : 0)), a->tile, a->is16, a->pal);
        }
        RPG_PRINT(col, row, t);
        row = (uint8_t)(row + 2);
        ++rpg_roll_line; ++rpg_roll_at; --rpg_roll_n;
    }
    RPG_OAM_END();
    rpg_roll_wait = 200;
}
RPG_FAR static void rpg_start_roll(uint8_t n) {
    rpg_mode = RPG_ROLL;
    rpg_roll_line = RPG_CREDITS[n].line;
    rpg_roll_at = RPG_CREDITS[n].at;
    rpg_roll_n = RPG_CREDITS[n].n;
    if (RPG_CREDITS[n].music >= 0) RPG_MUSIC(RPG_CREDITS[n].music);
    rpg_roll_card();
}
/* The game is finished when the credits end: keep the party for a new game+. */
RPG_FAR static void rpg_roll_frame(uint16_t pressed) {
    if (rpg_roll_wait && !(pressed & (RPG_A | RPG_START))) { --rpg_roll_wait; return; }
    if (rpg_roll_n) { rpg_roll_card(); return; }
    rpg_mode = RPG_EXPLORE;
    rpg_copy((uint8_t *)&rpg_ck, (const uint8_t *)&rpg, sizeof(RpgState));
    rpg_ck_on = RPG_HAS_PLUS;
    rpg_ck_room = RPG_NONE;
    if (RPG_HAS_PLUS) rpg_save();
    RPG_TITLE();
}
/* ---- a friend speaks up in battle ---- */
RPG_FAR static void rpg_say_page(void) {
    const char *t = rpg_named(RPG_LINE(rpg_say_line));
    rpg_log_text(t);
    rpg_open_log();
    /* A narrow screen has its only edge below the text, with the button on it. */
    if (rpg_name_n) rpg_tag(RPG_NARROW ? 0 : 2, RPG_NARROW ? RPG_TOP + RPG_LOG_ROWS : RPG_TOP, rpg_name, rpg_name_n);
    RPG_PRINT(RPG_COLS - 5, RPG_TOP + RPG_LOG_ROWS + RPG_IN, " " RPG_BTN_A " ");
    RPG_BEEP();
}
RPG_FAR static void rpg_say_frame(uint16_t pressed) {
    if (!(pressed & (RPG_A | RPG_B | RPG_START))) return;
    ++rpg_say_line;
    --rpg_say_n;
    if (rpg_say_n) { rpg_say_page(); return; }
    rpg_log_text("");
    rpg_open_log();
    rpg_mode = RPG_BATTLE;
    RPG_BEEP();
}
RPG_FAR static void rpg_show_note(void) {
    uint8_t a = rpg_note_a[rpg_note_i], b = rpg_note_b[rpg_note_i];
    rpg_name_n = 0;
    rpg_face = RPG_NONE;
    rpg_b();
    switch (rpg_note_kind[rpg_note_i]) {
        case 0: RPG_SAY_NEW_JOB(RPG_JOBS[a].name); rpg_s(" CHANGE JOBS IN THE MENU."); break;
        case 1: RPG_SAY_FRIEND_JOINS(RPG_PARTY[a].name); break;
        case 2: rpg_s("GOT "); rpg_s(RPG_ITEMS[a].name); rpg_s("!"); break;
        case 3: rpg_s("+"); rpg_n((int16_t)rpg_note_gold); rpg_s(" GOLD!"); break;
        case 4: rpg_s("A GOOD REST! FULL HP AND MP."); break;
        case 5: rpg_s("NOT ENOUGH GOLD FOR THE ROOM!"); break;
        case 6: rpg_s("MAYBE NEXT TIME!"); break;
        case 7: rpg_s("PARTY RESTORED!"); break;
        case 9: rpg_s(RPG_PARTY[a].name); rpg_s(" LEARNED "); rpg_s(RPG_SKILLS[b].name); rpg_s("!"); break;
        default: rpg_s(RPG_DISKS[a].name); rpg_s(" RESTORED! +100 GOLD"); break;
    }
    rpg_box(rpg_buf, " " RPG_BTN_A " ");
    RPG_BEEP();
}
/* ---- text adventures ---- */
static uint8_t rpg_adv_text(uint8_t row, uint16_t line) {
    uint8_t left = RPG_NARROW ? 1 : 2;
    return (uint8_t)(row + rpg_wrap(left, row, (uint8_t)(RPG_COLS - 2 * left), (uint8_t)(RPG_ROWS - RPG_IN - row), RPG_LINE(line)));
}
static void rpg_adv_mark(char mark) { rpg_b(); rpg_ch(mark); RPG_PRINT(RPG_NARROW ? 0 : 1, rpg_adv_row[rpg_cur], rpg_buf); }
static void rpg_adv_show(void) {
    const RpgDiskDef *d = &RPG_DISKS[rpg_adv];
    const RpgSceneDef *s = &RPG_SCENES[d->scene + rpg_adv_scene];
    uint8_t i, row = RPG_TOP + 2;
    uint16_t at;
    rpg_page();
#if RPG_NARROW
    rpg_b(); rpg_s(d->name); rpg_out(1, RPG_TOP, RPG_COLS - 2);
    rpg_rule(RPG_TOP + 1, 8);
#else
    rpg_tag(2, RPG_TOP, d->name, rpg_length(d->name));
#endif
    if (rpg_adv_phase == 0) {
        row = rpg_adv_text(row, d->line);
        rpg_adv_text((uint8_t)(row + 1), (uint16_t)(d->line + 1));
    } else if (rpg_adv_phase == 1) {
        for (i = 0; i < d->code_n; ++i) {
            row = (uint8_t)(row + rpg_wrap(1, row, RPG_COLS - 2, (uint8_t)(RPG_ROWS - RPG_IN - row), RPG_LINE(d->line + 4 + i)));
        }
        if (row < RPG_ROWS - RPG_IN) RPG_PRINT(1, row, "RUN");
    } else if (rpg_adv_phase == 2) {
        row = rpg_adv_text(row, s->line);
        if (!RPG_NARROW) ++row;
        for (i = 0; i < s->n; ++i) {
            rpg_adv_row[i] = row;
            row = rpg_adv_text(row, (uint16_t)(s->line + 1 + 3 * i));
        }
        rpg_adv_mark(RPG_CURSOR);
    } else if (rpg_adv_phase == 3) {
        at = (uint16_t)(s->line + 2 + 3 * rpg_cur);
        row = (uint8_t)(rpg_adv_text(row, at) + 1);
        if (*RPG_LINE(at + 1)) {
            rpg_b(); rpg_s(RPG_PARTY[0].name); rpg_s(" THINKS:");
            rpg_out(RPG_NARROW ? 1 : 2, row, RPG_COLS - 4);
            rpg_adv_text((uint8_t)(row + 1), (uint16_t)(at + 1));
        }
    } else {
        row = rpg_adv_text(row, (uint16_t)(d->line + 2));
        rpg_adv_text((uint8_t)(row + 1), (uint16_t)(d->line + 3));
    }
    RPG_BEEP();
}
RPG_FAR static void rpg_adv_start(uint8_t disk, uint8_t replay) {
    rpg_adv = disk;
    rpg_adv_replay = replay;
    rpg_adv_phase = 0;
    rpg_adv_scene = 0;
    rpg_cur = 0;
    rpg_mode = RPG_DISK;
    RPG_OAM_BEGIN(); RPG_OAM_END();
    rpg_adv_show();
}
RPG_FAR static void rpg_continue_story(void) {
    const RpgDialogDef *d;
    rpg_note_n = 0;
    if (!rpg_after) {
        /* Notices that follow a battle lead into its victory dialog. */
        if (rpg_then >= 0) { int16_t id = rpg_then; rpg_then = -1; rpg_open_dialog(id); }
        else { rpg_close(); rpg_checkpoint(); }
        return;
    }
    rpg_after = 0;
    d = RPG_DIALOG_AT(rpg_dlg);
    if (d->disk >= 0 && !rpg_flag(RPG_DISKS[d->disk].flag)) {
        /* Safe here: the disk is in the bag already, so it can be played from the menu too. */
        if (d->enc < 0 && !d->win && d->scene == RPG_NONE) rpg_checkpoint();
        rpg_after = 1;
        rpg_adv_start((uint8_t)d->disk, 0);
        return;
    }
    if (d->scene != RPG_NONE) { rpg_start_cut(d->scene); return; }
    if (d->win) { rpg_mode = RPG_EXPLORE; rpg_ck_on = 0; RPG_WIN(); return; }
    /* No safe point between a dialog and its battle, so a lost fight can be started again. */
    if (d->enc >= 0) { rpg_goto(RPG_GO_FIGHT, d->enc); return; }
    if (d->shop >= 0) { rpg_shop = d->shop; rpg_goto(RPG_GO_SCREEN, RPG_SHOP); return; }
    if (d->room >= 0) { RPG_LOAD_ROOM((uint8_t)d->room, -1, -1); return; }
    rpg_close();
    rpg_checkpoint();
}
static void rpg_notices(void) {
    if (rpg_note_n == 0) { rpg_continue_story(); return; }
    if (rpg_after && RPG_DIALOG_AT(rpg_dlg)->art != RPG_NONE) RPG_REDRAW_ROOM();
    rpg_mode = RPG_NOTICE;
    rpg_note_i = 0;
    rpg_place_box();
    RPG_DRAW_ACTORS();
    rpg_show_note();
}
RPG_FAR static void rpg_adv_frame(uint16_t pressed) {
    const RpgDiskDef *d = &RPG_DISKS[rpg_adv];
    const RpgSceneDef *s = &RPG_SCENES[d->scene + rpg_adv_scene];
    if (rpg_adv_phase == 2) {
        if (pressed & (RPG_UP | RPG_DOWN)) {
            rpg_adv_mark(' ');
            if (pressed & RPG_DOWN) rpg_cur = (rpg_cur + 1 < s->n) ? (uint8_t)(rpg_cur + 1) : 0;
            else rpg_cur = rpg_cur ? (uint8_t)(rpg_cur - 1) : (uint8_t)(s->n - 1);
            rpg_adv_mark(RPG_CURSOR);
            return;
        }
        if (rpg_adv_replay && (pressed & RPG_B)) { rpg_close(); return; }
    }
    if (!(pressed & (RPG_A | RPG_START))) return;
    if (rpg_adv_phase == 4) {
        rpg_after = rpg_adv_replay ? 0 : 1;
        rpg_then = -1;
        rpg_note_n = 0;
        if (!rpg_flag(d->flag)) { rpg_set_flag(d->flag); rpg_add_gold(100); rpg_note(10, rpg_adv, 0); }
        rpg_mode = RPG_EXPLORE;
        RPG_REDRAW_ROOM();
        rpg_notices();
        return;
    }
    if (rpg_adv_phase != 3) ++rpg_adv_phase;
    else {
        /* A wrong choice starts over from the first scene. */
        rpg_adv_phase = 2;
        if (!(s->wins & (uint8_t)(1 << rpg_cur))) rpg_adv_scene = 0;
        else if (rpg_adv_scene + 1 < d->scene_n) ++rpg_adv_scene;
        else rpg_adv_phase = 4;
        rpg_cur = 0;
    }
    rpg_adv_show();
}
RPG_FAR static void rpg_finish_dialog(uint8_t yes) {
    const RpgDialogDef *d = RPG_DIALOG_AT(rpg_dlg);
    if (rpg_story) {
        --rpg_story;
        if (rpg_story) rpg_open_dialog((int16_t)(rpg_dlg + 1));
#if RPG_LOST_CUT != 255
        else if (rpg_cut == RPG_LOST_CUT) rpg_lost();
#endif
        else if (RPG_CUTS[rpg_cut].credits != RPG_NONE) rpg_start_roll(RPG_CUTS[rpg_cut].credits);
        else RPG_LOAD_ROOM(RPG_CUTS[rpg_cut].room, -1, -1);
        return;
    }
    rpg_set_flag(d->set);
    if (d->job >= 0 && !rpg.job_on[d->job]) { rpg.job_on[d->job] = 1; rpg_note(0, (uint8_t)d->job, 0); }
    if (d->recruit >= 0 && !rpg.hero[d->recruit].on) {
        rpg.hero[d->recruit].on = 1;
        rpg_heal((uint8_t)d->recruit, 9999, 9999);
        rpg_note(1, (uint8_t)d->recruit, 0);
    }
    if (d->item >= 0) {
        uint8_t key = (RPG_ITEMS[d->item].kind == 4) ? 1 : 0;
        if (rpg.qty[d->item] < (key ? 1 : 99)) { ++rpg.qty[d->item]; rpg_note(2, (uint8_t)d->item, 0); }
    }
    if (d->gold > 0) { rpg_add_gold(d->gold); rpg_note_gold = (uint16_t)d->gold; rpg_note(3, 0, 0); }
    if (d->inn > 0) {
        if (!yes) rpg_note(6, 0, 0);
        else if (rpg.gold >= (uint16_t)d->inn) { rpg.gold = (uint16_t)(rpg.gold - d->inn); rpg_heal_all(9999, 9999); rpg_note(4, 0, 0); }
        else rpg_note(5, 0, 0);
    } else if (d->heal) { rpg_heal_all(9999, 9999); rpg_note(7, 0, 0); }
    rpg_refresh_actors();
    rpg_after = 1;
    rpg_notices();
}

RPG_FAR static void rpg_battle_over(uint8_t won) {
    rpg_mode = RPG_EXPLORE;
    rpg_active = RPG_NONE;
    rpg_danger = 0;
    rpg_after = 0;
    rpg_then = won ? rpg_enc_dialog : -1;
    rpg_refresh_actors();
    RPG_REDRAW_ROOM();
    RPG_MUSIC(RETRO_ROOM_MUSIC[current_room]);
    if (won) rpg_notices();
    else rpg_close();
}
/* After the player moved: doors, people, and random battles. Returns 1 if the screen changed. */
RPG_FAR static uint8_t rpg_look_around(uint8_t pi, uint16_t pad, uint16_t pressed) {
    int16_t px = entities[pi].x, py = entities[pi].y, dx, dy, d, best = 324, talk = -1;
    uint8_t i, on_warp = 0;
    if (pressed & RPG_START) { rpg_goto(RPG_GO_SCREEN, RPG_MENU); return 1; }
    for (i = 0; i < MAX_ENTITIES; ++i) {
        const Entity *e = &entities[i];
        const RpgHookDef *h;
        if (!e->active || i == pi) continue;
        dx = (int16_t)(e->x - px);
        if (dx > 18 || dx < -18) continue;
        dy = (int16_t)(e->y - py);
        if (dy > 18 || dy < -18) continue;
        h = RPG_HOOK_AT(e->def);
        d = (int16_t)(dx * dx + dy * dy);
        if (h->room >= 0) {
            if (d < 64) on_warp = 1;
            if (d < 49 && !rpg_warp_latch) {
                RPG_BEEP();
                RPG_LOAD_ROOM((uint8_t)h->room, (int16_t)(h->wx < 0 ? -1 : h->wx << 3), (int16_t)(h->wy < 0 ? -1 : h->wy << 3));
                return 1;
            }
        }
        if (h->enc >= 0 && d < 64) { rpg_goto(RPG_GO_FIGHT, h->enc); return 1; }
        if (h->dialog >= 0 && d < best) { best = d; talk = h->dialog; }
    }
    if (!on_warp) rpg_warp_latch = 0;
    if ((pressed & RPG_A) && talk >= 0) { rpg_open_dialog(talk); return 1; }
    if ((pad & (RPG_UP | RPG_DOWN | RPG_LEFT | RPG_RIGHT)) && RPG_ROOMS[current_room].enc >= 0 && RPG_ROOMS[current_room].step) {
        uint16_t step = RPG_ROOMS[current_room].step;
        /* Tall grass and slime (`encounter = true` tiles) fill the gauge faster. */
        if (tile_flags_at((int16_t)(px + 4), (int16_t)(py + 4)) & 0x10) step = (uint16_t)(step * 2 + (step >> 1));
        rpg_danger = (uint16_t)(rpg_danger + step);
        if (rpg_danger >= rpg_danger_max) {
            rpg_danger = 0;
            rpg_danger_max = (uint16_t)(16500 + rpg_rnd(115) * 100);
            rpg_goto(RPG_GO_FIGHT, RPG_ROOMS[current_room].enc);
            return 1;
        }
    }
    return 0;
}

/* What the fighters stand on: the room's backdrop, or its floor. */
RPG_FAR static void rpg_draw_ground(uint8_t floor) {
    uint8_t r, c, pic = RPG_ROOMS[current_room].bg;
    if (pic != RPG_NONE) { RPG_PICTURE(pic, RPG_ROWS - 6 - RPG_GROUND_ROWS); return; }
    for (r = RPG_ROWS - 14; r < RPG_ROWS - 6; ++r) for (c = 0; c < RPG_COLS; ++c) RPG_TILE(c, r, floor);
}

/* @bank fight */
/* ---- battle ---- */
#define RPG_NAME_W (RPG_NARROW ? 5 : RPG_COLS - RPG_COMMAND_W - 15)
#define RPG_COMMAND_COL (RPG_COMMANDS_RIGHT ? RPG_COLS - RPG_COMMAND_W : 0)
#define RPG_ALLY_COL (RPG_COMMANDS_RIGHT ? 0 : RPG_COMMAND_W)
#define RPG_ALLY_W (RPG_COLS - RPG_COMMAND_W - 2 * RPG_IN)
static void rpg_bar(uint8_t fill) {
    uint8_t k, n;
    for (k = 0; k < 3; ++k) {
        n = (fill > 4) ? 4 : fill;
        rpg_ch((char)(RPG_BAR + n));
        fill = (uint8_t)(fill - n);
    }
}
/* An open submenu has the whole panel. */
static uint8_t rpg_submenu(void) { return (rpg_active != RPG_NONE && rpg_sub) ? rpg_sub : 0; }
static void rpg_draw_ally(uint8_t i) {
    RpgAlly *a = &rpg_ally[i];
    RpgHero *h = &rpg.hero[a->who];
    uint8_t k, on = (rpg_active == i) ? 1 : 0;
    if (rpg_submenu()) return;
    rpg_b();
    rpg_ch((char)(on ? RPG_CURSOR : ' '));
    rpg_s(RPG_PARTY[a->who].name);
    /* A name that does not fit ends at its first word. */
    if (rpg_len > RPG_NAME_W + 1) for (k = 1; k <= RPG_NAME_W; ++k) if (rpg_buf[k] == ' ') rpg_len = k;
    rpg_pad(RPG_NAME_W + 1);
    if (h->hp <= 0) rpg_s(" K.O.");
    else {
        if (RPG_NARROW) rpg_nr(h->hp, 3);
        else { rpg_nr(h->hp, 4); rpg_ch(' '); rpg_nr(h->mp, 3); }
        rpg_ch(' ');
        rpg_bar(a->bar);
    }
    RPG_INK(on);
    rpg_out(RPG_ALLY_COL + RPG_IN, (uint8_t)(RPG_ROWS - 5 + i), RPG_ALLY_W);
    RPG_INK(0);
}
/* Only the gauge, which moves all the time. */
static void rpg_draw_gauge(uint8_t i) {
    if (rpg_submenu()) return;
    rpg_b();
    rpg_bar(rpg_ally[i].bar);
    RPG_PRINT(RPG_ALLY_COL + RPG_IN + RPG_ALLY_W - 3, (uint8_t)(RPG_ROWS - 5 + i), rpg_buf);
}
/* An enemy's numbers, tougher in a new game+ (see @NewGamePlus). */
static int16_t rpg_foe_hp(const RpgFoeDef *f) {
    if (!rpg.plus) return f->hp;
    return (int16_t)((f->hp / 100) * RPG_PLUS_HP + ((f->hp % 100) * RPG_PLUS_HP) / 100 + rpg.plus * RPG_PLUS_HP_LV);
}
static int16_t rpg_foe_atk(const RpgFoeDef *f) { return (int16_t)(f->atk + rpg.plus * RPG_PLUS_ATK_LV); }
static int16_t rpg_foe_def(const RpgFoeDef *f) { return (int16_t)(f->def + rpg.plus * RPG_PLUS_DEF_LV); }
static uint16_t rpg_foe_xp(const RpgFoeDef *f) {
    if (!rpg.plus) return f->xp;
    return (uint16_t)((f->xp / 100) * RPG_PLUS_XP + ((f->xp % 100) * RPG_PLUS_XP) / 100);
}
static uint8_t rpg_foe_alive(void) {
    uint8_t i;
    for (i = 0; i < rpg_foe_n; ++i) if (rpg_foe[i].hp > 0) return i;
    return RPG_NONE;
}
static uint8_t rpg_any_guard(void) {
    uint8_t i;
    for (i = 0; i < rpg_foe_n; ++i) if (rpg_foe[i].hp > 0 && rpg_foe[i].guarded) return 1;
    return 0;
}
/* The living, guarded foe that this item is the answer to. */
static uint8_t rpg_guard_for(uint8_t item) {
    uint8_t i;
    for (i = 0; i < rpg_foe_n; ++i)
        if (rpg_foe[i].hp > 0 && rpg_foe[i].guarded && RPG_FOES[rpg_foe[i].def].guard_item == item) return i;
    return RPG_NONE;
}
/* rpg_list holds the open battle menu: commands, skills, items, or targets. */
static void rpg_build_battle_list(void) {
    const RpgHero *h = &rpg.hero[rpg_ally[rpg_active].who];
    uint8_t i, pass;
    rpg_list_n = 0;
    if (rpg_sub == 0) {
        rpg_list[rpg_list_n++] = 0;
        rpg_list[rpg_list_n++] = 1;
        if (h->sub != RPG_NONE && h->sub != h->job) rpg_list[rpg_list_n++] = 2;
        rpg_list[rpg_list_n++] = 3;
        if (rpg_enc->flee || rpg_any_guard()) rpg_list[rpg_list_n++] = 4;
    } else if (rpg_sub == 1) {
        for (i = 0; i < 4; ++i) if (RPG_JOBS[rpg_sub_job].skills[i] != RPG_NONE) rpg_list[rpg_list_n++] = RPG_JOBS[rpg_sub_job].skills[i];
    } else if (rpg_sub == 2) {
        for (pass = 0; pass < 2; ++pass) for (i = 0; i < RPG_ITEM_N; ++i) {
            uint8_t g;
            if (!rpg.qty[i]) continue;
            g = (rpg_guard_for(i) != RPG_NONE) ? 1 : 0;
            if (pass == 0 ? g : (!g && RPG_ITEMS[i].kind < 3)) rpg_list[rpg_list_n++] = i;
        }
    } else if (rpg_act_side) {
        while (rpg_list_n < rpg_ally_n) { rpg_list[rpg_list_n] = rpg_list_n; ++rpg_list_n; }
    } else {
        for (i = 0; i < rpg_foe_n; ++i) if (rpg_foe[i].hp > 0) rpg_list[rpg_list_n++] = i;
    }
    if (rpg_cur >= rpg_list_n) rpg_cur = rpg_list_n ? (uint8_t)(rpg_list_n - 1) : 0;
}
/* The windows at the bottom: commands next to the party, or one for a submenu. */
static void rpg_open_panel(uint8_t sub) {
    if (rpg_framed == sub) return;
    rpg_framed = sub;
#if RPG_NARROW
    rpg_rule(RPG_ROWS - 6, 2);
#else
    if (sub) rpg_open(0, RPG_ROWS - 6, RPG_COLS, 6);
    else {
        rpg_open(RPG_COMMAND_COL, RPG_ROWS - 6, RPG_COMMAND_W, 6);
        rpg_open(RPG_ALLY_COL, RPG_ROWS - 6, RPG_COLS - RPG_COMMAND_W, 6);
    }
#endif
    RPG_SHADE(1, RPG_ROWS - 6, 6);
    if (sub == 1) {
        rpg_b();
        rpg_n(rpg.hero[rpg_ally[rpg_active].who].mp); rpg_s(" MP");
        rpg_tag((uint8_t)(RPG_COLS - 4 - rpg_len), RPG_ROWS - 6, rpg_buf, rpg_len);
    }
}
static void rpg_draw_battle_menu(void) {
    uint8_t r, i, first, sub = rpg_submenu(), col = sub ? 0 : RPG_COMMAND_COL, w = sub ? RPG_COLS : RPG_COMMAND_W;
    if (rpg_active != RPG_NONE) rpg_build_battle_list(); else rpg_list_n = 0;
    rpg_open_panel(sub);
    first = (rpg_cur >= RPG_PANEL_ROWS) ? (uint8_t)(rpg_cur - RPG_PANEL_ROWS + 1) : 0;
    for (r = 0; r < RPG_PANEL_ROWS; ++r) {
        rpg_b();
        i = (uint8_t)(first + r);
        if (i < rpg_list_n) {
            uint8_t v = rpg_list[i];
            const RpgHero *h = &rpg.hero[rpg_ally[rpg_active].who];
            rpg_ch((char)(i == rpg_cur ? RPG_CURSOR : ' '));
            if (rpg_sub == 0) {
                if (v == 0) rpg_s("FIGHT");
                else if (v == 1) rpg_s(RPG_JOBS[h->job].cmd);
                else if (v == 2) rpg_s(RPG_JOBS[h->sub].cmd);
                else if (v == 3) rpg_s("ITEM");
                else rpg_s("FLEE");
            } else if (rpg_sub == 1) {
                if (h->jp[rpg_sub_job] >= RPG_SKILLS[v].jp) {
                    rpg_s(RPG_SKILLS[v].name);
                    rpg_pad(RPG_NARROW ? 14 : 20); rpg_nr(RPG_SKILLS[v].mp, 3); rpg_s(" MP");
                }
                else { rpg_s("NEED "); rpg_n(RPG_SKILLS[v].jp); rpg_s("JP"); }
            }
            else if (rpg_sub == 2) { rpg_s(RPG_ITEMS[v].name); rpg_pad(RPG_NARROW ? 15 : 20); rpg_ch('X'); rpg_n(rpg.qty[v]); }
            else if (rpg_act_side) {
                h = &rpg.hero[rpg_ally[v].who];
                rpg_s(RPG_PARTY[rpg_ally[v].who].name);
                rpg_pad(RPG_NARROW ? 10 : 14);
                rpg_s("HP"); rpg_nr(h->hp, 4); rpg_ch('/'); rpg_n(rpg_ally[v].st[RPG_MAXHP]);
            }
            else rpg_s(RPG_FOES[rpg_foe[v].def].name);
        }
        RPG_INK(i < rpg_list_n && i == rpg_cur);
        rpg_out((uint8_t)(col + RPG_IN), (uint8_t)(RPG_ROWS - 5 + r), (uint8_t)(w - 2 * RPG_IN));
        RPG_INK(0);
    }
#if !RPG_NARROW
    rpg_b();
    rpg_ch((char)(first + RPG_PANEL_ROWS < rpg_list_n ? RPG_MORE : 8));
    RPG_PRINT((uint8_t)(col + w - 2), RPG_ROWS - 1, rpg_buf);
#endif
    if (!sub) for (i = 0; i < RPG_PANEL_ROWS; ++i) {
        if (i < rpg_ally_n) rpg_draw_ally(i);
        else { rpg_b(); rpg_out(RPG_ALLY_COL + RPG_IN, (uint8_t)(RPG_ROWS - 5 + i), RPG_ALLY_W); }
    }
}
static void rpg_battle_sprites(void) {
    uint8_t i, n;
    int16_t x, y, base = ((int16_t)(RPG_ROWS - 6) << 3) - 20;
    RPG_OAM_BEGIN();
    for (i = 0; i < rpg_foe_n; ++i) {
        const RpgFoeDef *f = &RPG_FOES[rpg_foe[i].def];
        if (rpg_foe[i].hp <= 0 || (rpg_foe[i].flash & 2)) continue;
        if (rpg_active != RPG_NONE && rpg_sub == 3 && !rpg_act_side && rpg_list[rpg_cur] == i && (rpg_blink & 8)) continue;
        n = (uint8_t)(rpg_foe_n - 1 - i);
        x = RPG_NARROW ? (int16_t)(8 + (int16_t)n * 16) : (int16_t)(24 + (int16_t)n * 20);
        y = (int16_t)(base - (int16_t)n * 15 - (rpg_foe_n == 1 ? 16 : 0));
        if (!f->is16) y = (int16_t)(y + 8);
        RPG_SPRITE(x, y, f->tile, f->is16, f->pal);
    }
    for (i = 0; i < rpg_ally_n; ++i) {
        const RpgHeroDef *p = &RPG_PARTY[rpg_ally[i].who];
        if (rpg.hero[rpg_ally[i].who].hp <= 0 || (rpg_ally[i].flash & 2)) continue;
        n = (uint8_t)(rpg_ally_n - 1 - i);
        x = (int16_t)(((int16_t)RPG_COLS << 3) - (RPG_NARROW ? 26 : 40) - (int16_t)n * (RPG_NARROW ? 10 : 12) - (rpg_active == i ? 8 : 0));
        y = (int16_t)(base - (int16_t)n * 15 - (rpg_ally_n == 1 ? 16 : 0));
        if (!p->is16) y = (int16_t)(y + 8);
        if (rpg_phase == 1 && ((rpg_blink + i * 5) & 8)) y = (int16_t)(y - 5); /* hooray */
        RPG_SPRITE(x, y, p->tile, p->is16, p->pal);
    }
    RPG_OAM_END();
}
static void rpg_break_guard(uint8_t i) {
    rpg_foe[i].guarded = 0;
    rpg_foe[i].atb = -4000;
    rpg_foe[i].flash = 24;
    rpg_tip = 0;
    rpg_b();
    rpg_s(RPG_FOES[rpg_foe[i].def].brk);
    rpg_log();
}
RPG_FAR static void rpg_start_battle(int16_t id) {
    uint8_t i, c;
    rpg_enc = &RPG_ENCS[id];
    rpg_enc_dialog = rpg_enc->dialog;
    rpg_foe_n = rpg_enc->n;
    for (i = 0; i < rpg_foe_n; ++i) {
        const RpgFoeDef *f = &RPG_FOES[rpg_enc->foes[i]];
        rpg_foe[i].def = rpg_enc->foes[i];
        rpg_foe[i].hp = rpg_foe_hp(f);
        rpg_foe[i].hits = 0;
        rpg_foe[i].atb = (int16_t)(rpg_rnd(35) * 100);
        rpg_foe[i].slow = 0;
        rpg_foe[i].flash = 0;
        rpg_foe[i].guarded = (f->guard_item != RPG_NONE || f->guard_flag >= 0) ? 1 : 0;
    }
    rpg_ally_n = 0;
    for (i = 0; i < RPG_PARTY_N && rpg_ally_n < RPG_SQUAD; ++i) {
        RpgAlly *a = &rpg_ally[rpg_ally_n];
        if (!rpg.hero[i].on) continue;
        a->who = i;
        for (c = 0; c < 5; ++c) a->st[c] = rpg_stat(i, c);
        rpg_heal(i, 0, 0);
        a->atb = (int16_t)(2500 + (int16_t)rpg_ally_n * 1400);
        a->haste = 0;
        a->flash = 0;
        a->bar = 0;
        ++rpg_ally_n;
    }
    rpg_mode = RPG_BATTLE;
    rpg_active = RPG_NONE;
    rpg_sub = 0;
    rpg_cur = 0;
    rpg_phase = 0;
    rpg_wait = 40;
    rpg_say_n = 0;
    RPG_OAM_BEGIN(); RPG_OAM_END();
    RPG_CLEAR();
    rpg_framed = RPG_NONE;
    rpg_open_log();
    rpg_b();
    if (rpg_foe_n == 1) { rpg_s(RPG_FOES[rpg_foe[0].def].name); rpg_s(" BLOCKS THE WAY!"); }
    else RPG_SAY_BATTLE_START();
    rpg_log();
    for (i = 0; i < rpg_foe_n; ++i) {
        int16_t gf = RPG_FOES[rpg_foe[i].def].guard_flag;
        if (gf >= 0 && rpg_flag(gf)) rpg_break_guard(i);
    }
    rpg_draw_battle_menu();
    rpg_battle_sprites();
    if (rpg_enc->music >= 0) RPG_MUSIC(rpg_enc->music);
    RPG_BEEP();
}
static void rpg_win_battle(void) {
    uint16_t xp = 0, jp = 0, gold = 0;
    uint8_t i, k;
    for (i = 0; i < rpg_foe_n; ++i) {
        const RpgFoeDef *f = &RPG_FOES[rpg_foe[i].def];
        xp = (uint16_t)(xp + rpg_foe_xp(f)); jp = (uint16_t)(jp + f->jp); gold = (uint16_t)(gold + f->gold);
    }
    rpg_phase = 1;
    rpg_active = RPG_NONE;
    rpg_note_n = 0;
    rpg_won_xp = xp; rpg_won_jp = jp; rpg_won_gold = gold;
    rpg_add_gold((int16_t)gold);
    for (i = 0; i < rpg_ally_n; ++i) {
        uint8_t who = rpg_ally[i].who, old, up = 0;
        RpgHero *h = &rpg.hero[who];
        uint16_t v;
        if (h->hp <= 0) h->hp = 1;
        rpg_was[i] = h->level;
        h->xp = (uint16_t)(h->xp + xp);
        old = h->jp[h->job];
        v = (uint16_t)(old + jp);
        h->jp[h->job] = (v > 250) ? 250 : (uint8_t)v;
        for (k = 0; k < 4; ++k) {
            uint8_t s = RPG_JOBS[h->job].skills[k];
            if (s != RPG_NONE && RPG_SKILLS[s].jp > old && RPG_SKILLS[s].jp <= h->jp[h->job]) rpg_note(9, who, s);
        }
        if (h->sub != RPG_NONE && h->sub != h->job && jp > 0) {
            v = (uint16_t)((jp * 3) / 10);
            v = (uint16_t)(h->jp[h->sub] + (v ? v : 1));
            h->jp[h->sub] = (v > 250) ? 250 : (uint8_t)v;
        }
        while (h->xp >= h->next_xp && h->level < 99) {
            h->xp = (uint16_t)(h->xp - h->next_xp);
            ++h->level;
            if (h->next_xp < 20000) h->next_xp = (uint16_t)(h->next_xp + (h->next_xp >> 2) + (h->next_xp >> 3) + h->next_xp / 200);
            up = 1;
        }
        if (up) rpg_heal(who, 9999, 9999);
    }
    rpg_set_flag(rpg_enc->flag);
    if (rpg_enc->item >= 0 && rpg.qty[rpg_enc->item] < 99) { ++rpg.qty[rpg_enc->item]; rpg_note(2, (uint8_t)rpg_enc->item, 0); }
    if (rpg_enc->job >= 0 && !rpg.job_on[rpg_enc->job]) { rpg.job_on[rpg_enc->job] = 1; rpg_note(0, (uint8_t)rpg_enc->job, 0); }
    rpg_draw_battle_menu();
    rpg_tip = 0;
    rpg_b();
    rpg_s("VICTORY!  PRESS " RPG_BTN_A);
    rpg_log();
    RPG_MUSIC(RETRO_VICTORY_MUSIC);
}
static void rpg_check_battle(void) {
    uint8_t i;
    if (rpg_phase) return;
    if (rpg_foe_alive() == RPG_NONE) { rpg_win_battle(); return; }
    for (i = 0; i < rpg_ally_n; ++i) if (rpg.hero[rpg_ally[i].who].hp > 0) return;
    rpg_phase = 2;
    rpg_active = RPG_NONE;
    rpg_draw_battle_menu();
    rpg_b();
    RPG_SAY_BATTLE_LOST(); rpg_s(" PRESS " RPG_BTN_A);
    rpg_log();
}
static int16_t rpg_hit_foe(uint8_t i, int16_t dmg) {
    RpgFoe *f = &rpg_foe[i];
    if (f->guarded) {
        const RpgFoeDef *t = &RPG_FOES[f->def];
        uint8_t ready = (t->guard_item != RPG_NONE && rpg.qty[t->guard_item]) ? 1 : 0;
        dmg = 1;
        rpg_tip = t->hint;
        /* A friend speaks up on the first useless hit, and again now and then. */
        if ((f->hits & 3) == 0) {
            rpg_say_line = ready ? t->help : t->lack;
            rpg_say_n = ready ? t->help_n : t->lack_n;
        }
        ++f->hits;
    }
    f->hp = (int16_t)(f->hp - dmg);
    if (f->hp < 0) f->hp = 0;
    f->flash = 16;
    return dmg;
}
static void rpg_hit_ally(uint8_t i, int16_t dmg) {
    RpgHero *h = &rpg.hero[rpg_ally[i].who];
    h->hp = (int16_t)(h->hp - dmg);
    if (h->hp <= 0) {
        h->hp = 0;
        rpg_ally[i].atb = 0;
        rpg_ally[i].bar = 0;
        if (rpg_active == i) { rpg_active = RPG_NONE; rpg_draw_battle_menu(); }
    }
    rpg_ally[i].flash = 16;
    rpg_draw_ally(i);
}
static void rpg_skill_on_ally(const RpgSkillDef *s, uint8_t i, int16_t atk) {
    uint8_t who = rpg_ally[i].who;
    RpgHero *h = &rpg.hero[who];
    if (s->kind == 3) {
        if (h->hp < 0) h->hp = 0;
        h->hp = (int16_t)((rpg_ally[i].st[RPG_MAXHP] >> 1) + s->power);
        rpg_heal(who, 0, 0);
    } else if (h->hp > 0) {
        if (s->kind == 4) rpg_ally[i].haste = 1;
        else rpg_heal(who, (int16_t)(s->power + (atk * 3) / 5), 0);
    }
    rpg_draw_ally(i);
}
/* The active hero does rpg_act (0 fight, 1 skill, 2 item) to `target`. */
static void rpg_do_action(uint8_t target) {
    uint8_t me = rpg_active, i;
    RpgAlly *a = &rpg_ally[me];
    RpgHero *h = &rpg.hero[a->who];
    int16_t atk = a->st[RPG_ATK], dmg = 0;
    RPG_BEEP();
    a->atb = 0;
    a->bar = 0;
    rpg_active = RPG_NONE;
    rpg_sub = 0;
    rpg_wait = 36;
    if (rpg_act == 0) {
        uint8_t crit = (rpg_rnd(100) < 11) ? 1 : 0;
        dmg = (int16_t)(atk * 2 - rpg_foe_def(&RPG_FOES[rpg_foe[target].def]) + (int16_t)rpg_rnd(5));
        if (dmg < 2) dmg = 2;
        if (crit) dmg = (int16_t)(dmg + (dmg >> 1) + dmg / 20);
        dmg = rpg_hit_foe(target, dmg);
        rpg_b();
        rpg_s(RPG_PARTY[a->who].name);
        rpg_ch(' ');
        if (crit) rpg_s("CRITS"); else rpg_s(RPG_PARTY[a->who].hits);
        rpg_ch(' ');
        rpg_s(RPG_FOES[rpg_foe[target].def].name);
        rpg_s(" FOR "); rpg_n(dmg); rpg_s("!");
    } else if (rpg_act == 2) {
        const RpgItemDef *it = &RPG_ITEMS[rpg_act_id];
        uint8_t g = rpg_guard_for(rpg_act_id);
        if (g != RPG_NONE) {
            rpg_break_guard(g);
            rpg_draw_ally(me);
            rpg_draw_battle_menu();
            return;
        }
        --rpg.qty[rpg_act_id];
        i = rpg_ally[target].who;
        if (it->kind == 0) { if (rpg.hero[i].hp > 0) rpg_heal(i, (int16_t)it->power, 0); }
        else if (it->kind == 1) rpg_heal(i, 0, (int16_t)it->power);
        else if (rpg.hero[i].hp <= 0) { rpg.hero[i].hp = (int16_t)it->power; rpg_heal(i, 0, 0); }
        rpg_draw_ally(target);
        rpg_b();
        rpg_s(RPG_PARTY[a->who].name); rpg_s(" USED "); rpg_s(it->name); rpg_s(" ON "); rpg_s(RPG_PARTY[i].name); rpg_s("!");
    } else {
        const RpgSkillDef *s = &RPG_SKILLS[rpg_act_id];
        h->mp = (int16_t)(h->mp - s->mp);
        for (i = 0; i < rpg_ally_n; ++i)
            if (s->target == 3 || (s->target == 2 && i == target) || (s->target == 4 && i == me)) rpg_skill_on_ally(s, i, atk);
        for (i = 0; i < rpg_foe_n; ++i) {
            int16_t def;
            if (rpg_foe[i].hp <= 0 || !(s->target == 1 || (s->target == 0 && i == target))) continue;
            def = rpg_foe_def(&RPG_FOES[rpg_foe[i].def]);
            if (s->kind == 5) { rpg_foe[i].slow = 1; rpg_foe[i].flash = 16; continue; }
            if (s->kind == 6) {
                dmg = (int16_t)((atk * 6) / 5 + (s->power * 2) / 5 - def);
                if (dmg < 2) dmg = 2;
                rpg_note_gold = (uint16_t)((RPG_FOES[rpg_foe[i].def].gold * 3) / 5);
                if (rpg_note_gold < 5) rpg_note_gold = 5;
                rpg_add_gold((int16_t)rpg_note_gold);
            } else if (s->kind == 1) dmg = (int16_t)(s->power + (atk * 3) / 2 - (def >> 1) + (int16_t)rpg_rnd(5));
            else dmg = (int16_t)(s->power + (atk * 9) / 5 - (def * 9) / 10 + (int16_t)rpg_rnd(5));
            if (dmg < 3 && s->kind != 6) dmg = 3;
            dmg = rpg_hit_foe(i, dmg);
            if (s->kind == 7) rpg_heal(a->who, (int16_t)(dmg > 4 ? dmg >> 1 : 2), 0);
        }
        rpg_b();
        rpg_s(RPG_PARTY[a->who].name); rpg_s(" USED "); rpg_s(s->name);
        if (s->kind == 6) { rpg_s(" FOR "); rpg_n((int16_t)rpg_note_gold); rpg_ch('G'); }
        else if (dmg > 0) { rpg_s(" FOR "); rpg_n(dmg); }
        rpg_ch('!');
    }
    if (rpg_tip) {
        rpg_b();
        rpg_n(dmg); rpg_s(" DAMAGE! "); rpg_s(rpg_tip);
        rpg_tip = 0;
        rpg_wait = 80;
    }
    rpg_log();
    rpg_draw_ally(me);
    rpg_draw_battle_menu();
    rpg_check_battle();
}
static void rpg_foe_act(uint8_t i) {
    const RpgFoeDef *f = &RPG_FOES[rpg_foe[i].def];
    const RpgSkillDef *s = 0;
    int16_t dmg = 0, atk = rpg_foe_atk(f), def;
    uint8_t k, n = 0, pick, alive = 0, aoe;
    rpg_foe[i].atb = 0;
    rpg_wait = 36;
    for (k = 0; k < 4; ++k) if (f->skills[k] != RPG_NONE) ++n;
    if (n > 0 && rpg_rnd(100) < 38) s = &RPG_SKILLS[f->skills[rpg_rnd(n)]];
    aoe = (s != 0 && (s->target == 1 || s->target == 3)) ? 1 : 0;
    for (k = 0; k < rpg_ally_n; ++k) if (rpg.hero[rpg_ally[k].who].hp > 0) ++alive;
    if (!alive) return;
    pick = (uint8_t)rpg_rnd(alive);
    rpg_b();
    rpg_s(f->name);
    for (k = 0; k < rpg_ally_n; ++k) {
        if (rpg.hero[rpg_ally[k].who].hp <= 0) continue;
        if (!aoe) { if (pick > 0) { --pick; continue; } }
        def = rpg_ally[k].st[RPG_DEF];
        if (aoe) dmg = (int16_t)((((atk * 5) / 4 + (s->power * 9) / 20 - (def * 13) / 20) * 39) / 50);
        else if (s) dmg = (int16_t)((atk * 7) / 5 + (s->power * 11) / 20 - (def * 7) / 10);
        else dmg = (int16_t)(atk * 2 - def + (int16_t)rpg_rnd(4));
        if (dmg < (s ? 2 : 1)) dmg = s ? 2 : 1;
        if (rpg_foe[i].guarded) dmg = (int16_t)((dmg * 8) / 5);
        if (!aoe) {
            if (s) { rpg_s(" USES "); rpg_s(s->name); rpg_s(" ON "); } else rpg_s(" HITS ");
            rpg_s(RPG_PARTY[rpg_ally[k].who].name);
            rpg_s(" FOR "); rpg_n(dmg); rpg_ch('!');
            rpg_log();
            rpg_hit_ally(k, dmg);
            break;
        }
        rpg_hit_ally(k, dmg);
    }
    if (aoe) {
        rpg_b();
        RPG_SAY_PARTY_HIT(f->name, s->name);
        rpg_log();
    }
    RPG_BEEP();
    rpg_check_battle();
}
static void rpg_msg(const char *t) { rpg_b(); rpg_s(t); rpg_log(); RPG_BEEP(); }
static void rpg_battle_pick(void) {
    uint8_t v = rpg_list[rpg_cur];
    const RpgHero *h = &rpg.hero[rpg_ally[rpg_active].who];
    if (rpg_sub == 0) {
        if (v == 4) {
            if (rpg_any_guard() || rpg_rnd(100) < 78) { RPG_BEEP(); rpg_goto(RPG_GO_OVER, 0); return; }
            rpg_ally[rpg_active].atb = 0;
            rpg_ally[rpg_active].bar = 0;
            v = rpg_active;
            rpg_active = RPG_NONE;
            rpg_draw_ally(v);
            rpg_msg("COULD NOT ESCAPE!");
        } else if (v == 0) { rpg_act = 0; rpg_act_side = 0; rpg_sub = 3; }
        else if (v == 3) {
            rpg_sub = 2;
            rpg_build_battle_list();
            if (!rpg_list_n) { rpg_sub = 0; rpg_msg("NO ITEMS TO USE!"); }
        } else { rpg_sub_job = (v == 1) ? h->job : h->sub; rpg_sub = 1; }
        rpg_cur = 0;
    } else if (rpg_sub == 1) {
        const RpgSkillDef *s = &RPG_SKILLS[v];
        if (h->jp[rpg_sub_job] < s->jp) { rpg_msg("WIN MORE BATTLES TO LEARN THAT!"); return; }
        if (h->mp < s->mp) { rpg_msg("NOT ENOUGH MP!"); return; }
        rpg_act = 1;
        rpg_act_id = v;
        if (s->target == 1 || s->target >= 3) { rpg_do_action(0); return; }
        rpg_act_side = (s->target == 2) ? 1 : 0;
        rpg_sub = 3;
        rpg_cur = rpg_act_side ? rpg_active : 0;
    } else if (rpg_sub == 2) {
        rpg_act = 2;
        rpg_act_id = v;
        rpg_act_side = 1;
        if (rpg_guard_for(v) != RPG_NONE) { rpg_do_action(0); return; }
        rpg_sub = 3;
        rpg_cur = rpg_active;
    } else { rpg_do_action(v); return; }
    rpg_draw_battle_menu();
}
RPG_FAR static void rpg_battle_frame(uint16_t pressed) {
    uint8_t i, bar;
    ++rpg_blink;
    for (i = 0; i < rpg_foe_n; ++i) if (rpg_foe[i].flash) --rpg_foe[i].flash;
    for (i = 0; i < rpg_ally_n; ++i) if (rpg_ally[i].flash) --rpg_ally[i].flash;
    if (rpg_phase != 3) rpg_battle_sprites();
    if (rpg_phase) {
        if (rpg_wait) { --rpg_wait; return; }
        if (pressed & (RPG_A | RPG_START)) {
            if (rpg_phase == 1) rpg_goto(RPG_GO_WIN, 0);
            else if (rpg_phase == 3) rpg_goto(RPG_GO_OVER, 1);
            else rpg_goto(RPG_GO_LOSE, 0);
        }
        return;
    }
    if (rpg_wait) --rpg_wait;
    else if (rpg_say_n) { rpg_goto(RPG_GO_SAY, 0); return; }
    else if (rpg_active == RPG_NONE || rpg_sub == 0) {
        /* Gauges fill at the web preview's pace, and wait while a submenu is open. */
        for (i = 0; i < rpg_ally_n; ++i) {
            RpgAlly *a = &rpg_ally[i];
            int16_t add;
            if (rpg.hero[a->who].hp <= 0 || a->atb >= RPG_ATB_FULL) continue;
            add = (int16_t)((a->st[RPG_SPD] + 5) * 10);
            if (a->haste) add = (int16_t)(add + (add >> 1));
            a->atb = (int16_t)(a->atb + add);
            bar = (a->atb >= RPG_ATB_FULL) ? RPG_BAR_FULL : (uint8_t)(a->atb / (RPG_ATB_FULL / RPG_BAR_FULL));
            if (bar >= RPG_BAR_FULL && a->atb < RPG_ATB_FULL) bar = RPG_BAR_FULL - 1;
            if (bar != a->bar) { a->bar = bar; rpg_draw_gauge(i); }
        }
        for (i = 0; i < rpg_foe_n; ++i) {
            int16_t add;
            if (rpg_foe[i].hp <= 0) continue;
            add = (int16_t)(((RPG_FOES[rpg_foe[i].def].spd + 3) * 37) / 5);
            if (rpg_foe[i].slow) add >>= 1;
            if (rpg_foe[i].atb < RPG_ATB_FULL) rpg_foe[i].atb = (int16_t)(rpg_foe[i].atb + add);
            if (rpg_foe[i].atb >= RPG_ATB_FULL) { rpg_foe_act(i); break; }
        }
        if (rpg_phase) return;
    }
    if (rpg_active == RPG_NONE) {
        for (i = 0; i < rpg_ally_n; ++i) {
            if (rpg.hero[rpg_ally[i].who].hp <= 0 || rpg_ally[i].atb < RPG_ATB_FULL) continue;
            rpg_active = i;
            rpg_sub = 0;
            rpg_cur = 0;
            rpg_draw_ally(i);
            rpg_draw_battle_menu();
            break;
        }
        return;
    }
    if (pressed & (RPG_UP | RPG_LEFT)) { rpg_cur = rpg_cur ? (uint8_t)(rpg_cur - 1) : (uint8_t)(rpg_list_n - 1); rpg_draw_battle_menu(); }
    else if (pressed & (RPG_DOWN | RPG_RIGHT)) { rpg_cur = (rpg_cur + 1 < rpg_list_n) ? (uint8_t)(rpg_cur + 1) : 0; rpg_draw_battle_menu(); }
    else if (pressed & (RPG_A | RPG_START)) { if (rpg_list_n) rpg_battle_pick(); }
    else if ((pressed & RPG_B) && rpg_sub) { rpg_sub = 0; rpg_cur = 0; rpg_draw_battle_menu(); }
}

/* @bank menus */
/* After the cheer: what the battle paid, and who got stronger. */
static void rpg_gain(const char *name, uint8_t i, uint8_t k) {
    rpg_s(name);
    rpg_n((int16_t)(rpg_stat(rpg_ally[i].who, k) - rpg_ally[i].st[k]));
}
RPG_FAR static void rpg_win_screen(void) {
    uint8_t i, up, row = RPG_TOP + 4 + RPG_IN;
    rpg_phase = 3;
    rpg_page();
    rpg_b(); rpg_s("VICTORY!"); RPG_INK(1); rpg_out(1, RPG_TOP + RPG_IN, RPG_COLS - 2); RPG_INK(0);
    rpg_b();
    rpg_ch('+'); rpg_n((int16_t)rpg_won_xp); rpg_s("XP +"); rpg_n((int16_t)rpg_won_jp); rpg_s("JP +"); rpg_n((int16_t)rpg_won_gold); rpg_ch('G');
    rpg_out(1, RPG_TOP + 1 + RPG_IN, RPG_COLS - 2);
#if RPG_NARROW
    rpg_rule(RPG_TOP + 2, 8);
#endif
    RPG_OAM_BEGIN();
    for (i = 0; i < rpg_ally_n; ++i) {
        uint8_t who = rpg_ally[i].who;
        const RpgHero *h = &rpg.hero[who];
        const RpgHeroDef *p = &RPG_PARTY[who];
        RPG_SPRITE(8, (int16_t)(row << 3), p->tile, p->is16, p->pal);
        rpg_b();
        rpg_s(p->name); rpg_s(" LV"); rpg_n(h->level);
        up = (uint8_t)(h->level > rpg_was[i]);
        if (up) rpg_s(RPG_NARROW ? " UP!" : "  LEVEL UP!");
        rpg_out(4, row, RPG_COLS - 4 - RPG_IN);
        rpg_b();
        if (up) {
            rpg_gain("HP+", i, RPG_MAXHP);
            rpg_gain(" ATK+", i, RPG_ATK);
#if !RPG_NARROW
            rpg_gain(" DEF+", i, RPG_DEF);
            rpg_gain(" SPD+", i, RPG_SPD);
#endif
        } else {
            rpg_s("NEXT LV: "); rpg_n((int16_t)(h->next_xp - h->xp)); rpg_s("XP");
        }
        rpg_out(4, (uint8_t)(row + 1), RPG_COLS - 4 - RPG_IN);
        row = (uint8_t)(row + (RPG_ROWS < 24 ? 3 : 5));
    }
    RPG_OAM_END();
    RPG_PRINT(RPG_COLS - 11, RPG_ROWS - 1, " PRESS " RPG_BTN_A " ");
    RPG_BEEP();
}
/* ---- party menu and shops ---- */
#define RPG_LIST_TOP (RPG_TOP + 3 + 2 * RPG_IN)
static uint8_t rpg_nth_member(uint8_t n) {
    uint8_t i;
    for (i = 0; i < RPG_PARTY_N; ++i) if (rpg.hero[i].on) { if (n == 0) return i; --n; }
    return 0;
}
static uint8_t rpg_can_wear(uint8_t who, uint8_t item) {
    const RpgHero *h = &rpg.hero[who];
    uint16_t jobs = RPG_ITEMS[item].jobs;
    if (jobs & (uint16_t)((uint16_t)1 << h->job)) return 1;
    return (RPG_ITEMS[item].kind == 7 && h->sub != RPG_NONE && (jobs & (uint16_t)((uint16_t)1 << h->sub))) ? 1 : 0;
}
static void rpg_drop_bad_gear(uint8_t who) {
    RpgHero *h = &rpg.hero[who];
    uint8_t g;
    for (g = 0; g < 3; ++g) if (h->gear[g] != RPG_NONE && !rpg_can_wear(who, h->gear[g])) { ++rpg.qty[h->gear[g]]; h->gear[g] = RPG_NONE; }
    rpg_heal(who, 0, 0);
}
static uint8_t rpg_sell_price_ok(uint8_t i) { return (rpg.qty[i] && RPG_ITEMS[i].kind != 4 && RPG_ITEMS[i].price) ? 1 : 0; }
/* What the cursor moves over on the current menu or shop page. */
static void rpg_build_list(void) {
    uint8_t i, who = rpg_nth_member(rpg_member), pass;
    rpg_list_n = 0;
    if (rpg_mode == RPG_SHOP) {
        if (rpg_tab == 0) for (i = 0; i < RPG_SHOPS[rpg_shop].n; ++i) rpg_list[rpg_list_n++] = RPG_SHOPS[rpg_shop].items[i];
        else for (i = 0; i < RPG_ITEM_N; ++i) if (rpg_sell_price_ok(i)) rpg_list[rpg_list_n++] = i;
    } else if (rpg_tab == 1 && rpg_stage == 1) {
        for (i = 0; i < RPG_JOB_N; ++i) if (rpg.job_on[i]) rpg_list[rpg_list_n++] = i;
    } else if (rpg_tab == 2 && rpg_stage == 1) {
        for (i = 0; i < 3; ++i) rpg_list[rpg_list_n++] = i;
    } else if (rpg_tab == 2 && rpg_stage == 2) {
        for (pass = 0; pass < 2; ++pass) for (i = 0; i < RPG_ITEM_N; ++i)
            if (rpg.qty[i] && RPG_ITEMS[i].kind == rpg_slot + 5 && rpg_can_wear(who, i) != pass) rpg_list[rpg_list_n++] = i;
        if (rpg.hero[who].gear[rpg_slot] != RPG_NONE) rpg_list[rpg_list_n++] = RPG_NONE;
    } else if (rpg_tab == 3 && rpg_stage == 0) {
        for (i = 0; i < RPG_ITEM_N; ++i) if (rpg.qty[i] && RPG_ITEMS[i].kind < 5) rpg_list[rpg_list_n++] = i;
    } else {
        for (i = 0; i < RPG_PARTY_N; ++i) if (rpg.hero[i].on) rpg_list[rpg_list_n++] = i;
    }
    if (rpg_cur >= rpg_list_n) rpg_cur = rpg_list_n ? (uint8_t)(rpg_list_n - 1) : 0;
}
static void rpg_gear_stats(uint8_t i) {
    static const char * const tag[5] = { "HP", "MP", "ATK", "DEF", "SPD" };
    uint8_t k;
    for (k = 0; k < 5; ++k) if (RPG_ITEMS[i].st[k]) {
        rpg_s(tag[k]); rpg_ch(RPG_ITEMS[i].st[k] > 0 ? '+' : '-');
        rpg_n(RPG_ITEMS[i].st[k] > 0 ? RPG_ITEMS[i].st[k] : (int16_t)(-RPG_ITEMS[i].st[k]));
        rpg_ch(' ');
    }
}
/* Two lines under the list about whatever the cursor is on. */
static void rpg_describe(void) {
    uint8_t v = rpg_list_n ? rpg_list[rpg_cur] : RPG_NONE, k, w = RPG_COLS - 2;
    uint8_t who = rpg_nth_member(rpg_member);
    uint8_t items = (rpg_mode == RPG_SHOP || (rpg_tab == 2 && rpg_stage == 2) || (rpg_tab == 3 && rpg_stage == 0)) ? 1 : 0;
    rpg_b();
    if (items) {
        if (v != RPG_NONE) {
            if (RPG_ITEMS[v].kind >= 5) rpg_gear_stats(v);
            else if (RPG_ITEMS[v].kind == 0) { rpg_s("HEALS "); rpg_n((int16_t)RPG_ITEMS[v].power); rpg_s(" HP"); }
            else if (RPG_ITEMS[v].kind == 1) { rpg_s("RESTORES "); rpg_n((int16_t)RPG_ITEMS[v].power); rpg_s(" MP"); }
            else if (RPG_ITEMS[v].kind == 2) rpg_s("BRINGS BACK A K.O. FRIEND");
            else if (RPG_ITEMS[v].kind == 3) rpg_s("RESTS THE WHOLE PARTY");
            else if (RPG_ITEMS[v].disk != RPG_NONE) rpg_s(RPG_BTN_A ": PLAY IT");
            else rpg_s("SAVE IT FOR THE RIGHT MOMENT");
            if (RPG_NARROW && rpg_mode == RPG_SHOP) { rpg_s(" (YOU HAVE "); rpg_n(rpg.qty[v]); rpg_ch(')'); }
        } else if (!rpg_list_n) rpg_s("NOTHING HERE YET");
    } else if (rpg_tab == 1 && rpg_stage == 1 && rpg_list_n) {
        rpg_s(RPG_JOBS[v].cmd); rpg_s(": ");
        for (k = 0; k < 4; ++k) if (RPG_JOBS[v].skills[k] != RPG_NONE) { rpg_s(RPG_SKILLS[RPG_JOBS[v].skills[k]].name); rpg_ch(' '); }
        rpg_s(" JP "); rpg_n(rpg.hero[who].jp[v]);
    } else if (v != RPG_NONE && rpg_list_n) {
        if (!(rpg_tab == 2 && rpg_stage == 1)) who = v;
        if (RPG_NARROW) { rpg_s("MP "); rpg_n(rpg.hero[who].mp); rpg_ch(' '); }
        rpg_s("ATK "); rpg_n(rpg_stat(who, RPG_ATK)); rpg_s(" DEF "); rpg_n(rpg_stat(who, RPG_DEF));
        rpg_s(" SPD "); rpg_n(rpg_stat(who, RPG_SPD));
        rpg_s(" NEXT "); rpg_n((int16_t)(rpg.hero[who].next_xp - rpg.hero[who].xp));
    }
    rpg_wrap(1, RPG_ROWS - 4, w, 3, rpg_buf);
}
static void rpg_draw_menu(void) {
    static const char * const tabs[4] = { "PARTY", "JOBS", "GEAR", "ITEMS" };
#if RPG_NARROW
    static const char * const slots[3] = { "WP ", "AR ", "EX " };
#else
    static const char * const slots[3] = { "WEAPON ", "ARMOR  ", "EXTRA  " };
#endif
    uint8_t r, i, first, rows = RPG_LIST_ROWS, who = rpg_nth_member(rpg_member);
    rpg_build_list();
    rpg_b();
    if (rpg_mode == RPG_SHOP) rpg_s(RPG_SHOPS[rpg_shop].name);
    else if (RPG_NARROW) { rpg_s("< "); rpg_s(tabs[rpg_tab]); rpg_s(" >"); }
    else for (i = 0; i < 4; ++i) { rpg_ch((char)(i == rpg_tab ? RPG_CURSOR : ' ')); rpg_s(tabs[i]); }
    rpg_out(1, RPG_TOP + RPG_IN, RPG_COLS - 2);
    rpg_b();
    if (rpg_mode == RPG_SHOP) {
        rpg_ch((char)(rpg_tab ? ' ' : RPG_CURSOR)); rpg_s("BUY ");
        rpg_ch((char)(rpg_tab ? RPG_CURSOR : ' ')); rpg_s("SELL  ");
         rpg_s(RPG_NARROW ? "G" : "GOLD "); rpg_n((int16_t)rpg.gold); }
    else if (rpg_stage && rpg_tab == 1) { rpg_s(RPG_PARTY[who].name); 
        rpg_ch(' '); rpg_ch((char)(rpg_slot ? ' ' : RPG_CURSOR)); rpg_s("MAIN ");
        rpg_ch((char)(rpg_slot ? RPG_CURSOR : ' ')); rpg_s("SUB");
    }
    else if (rpg_stage && rpg_tab == 2) rpg_s(RPG_PARTY[who].name);
    else if (rpg_stage) rpg_s("USE ON WHOM?");
    else { rpg_s(" GOLD "); rpg_n((int16_t)rpg.gold); }
    rpg_out(1, RPG_TOP + 2, RPG_COLS - 2);
    first = (rpg_cur >= rows) ? (uint8_t)(rpg_cur - rows + 1) : 0;
    for (r = 0; r < rows; ++r) {
        rpg_b();
        i = (uint8_t)(first + r);
        if (i < rpg_list_n) {
            uint8_t v = rpg_list[i];
            rpg_ch((char)(i == rpg_cur ? RPG_CURSOR : ' '));
            if (rpg_mode == RPG_SHOP) {
                rpg_s(RPG_ITEMS[v].name); rpg_pad(RPG_NARROW ? 14 : 18);
                rpg_nr((int16_t)(rpg_tab ? (RPG_ITEMS[v].price > 10 ? RPG_ITEMS[v].price >> 1 : 5) : RPG_ITEMS[v].price), 4);
                if (!RPG_NARROW) { rpg_s("G X"); rpg_n(rpg.qty[v]); }
            } else if (rpg_tab == 1 && rpg_stage == 1) {
                rpg_s(RPG_JOBS[v].name); rpg_pad(14);
                if (rpg.hero[who].job == v) rpg_s("MAIN"); else if (rpg.hero[who].sub == v) rpg_s("SUB");
            } else if (rpg_tab == 2 && rpg_stage == 1) {
                rpg_s(slots[v]);
                if (rpg.hero[who].gear[v] == RPG_NONE) rpg_ch('-');
                else rpg_s(RPG_ITEMS[rpg.hero[who].gear[v]].name);
            } else if (rpg_tab == 2 && rpg_stage == 2) {
                if (v == RPG_NONE) rpg_s("TAKE OFF");
                else { rpg_s(RPG_ITEMS[v].name); if (!rpg_can_wear(who, v)) { rpg_pad(RPG_NARROW ? 17 : 18); rpg_s(RPG_NARROW ? "!" : "OTHER JOB"); } }
            } else if (rpg_tab == 3 && rpg_stage == 0) {
                rpg_s(RPG_ITEMS[v].name); rpg_pad(RPG_NARROW ? 15 : 18); rpg_ch('X'); rpg_n(rpg.qty[v]);
            } else {
                rpg_s(RPG_PARTY[v].name); rpg_pad(9);
                if (!RPG_NARROW || rpg_tab != 1) { rpg_s("LV"); rpg_n(rpg.hero[v].level); rpg_pad(RPG_NARROW ? 13 : 14); }
                if (rpg_tab == 1) rpg_s(RPG_JOBS[rpg.hero[v].job].name);
                else { rpg_s("HP"); rpg_nr(rpg.hero[v].hp, 3); if (!RPG_NARROW) { rpg_s(" MP"); rpg_nr(rpg.hero[v].mp, 3); } }
            }
        }
        RPG_INK(i < rpg_list_n && i == rpg_cur);
        RPG_BIG(RPG_LIST_STEP - 1);
        rpg_out(1, (uint8_t)(RPG_LIST_TOP + r * RPG_LIST_STEP), RPG_COLS - 2);
        RPG_BIG(0);
        RPG_INK(0);
    }
#if !RPG_NARROW
    rpg_b();
    rpg_ch((char)(first + rows < rpg_list_n ? RPG_MORE : 8));
    RPG_PRINT(RPG_COLS - 2, RPG_ROWS - 6, rpg_buf);
#endif
    rpg_describe();
}
static void rpg_menu_frames(void) {
#if RPG_NARROW
    rpg_rule(RPG_TOP + 1, 8);
    rpg_rule(RPG_ROWS - 5, 2);
    RPG_PRINT(1, RPG_ROWS - 1, RPG_BTN_A " PICK  " RPG_BTN_B " BACK");
#else
    rpg_panel(0, RPG_TOP, RPG_COLS, 4);
    rpg_panel(0, RPG_TOP + 4, RPG_COLS, RPG_ROWS - RPG_TOP - 9);
    rpg_panel(0, RPG_ROWS - 5, RPG_COLS, 5);
    RPG_PRINT(2, RPG_ROWS - 1, " L/R PAGE  " RPG_BTN_A " PICK  " RPG_BTN_B " BACK ");
#endif
    RPG_SHADE(0, RPG_TOP, RPG_ROWS - RPG_TOP);
    RPG_SHADE(1, 0, 0);
}
static void rpg_menu_say(const char *a, const char *b) {
    rpg_draw_menu();
    rpg_b(); rpg_s(a); rpg_s(b);
    rpg_wrap(1, RPG_ROWS - 4, RPG_COLS - 2, 3, rpg_buf);
    RPG_BEEP();
}
RPG_FAR static void rpg_open_screen(uint8_t mode) {
    rpg_mode = mode;
    rpg_tab = 0;
    rpg_stage = 0;
    rpg_member = 0;
    rpg_slot = 0;
    rpg_cur = 0;
    RPG_OAM_BEGIN(); RPG_OAM_END();
    RPG_CLEAR();
    rpg_menu_frames();
    rpg_draw_menu();
    RPG_BEEP();
}
static void rpg_shop_pick(void) {
    uint8_t v = rpg_list[rpg_cur];
    uint16_t price = RPG_ITEMS[v].price;
    if (rpg_tab == 0) {
        if (price == 0) price = 20;
        if (rpg.gold < price) { rpg_menu_say("NOT ENOUGH GOLD FOR ", RPG_ITEMS[v].name); return; }
        if (rpg.qty[v] >= 99) return;
        rpg.gold = (uint16_t)(rpg.gold - price);
        ++rpg.qty[v];
        rpg_menu_say("BOUGHT ", RPG_ITEMS[v].name);
    } else {
        --rpg.qty[v];
        rpg_add_gold((int16_t)(price > 10 ? price >> 1 : 5));
        rpg_menu_say("SOLD ", RPG_ITEMS[v].name);
    }
}
static void rpg_menu_pick(void) {
    uint8_t v = rpg_list[rpg_cur], who = rpg_nth_member(rpg_member), it;
    RpgHero *h = &rpg.hero[who];
    if (rpg_tab == 0) return;
    if (rpg_tab < 3 && rpg_stage == 0) { rpg_member = rpg_cur; rpg_stage = 1; rpg_slot = 0; rpg_cur = 0; }
    else if (rpg_tab == 1) {
        if (rpg_slot == 0) { h->job = v; if (h->sub == v) h->sub = RPG_NONE; }
        else h->sub = (h->job == v || h->sub == v) ? RPG_NONE : v;
        rpg_drop_bad_gear(who);
        if (rpg_slot == 0) rpg_menu_say("MAIN JOB: ", RPG_JOBS[v].name);
        else if (h->sub == RPG_NONE) rpg_menu_say("SUB JOB: ", "NONE");
        else rpg_menu_say("SUB JOB: ", RPG_JOBS[v].name);
        return;
    } else if (rpg_tab == 2 && rpg_stage == 1) { rpg_slot = v; rpg_stage = 2; rpg_cur = 0; }
    else if (rpg_tab == 2) {
        if (v != RPG_NONE && !rpg_can_wear(who, v)) { rpg_menu_say("ANOTHER JOB CAN USE ", RPG_ITEMS[v].name); return; }
        if (h->gear[rpg_slot] != RPG_NONE) ++rpg.qty[h->gear[rpg_slot]];
        h->gear[rpg_slot] = v;
        if (v != RPG_NONE) --rpg.qty[v];
        rpg_heal(who, 0, 0);
        rpg_stage = 1;
        rpg_cur = rpg_slot;
        if (v == RPG_NONE) rpg_menu_say("TOOK IT OFF", "");
        else rpg_menu_say("EQUIPPED ", RPG_ITEMS[v].name);
        return;
    } else if (rpg_stage == 0) {
        if (RPG_ITEMS[v].disk != RPG_NONE) { rpg_goto(RPG_GO_DISK, RPG_ITEMS[v].disk); return; }
        if (RPG_ITEMS[v].kind == 4) return;
        if (RPG_ITEMS[v].kind == 3) {
            --rpg.qty[v];
            if (RPG_ITEMS[v].power >= 900) rpg_heal_all(9999, 9999);
            else rpg_heal_all((int16_t)RPG_ITEMS[v].power, (int16_t)((RPG_ITEMS[v].power * 9) / 20));
            rpg_menu_say("PARTY RESTED WITH ", RPG_ITEMS[v].name);
            return;
        }
        rpg_slot = v; /* the item being used */
        rpg_stage = 1;
        rpg_cur = 0;
    } else {
        it = rpg_slot;
        if (RPG_ITEMS[it].kind == 2 ? rpg.hero[v].hp > 0 : (RPG_ITEMS[it].kind == 0 && rpg.hero[v].hp <= 0)) { rpg_menu_say("THAT WOULD DO NOTHING", ""); return; }
        --rpg.qty[it];
        if (RPG_ITEMS[it].kind == 1) rpg_heal(v, 0, (int16_t)RPG_ITEMS[it].power);
        else rpg_heal(v, (int16_t)RPG_ITEMS[it].power, 0);
        rpg_stage = 0;
        rpg_cur = 0;
        rpg_menu_say("USED ", RPG_ITEMS[it].name);
        return;
    }
    rpg_draw_menu();
}
RPG_FAR static void rpg_menu_frame(uint16_t pressed) {
    uint8_t tabs = (rpg_mode == RPG_SHOP) ? 2 : 4;
    if (!pressed) return;
    if ((pressed & RPG_START) || ((pressed & RPG_B) && rpg_stage == 0)) { rpg_goto(RPG_GO_CLOSE, 0); return; }
    if (pressed & RPG_B) {
        --rpg_stage;
        rpg_cur = (rpg_stage == 1) ? rpg_slot : (rpg_tab == 3 ? 0 : rpg_member);
    } else if (pressed & (RPG_LEFT | RPG_RIGHT)) {
        if (rpg_tab == 1 && rpg_stage == 1 && rpg_mode == RPG_MENU) rpg_slot ^= 1;
        else if (rpg_stage == 0) {
            if (pressed & RPG_RIGHT) rpg_tab = (rpg_tab + 1 < tabs) ? (uint8_t)(rpg_tab + 1) : 0;
            else rpg_tab = rpg_tab ? (uint8_t)(rpg_tab - 1) : (uint8_t)(tabs - 1);
            rpg_cur = 0;
        }
    } else if (pressed & RPG_UP) rpg_cur = rpg_cur ? (uint8_t)(rpg_cur - 1) : (uint8_t)(rpg_list_n ? rpg_list_n - 1 : 0);
    else if (pressed & RPG_DOWN) rpg_cur = (rpg_cur + 1 < rpg_list_n) ? (uint8_t)(rpg_cur + 1) : 0;
    else if (pressed & RPG_A) {
        if (!rpg_list_n) return;
        if (rpg_mode == RPG_SHOP) rpg_shop_pick(); else rpg_menu_pick();
        return;
    }
    rpg_draw_menu();
}

/* @bank common */
/* ---- per frame ---- */
static void rpg_run(void) {
    uint8_t go;
    while (rpg_go) {
        go = rpg_go;
        rpg_go = 0;
        if (go == RPG_GO_FIGHT) {
#if RPG_FACES
            if (rpg_face != RPG_NONE) { RPG_OAM_BEGIN(); RPG_OAM_END(); }
#endif
            rpg_mode = RPG_WIPE; rpg_wait = 0; rpg_enc_dialog = rpg_go_id; RPG_BEEP(); }
        else if (go == RPG_GO_BATTLE) {
            uint8_t floor = RPG_TILE_UNDER(entities[rpg_player].x + 4, entities[rpg_player].y + 4);
            RPG_BANK_FIGHT(); rpg_start_battle(rpg_go_id); RPG_BANK_HOME();
            rpg_draw_ground(floor);
        }
        else if (go == RPG_GO_SCREEN) { RPG_BANK_MENUS(); rpg_open_screen((uint8_t)rpg_go_id); RPG_BANK_HOME(); }
        else if (go == RPG_GO_OVER) rpg_battle_over((uint8_t)rpg_go_id);
        else if (go == RPG_GO_WIN) { RPG_BANK_MENUS(); rpg_win_screen(); RPG_BANK_HOME(); }
        else if (go == RPG_GO_SAY) { rpg_mode = RPG_SAY; rpg_say_page(); }
        else if (go == RPG_GO_DISK) rpg_adv_start((uint8_t)rpg_go_id, 1);
#if RPG_LOST_CUT != 255
        else if (go == RPG_GO_LOSE) rpg_start_cut(RPG_LOST_CUT);
#else
        else if (go == RPG_GO_LOSE) { rpg_mode = RPG_EXPLORE; RPG_LOSE(); }
#endif
        else rpg_close();
    }
}
/* Runs dialogs, battles, and menus. Returns 1 while one of them owns the screen. */
static uint8_t rpg_frame(uint16_t pressed) {
    rpg_rnd(2);
    if (pressed) rpg_rng ^= (uint16_t)(pressed << 3);
    if (rpg_rng == 0) rpg_rng = 0xACE1;
    if (rpg_mode == RPG_EXPLORE) return 0;
    RPG_PICTURE_STEP();
    if (rpg_mode == RPG_DIALOG) {
        const RpgDialogDef *d = RPG_DIALOG_AT(rpg_dlg);
        uint8_t last = (rpg_dlg_line + 1 >= d->n) ? 1 : 0;
        if (pressed & (RPG_A | RPG_START)) {
            if (last) rpg_finish_dialog(1);
            else { ++rpg_dlg_line; rpg_show_line(); }
        } else if ((pressed & RPG_B) && last && d->inn > 0) rpg_finish_dialog(0);
    } else if (rpg_mode == RPG_NOTICE) {
        if (pressed & (RPG_A | RPG_B | RPG_START)) {
            ++rpg_note_i;
            if (rpg_note_i >= rpg_note_n) rpg_continue_story();
            else rpg_show_note();
        }
    } else if (rpg_mode == RPG_WIPE) {
        /* The dark closes in from the top and the bottom, a row every other frame. */
        if (rpg_wait & 1) {
            rpg_b();
            while (rpg_len < RPG_COLS) rpg_ch(RPG_DARK);
            RPG_PRINT(0, (uint8_t)(rpg_wait >> 1), rpg_buf);
            RPG_PRINT(0, (uint8_t)(RPG_ROWS - 1 - (rpg_wait >> 1)), rpg_buf);
        }
        if (++rpg_wait >= RPG_ROWS) rpg_goto(RPG_GO_BATTLE, rpg_enc_dialog);
    } else if (rpg_mode == RPG_SAY) rpg_say_frame(pressed);
    else if (rpg_mode == RPG_ROLL) rpg_roll_frame(pressed);
    else if (rpg_mode == RPG_DISK) { if (pressed) rpg_adv_frame(pressed); }
    else if (rpg_mode == RPG_BATTLE) { RPG_BANK_FIGHT(); rpg_battle_frame(pressed); RPG_BANK_HOME(); }
    else { RPG_BANK_MENUS(); rpg_menu_frame(pressed); RPG_BANK_HOME(); }
    rpg_run();
    return 1;
}
static uint8_t rpg_explore(uint8_t pi, uint16_t pad, uint16_t pressed) {
    uint8_t changed = rpg_look_around(pi, pad, pressed);
    rpg_run();
    return changed;
}
#endif /* RETRO_HAS_RPG */
