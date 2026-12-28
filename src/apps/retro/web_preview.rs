//! Phase 1 Web Preview (`retro-web`):
//! Compiles a `@App type = retro` `.rune` game into a self-contained single-file
//! HTML5 playable preview with AOT-generated JavaScript rules, live chipset
//! switching (resolution + `@Palette/<name>/<chipset>` + `@Hud/<name>/<chipset>`
//! + `@Target/<chipset>`), crisp pixelated Canvas rendering, and Web Audio API
//! 8-bit chiptune SFX.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesRuleAction, BEHAV_PATROL, BEHAV_PLATFORMER_PLAYER, BEHAV_TOPDOWN_PLAYER,
    COLL_HAZARD, COLL_SOLID,
};
use crate::apps::retro::parse_and_validate;
use crate::rune_ast::{RuneDocument, Value};
use anyhow::Result;
use serde_json::{json, Map, Value as Json};
use std::collections::BTreeMap;
use std::fmt::Write as FmtWrite;

fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

/// Extract RGB hex palettes for base `@Palette/<name>` and `@Palette/<name>/<chipset>` overrides.
fn collect_web_palettes(doc: &RuneDocument) -> Json {
    let mut base = Map::new();
    let mut overrides = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Palette") {
            continue;
        }
        let Some(colors_obj) = section
            .kv
            .get("colors")
            .map(json_value)
            .and_then(|v| v.as_object().cloned())
        else {
            continue;
        };
        let mut color_list: Vec<(u32, String)> = Vec::new();
        for val in colors_obj.values().filter_map(Json::as_str) {
            if val == "transparent" {
                continue;
            }
            if val.len() == 7 && val.starts_with('#') {
                if let Ok(rgb) = u32::from_str_radix(&val[1..], 16) {
                    let r = (rgb >> 16) & 0xFF;
                    let g = (rgb >> 8) & 0xFF;
                    let b = rgb & 0xFF;
                    color_list.push((r * 299 + g * 587 + b * 114, val.to_string()));
                }
            }
        }
        color_list.sort_by_key(|(lum, _)| *lum);
        let hexes: Vec<String> = color_list.into_iter().map(|(_, h)| h).collect();
        if section.path.len() == 2 {
            base.insert(section.path[1].clone(), json!(hexes));
        } else if section.path.len() == 3 {
            let key = format!("{}/{}", section.path[1], section.path[2].to_ascii_lowercase());
            overrides.insert(key, json!(hexes));
        }
    }
    json!({ "base": base, "overrides": overrides })
}

/// Extract decoded 8x8 tile and sprite pixel arrays (`0..=3`) from the compiled CHR-ROM.
fn decode_chr_tiles(chr: &[u8; 8192], base_offset: usize, count: usize) -> Vec<Vec<u8>> {
    let mut out = Vec::with_capacity(count);
    for t in 0..count {
        let off = base_offset + t * 16;
        let mut px = Vec::with_capacity(64);
        for y in 0..8 {
            let p0 = chr[off + y];
            let p1 = chr[off + 8 + y];
            for x in 0..8 {
                let bit = 7 - x;
                px.push(((p0 >> bit) & 1) | (((p1 >> bit) & 1) << 1));
            }
        }
        out.push(px);
    }
    out
}

/// Generate AOT JavaScript functions for `@Rule` actor-vs-actor and hazard triggers.
fn generate_aot_rules_js(rules: &[crate::apps::retro::nes_assets::NesRule]) -> (String, String) {
    let mut actor_js = String::new();
    let mut hazard_js = String::new();

    for rule in rules {
        let mut body = String::new();
        for action in &rule.actions {
            match action {
                NesRuleAction::AddScore(n) => {
                    let _ = writeln!(body, "      state.score += {n};");
                }
                NesRuleAction::DamagePlayer(n) => {
                    let _ = writeln!(
                        body,
                        "      if (state.invuln <= 0) {{ state.hp = Math.max(0, state.hp - {n}); state.invuln = 45; }}"
                    );
                }
                NesRuleAction::PlaySfx(sid) => {
                    let _ = writeln!(body, "      playSfx({sid});");
                }
                NesRuleAction::DestroyOther => {
                    body.push_str("      other.active = false;\n");
                }
                NesRuleAction::BouncePlayer => {
                    body.push_str("      ent.vy = -5;\n");
                }
                NesRuleAction::Respawn => {
                    body.push_str("      ent.x = state.spawnX; ent.y = state.spawnY; ent.vy = 0;\n");
                }
                NesRuleAction::GotoRoom(rid) => {
                    let _ = writeln!(body, "      loadRoom({rid}); return;");
                }
                NesRuleAction::NextLevel => {
                    body.push_str("      advanceLevel(); return;\n");
                }
            }
        }
        if rule.target_is_hazard {
            let _ = writeln!(
                hazard_js,
                "    if (ent.def === {}) {{\n{}    }}",
                rule.subject_actor, body
            );
        } else {
            let _ = writeln!(
                actor_js,
                "    if (ent.def === {} && other.def === {}) {{\n{}    }}",
                rule.subject_actor, rule.target_id, body
            );
        }
    }
    (actor_js, hazard_js)
}

/// Compile a `@App type = retro` `.rune` document into a standalone single-file
/// `retro-web` HTML5 playable preview.
pub fn compile_retro_web_html(
    doc: &RuneDocument,
    initial_chipset: Option<Chipset>,
) -> Result<String> {
    let project = parse_and_validate(doc)?;
    let ir = compile_nes_game(doc)?;

    let default_chipset = initial_chipset
        .filter(|c| project.supported.contains(c))
        .unwrap_or_else(|| project.supported[0]);

    let palettes_json = collect_web_palettes(doc);
    let bg_tiles = decode_chr_tiles(&ir.chr_rom, 0, 32);
    let spr_tiles = decode_chr_tiles(&ir.chr_rom, 4096, 32);

    let chipsets_meta: Vec<Json> = project
        .supported
        .iter()
        .map(|&c| {
            let b = c.budget();
            let target_cfg: BTreeMap<String, String> = project
                .targets
                .get(&c)
                .map(|t| t.settings.clone())
                .unwrap_or_default();
            json!({
                "id": c.id(),
                "label": c.id().to_ascii_uppercase(),
                "name": c.display_name(),
                "width": b.screen_width,
                "height": b.screen_height,
                "maxColors": b.max_colors_per_palette,
                "maxOam": b.max_hardware_sprites,
                "ramBytes": b.work_ram_bytes,
                "target": target_cfg,
                "compactHud": project.hud_overrides.iter().any(|(_, hc)| *hc == c),
            })
        })
        .collect();

    let actors_json: Vec<Json> = ir
        .actors
        .iter()
        .map(|a| {
            json!({
                "name": a.name,
                "spriteTile": a.sprite_tile,
                "palSlot": a.palette_slot,
                "behavior": a.behavior,
                "w": a.hitbox_w,
                "h": a.hitbox_h,
                "speed": a.speed,
                "gravity": a.gravity,
                "gravityInterval": a.gravity_interval,
                "maxFall": a.max_fall,
                "jump": a.jump,
                "hp": a.hp,
                "invulnTicks": a.invuln_ticks,
                "jumpSfx": a.jump_sfx,
            })
        })
        .collect();

    let rooms_json: Vec<Json> = ir
        .rooms
        .iter()
        .map(|r| {
            let spawns: Vec<Json> = r
                .spawns
                .iter()
                .map(|s| json!({ "def": s.actor_index, "x": s.x, "y": s.y }))
                .collect();
            json!({
                "name": r.name,
                "nt": r.nametable.to_vec(),
                "coll": r.collision.to_vec(),
                "spawns": spawns,
                "music": r.music_index,
            })
        })
        .collect();

    let sounds_json: Vec<Json> = ir
        .sounds
        .iter()
        .map(|s| {
            json!({
                "name": s.name,
                "channel": s.channel,
                "timer": s.timer,
                "duration": s.duration_frames,
            })
        })
        .collect();

    let menu = ir.menus.first();
    let title_text = menu
        .map(|m| m.title.clone())
        .unwrap_or_else(|| project.name.clone());
    let subtitle_text = menu
        .map(|m| m.subtitle.clone())
        .unwrap_or_else(|| "PRESS START".to_string());
    let title_music = menu.map(|m| m.music_index).unwrap_or(-1);
    let (go_title, go_sub, go_music) = ir
        .gameover_menu
        .and_then(|idx| ir.menus.get(idx as usize))
        .map(|m| (m.title.clone(), m.subtitle.clone(), m.music_index))
        .unwrap_or_else(|| ("GAME OVER".to_string(), "PRESS START TO RETRY".to_string(), -1));
    let (vic_title, vic_sub, vic_music) = ir
        .victory_menu
        .and_then(|idx| ir.menus.get(idx as usize))
        .map(|m| (m.title.clone(), m.subtitle.clone(), m.music_index))
        .unwrap_or_else(|| ("VICTORY!".to_string(), "YOU ESCAPED THE CAVERN".to_string(), -1));

    let tracks_json: Vec<Json> = ir
        .music
        .iter()
        .map(|m| {
            let lead: Vec<Json> = m.lead.iter().map(|n| json!([n.freq_hz, n.frames])).collect();
            let bass: Vec<Json> = m.bass.iter().map(|n| json!([n.freq_hz, n.frames])).collect();
            json!({ "name": m.name, "loop": m.loop_track, "lead": lead, "bass": bass })
        })
        .collect();

    let game_json = serde_json::to_string(&json!({
        "name": project.name,
        "defaultChipset": default_chipset.id(),
        "chipsets": chipsets_meta,
        "palettes": palettes_json,
        "bgTiles": bg_tiles,
        "sprTiles": spr_tiles,
        "actors": actors_json,
        "rooms": rooms_json,
        "sounds": sounds_json,
        "musicTracks": tracks_json,
        "startIsMenu": ir.start_is_menu,
        "menu": { "title": title_text, "subtitle": subtitle_text, "music": title_music },
        "gameover": { "title": go_title, "subtitle": go_sub, "music": go_music },
        "victory": { "title": vic_title, "subtitle": vic_sub, "music": vic_music },
        "ramEstimate": project.estimated_ram_bytes,
        "oamEstimate": project.estimated_max_oam,
    }))?;

    let (aot_actor_rules, aot_hazard_rules) = generate_aot_rules_js(&ir.rules);
    let safe_title = project
        .name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");

    Ok(format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{safe_title} — Vectrune Retro Web Preview</title>
<style>
  :root {{ --bg: #0b0e17; --panel: #141a29; --border: #28344f; --accent: #73eff7; --text: #edf2ff; --muted: #8ea0c4; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; min-height: 100vh; background: radial-gradient(circle at top, #182238, var(--bg) 65%); color: var(--text); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; display: flex; flex-direction: column; align-items: center; padding: 18px 14px 28px; gap: 14px; }}
  header {{ width: 100%; max-width: 780px; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px; }}
  .title {{ font-size: 18px; font-weight: 700; letter-spacing: 0.06em; color: var(--accent); }}
  .badge {{ font-size: 11px; padding: 3px 8px; border-radius: 999px; background: #1e2a45; color: #b7d2ff; border: 1px solid var(--border); }}
  .chipsets {{ display: flex; flex-wrap: wrap; gap: 6px; }}
  .chip-btn {{ background: var(--panel); color: var(--muted); border: 1px solid var(--border); padding: 6px 12px; border-radius: 8px; cursor: pointer; font: inherit; font-size: 12px; font-weight: 700; }}
  .chip-btn.active {{ background: #1f3357; color: var(--accent); border-color: var(--accent); box-shadow: 0 0 0 1px rgba(115,239,247,0.3); }}
  .stage {{ background: #070910; border: 2px solid var(--border); border-radius: 14px; padding: 14px; box-shadow: 0 18px 50px rgba(0,0,0,0.55); display: flex; flex-direction: column; align-items: center; gap: 10px; }}
  canvas {{ image-rendering: pixelated; image-rendering: crisp-edges; background: #000; border: 1px solid #26314c; width: min(92vw, 640px); height: auto; aspect-ratio: 16 / 15; }}
  .meta {{ width: 100%; max-width: 780px; background: var(--panel); border: 1px solid var(--border); border-radius: 10px; padding: 10px 14px; font-size: 12px; color: var(--muted); display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; }}
  .controls {{ display: flex; flex-wrap: wrap; gap: 10px; align-items: center; justify-content: center; }}
  .pad-btn {{ background: #1c2640; color: var(--text); border: 1px solid #35466d; border-radius: 8px; padding: 10px 14px; font: inherit; font-weight: 700; cursor: pointer; user-select: none; }}
  .pad-btn:active {{ background: #2c4370; border-color: var(--accent); }}
</style>
</head>
<body>
<header>
  <div>
    <span class="title">{safe_title}</span>
    <span class="badge">retro-web AOT</span>
  </div>
  <div class="chipsets" id="chipsets"></div>
</header>
<div class="stage">
  <canvas id="screen" width="256" height="240"></canvas>
  <div class="controls">
    <button class="pad-btn" data-btn="left">◀</button>
    <button class="pad-btn" data-btn="right">▶</button>
    <button class="pad-btn" data-btn="a">A / JUMP</button>
    <button class="pad-btn" data-btn="start">START</button>
    <button class="pad-btn" id="btn-reset">RESET</button>
    <button class="pad-btn" id="btn-mute">SFX: ON</button>
  </div>
</div>
<div class="meta" id="meta"></div>
<script>
const RETRO_GAME = {game_json};
const COLL_SOLID = {coll_solid};
const COLL_HAZARD = {coll_hazard};
const BEHAV_PLATFORMER = {behav_plat};
const BEHAV_TOPDOWN = {behav_top};
const BEHAV_PATROL = {behav_pat};

const canvas = document.getElementById("screen");
const ctx = canvas.getContext("2d");
ctx.imageSmoothingEnabled = false;

let activeChipset = RETRO_GAME.chipsets.find(c => c.id === RETRO_GAME.defaultChipset) || RETRO_GAME.chipsets[0];
let muted = false;
let audioCtx = null;

function playSfx(id) {{
  if (muted) return;
  try {{
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    const s = RETRO_GAME.sounds[id] || {{ channel: 0, timer: 180, duration: 8 }};
    const now = audioCtx.currentTime;
    const osc = audioCtx.createOscillator();
    const gain = audioCtx.createGain();
    osc.type = s.channel === 1 ? "triangle" : (s.channel === 2 ? "sawtooth" : "square");
    osc.frequency.setValueAtTime(s.channel === 2 ? 140 : 520, now);
    osc.frequency.exponentialRampToValueAtTime(s.channel === 2 ? 60 : 880, now + 0.09);
    gain.gain.setValueAtTime(0.08, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
    osc.connect(gain); gain.connect(audioCtx.destination);
    osc.start(now); osc.stop(now + 0.11);
  }} catch (_) {{}}
}}

function activePalette(name) {{
  const ov = RETRO_GAME.palettes.overrides[name + "/" + activeChipset.id];
  if (ov && ov.length) return ov;
  return RETRO_GAME.palettes.base[name] || ["#0f0f1b", "#3b5dc9", "#73eff7"];
}}

function resolveColors() {{
  const names = Object.keys(RETRO_GAME.palettes.base);
  const p0 = activePalette(names[0] || "");
  const p1 = activePalette(names[1] || names[0] || "");
  const shades = activeChipset.target && activeChipset.target.shades;
  if (activeChipset.id === "gb" && Array.isArray(shades) && shades.length >= 4) {{
    return {{ bg: shades[0], p0: [null, shades[1], shades[2], shades[3]], p1: [null, shades[1], shades[2], shades[3]] }};
  }}
  const bg = p0[0] || "#0f0f1b";
  return {{
    bg,
    p0: [null, p0[0] || "#1a2038", p0[1] || "#3b5dc9", p0[2] || "#73eff7"],
    p1: [null, p1[0] || "#1a2038", p1[1] || "#b13e53", p1[2] || "#ffcd75"],
  }};
}}

const state = {{
  // 0 = title, 1 = play, 2 = gameover, 3 = victory
  mode: RETRO_GAME.startIsMenu ? 0 : 1,
  roomIdx: 0,
  score: 0,
  hp: 3,
  invuln: 0,
  spawnX: 16,
  spawnY: 160,
  frame: 0,
  gravTick: 0,
  trackIdx: RETRO_GAME.startIsMenu ? RETRO_GAME.menu.music : (RETRO_GAME.rooms[0] ? RETRO_GAME.rooms[0].music : -1),
  leadIdx: 0,
  leadLeft: 1,
  leadDone: false,
  bassIdx: 0,
  bassLeft: 1,
  bassDone: false,
  entities: [],
  keys: {{ left: false, right: false, up: false, down: false, a: false, start: false }},
  prevKeys: {{}},
}};

function selectMusic(idx) {{
  if (idx === state.trackIdx && !state.leadDone) return;
  state.trackIdx = idx;
  state.leadIdx = 0; state.leadLeft = 1; state.leadDone = false;
  state.bassIdx = 0; state.bassLeft = 1; state.bassDone = false;
}}

function playMusicNote(freq, frames, type, vol) {{
  if (muted || !freq || !audioCtx) return;
  try {{
    const now = audioCtx.currentTime;
    const dur = Math.max(0.05, frames / 60);
    const osc = audioCtx.createOscillator();
    const gain = audioCtx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, now);
    gain.gain.setValueAtTime(vol, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + dur * 0.92);
    osc.connect(gain); gain.connect(audioCtx.destination);
    osc.start(now); osc.stop(now + dur);
  }} catch (_) {{}}
}}

function stepMusic() {{
  const track = (state.trackIdx >= 0 && RETRO_GAME.musicTracks) ? RETRO_GAME.musicTracks[state.trackIdx] : null;
  if (!track) return;
  const lead = track.lead || [];
  const bass = track.bass || [];
  if (!state.leadDone && lead.length && --state.leadLeft <= 0) {{
    if (state.leadIdx >= lead.length) {{
      if (track.loop) state.leadIdx = 0; else state.leadDone = true;
    }}
    if (!state.leadDone) {{
      const [freq, frames] = lead[state.leadIdx++];
      playMusicNote(freq, frames, "square", 0.035);
      state.leadLeft = frames;
    }}
  }}
  if (!state.bassDone && bass.length && --state.bassLeft <= 0) {{
    if (state.bassIdx >= bass.length) {{
      if (track.loop) state.bassIdx = 0; else state.bassDone = true;
    }}
    if (!state.bassDone) {{
      const [freq, frames] = bass[state.bassIdx++];
      playMusicNote(freq, frames, "triangle", 0.05);
      state.bassLeft = frames;
    }}
  }}
}}

function loadRoom(idx) {{
  state.roomIdx = idx < RETRO_GAME.rooms.length ? idx : 0;
  state.mode = 1;
  state.invuln = 0;
  state.gravTick = 0;
  const room = RETRO_GAME.rooms[state.roomIdx];
  selectMusic(room.music);
  state.entities = room.spawns.map(sp => {{
    const def = RETRO_GAME.actors[sp.def] || RETRO_GAME.actors[0];
    if (def.behavior === BEHAV_PLATFORMER || def.behavior === BEHAV_TOPDOWN) {{
      state.spawnX = sp.x; state.spawnY = sp.y;
      if (state.roomIdx === 0 && state.hp <= 0) state.hp = def.hp || 3;
    }}
    return {{ active: true, def: sp.def, x: sp.x, y: sp.y, vx: def.behavior === BEHAV_PATROL ? 1 : 0, vy: 0, grounded: false }};
  }});
}}

function advanceLevel() {{
  if (state.roomIdx + 1 < RETRO_GAME.rooms.length) {{
    loadRoom(state.roomIdx + 1);
  }} else {{
    state.mode = 3;
    selectMusic(RETRO_GAME.victory.music);
  }}
}}

function tileFlagsAt(px, py) {{
  const room = RETRO_GAME.rooms[state.roomIdx];
  const tx = Math.floor(px / 8), ty = Math.floor(py / 8);
  if (tx < 0 || tx >= 32 || ty < 0 || ty >= 30) return COLL_SOLID;
  return room.coll[ty * 32 + tx] || 0;
}}

// AOT-compiled @Rule functions
function runHazardRules(ent) {{
{aot_hazard_rules}
}}
function runActorRules(ent, other) {{
{aot_actor_rules}
}}

function tick() {{
  state.frame++;
  stepMusic();
  const pressed = {{}};
  for (const k in state.keys) pressed[k] = state.keys[k] && !state.prevKeys[k];
  state.prevKeys = {{ ...state.keys }};

  if (state.mode !== 1) {{
    if (pressed.start || pressed.a) {{
      if (!audioCtx) try {{ audioCtx = new (window.AudioContext || window.webkitAudioContext)(); }} catch (_) {{}}
      state.score = 0;
      state.hp = (RETRO_GAME.actors[0] && RETRO_GAME.actors[0].hp) || 3;
      loadRoom(0);
    }}
    return;
  }}
  if (state.invuln > 0) state.invuln--;

  for (let i = 0; i < state.entities.length; i++) {{
    const ent = state.entities[i];
    if (!ent.active) continue;
    const def = RETRO_GAME.actors[ent.def];
    if (def.behavior === BEHAV_PLATFORMER) {{
      if (state.keys.left && ent.x > def.speed) {{
        const cand = ent.x - def.speed;
        if (!(tileFlagsAt(cand, ent.y + 2) & COLL_SOLID) && !(tileFlagsAt(cand, ent.y + def.h - 1) & COLL_SOLID)) ent.x = cand;
      }}
      if (state.keys.right && ent.x < 248 - def.speed) {{
        const cand = ent.x + def.speed;
        if (!(tileFlagsAt(cand + def.w, ent.y + 2) & COLL_SOLID) && !(tileFlagsAt(cand + def.w, ent.y + def.h - 1) & COLL_SOLID)) ent.x = cand;
      }}
      if (pressed.a && ent.grounded) {{
        ent.vy = -(def.jump || 4);
        ent.grounded = false;
        state.gravTick = 0;
        if (def.jumpSfx >= 0) playSfx(def.jumpSfx);
      }}
      if (++state.gravTick >= (def.gravityInterval || 4)) {{
        state.gravTick = 0;
        if (ent.vy < (def.maxFall || 4)) ent.vy += (def.gravity || 1);
      }}
      const ny = ent.y + ent.vy;
      if (ent.vy >= 0) {{
        if ((tileFlagsAt(ent.x + 1, ny + def.h) & COLL_SOLID) || (tileFlagsAt(ent.x + def.w - 1, ny + def.h) & COLL_SOLID)) {{
          ent.y = (Math.floor((ny + def.h) / 8) * 8) - def.h; ent.vy = 0; ent.grounded = true;
        }} else {{ ent.y = ny; ent.grounded = false; }}
      }} else {{
        if (ny < 16 || (tileFlagsAt(ent.x + 1, ny) & COLL_SOLID) || (tileFlagsAt(ent.x + def.w - 1, ny) & COLL_SOLID)) ent.vy = 0;
        else ent.y = ny;
      }}
    }} else if (def.behavior === BEHAV_TOPDOWN) {{
      if (state.keys.left) ent.x -= def.speed;
      if (state.keys.right) ent.x += def.speed;
      if (state.keys.up) ent.y -= def.speed;
      if (state.keys.down) ent.y += def.speed;
    }} else if (def.behavior === BEHAV_PATROL) {{
      if ((state.frame & 1) === 0) {{
        const nextX = ent.x + ent.vx;
        const probeX = ent.vx > 0 ? nextX + def.w : nextX;
        const wall = tileFlagsAt(probeX, ent.y + 4) & (COLL_SOLID | COLL_HAZARD);
        const floorAhead = tileFlagsAt(probeX, ent.y + def.h + 1) & COLL_SOLID;
        if (nextX <= 8 || nextX >= 240 || wall || !floorAhead) ent.vx = -ent.vx;
        else ent.x = nextX;
      }}
    }}
    if (tileFlagsAt(ent.x + 3, ent.y + 4) & COLL_HAZARD) runHazardRules(ent);
    for (let j = 0; j < state.entities.length; j++) {{
      if (i === j) continue;
      const other = state.entities[j];
      if (!other.active) continue;
      const odef = RETRO_GAME.actors[other.def];
      if (ent.x < other.x + odef.w && ent.x + def.w > other.x && ent.y < other.y + odef.h && ent.y + def.h > other.y) {{
        runActorRules(ent, other);
      }}
    }}
  }}
  if (state.hp <= 0) {{ state.mode = 2; selectMusic(RETRO_GAME.gameover.music); }}
}}

function drawTile(pixels, dx, dy, pal) {{
  for (let y = 0; y < 8; y++) {{
    for (let x = 0; x < 8; x++) {{
      const idx = pixels[y * 8 + x];
      if (idx && pal[idx]) {{
        ctx.fillStyle = pal[idx];
        ctx.fillRect(dx + x, dy + y, 1, 1);
      }}
    }}
  }}
}}

function render() {{
  const cols = resolveColors();
  const vw = activeChipset.width, vh = activeChipset.height;
  ctx.fillStyle = cols.bg;
  ctx.fillRect(0, 0, vw, vh);

  if (state.mode !== 1) {{
    const scr = state.mode === 2 ? RETRO_GAME.gameover : (state.mode === 3 ? RETRO_GAME.victory : RETRO_GAME.menu);
    ctx.strokeStyle = cols.p0[2];
    ctx.lineWidth = 2;
    ctx.strokeRect(10, 12, vw - 20, vh - 24);
    ctx.fillStyle = cols.p0[3];
    ctx.font = "bold 12px monospace";
    ctx.textAlign = "center";
    ctx.fillText(scr.title, vw / 2, Math.floor(vh * 0.36));
    ctx.fillStyle = cols.p1[3];
    ctx.font = "10px monospace";
    ctx.fillText(scr.subtitle, vw / 2, Math.floor(vh * 0.56));
    if (state.mode === 2 || state.mode === 3) {{
      ctx.fillStyle = cols.p0[3];
      ctx.fillText("SCORE: " + String(state.score).padStart(5, "0"), vw / 2, Math.floor(vh * 0.72));
    }}
    if (RETRO_GAME.actors[0]) drawTile(RETRO_GAME.sprTiles[RETRO_GAME.actors[0].spriteTile], Math.floor(vw / 2) - 12, Math.floor(vh * 0.43), cols.p0);
    if (RETRO_GAME.actors[1]) drawTile(RETRO_GAME.sprTiles[RETRO_GAME.actors[1].spriteTile], Math.floor(vw / 2) + 4, Math.floor(vh * 0.43), cols.p1);
    return;
  }}

  const room = RETRO_GAME.rooms[state.roomIdx];
  // Follow player camera when viewport is narrower than 256px (e.g. Game Boy 160x144)
  let camX = 0, camY = 0;
  const player = state.entities.find(e => e.active && (RETRO_GAME.actors[e.def].behavior === BEHAV_PLATFORMER || RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN));
  if (vw < 256 && player) camX = Math.max(0, Math.min(256 - vw, Math.floor(player.x - vw / 2)));
  if (vh < 240) camY = Math.max(0, 224 - vh);

  for (let ty = 0; ty < 30; ty++) {{
    for (let tx = 0; tx < 32; tx++) {{
      const tid = room.nt[ty * 32 + tx];
      if (tid > 0 && tid < RETRO_GAME.bgTiles.length) {{
        const pal = (room.coll[ty * 32 + tx] & COLL_HAZARD) ? cols.p1 : cols.p0;
        drawTile(RETRO_GAME.bgTiles[tid], tx * 8 - camX, ty * 8 - camY, pal);
      }}
    }}
  }}
  for (const ent of state.entities) {{
    if (!ent.active) continue;
    const def = RETRO_GAME.actors[ent.def];
    const pal = def.palSlot === 1 ? cols.p1 : cols.p0;
    drawTile(RETRO_GAME.sprTiles[def.spriteTile] || RETRO_GAME.sprTiles[1], Math.floor(ent.x) - camX, Math.floor(ent.y) - camY, pal);
  }}

  // HUD bar (compact on Game Boy / @Hud/<name>/<chipset>)
  ctx.fillStyle = "rgba(0,0,0,0.65)";
  ctx.fillRect(0, 0, vw, 14);
  ctx.fillStyle = cols.p0[3];
  ctx.font = "9px monospace";
  ctx.textAlign = "left";
  ctx.fillText("HP:" + state.hp, 4, 10);
  if (!activeChipset.compactHud && vw >= 220) {{
    ctx.textAlign = "center";
    ctx.fillText("LVL:" + (state.roomIdx + 1) + "/" + RETRO_GAME.rooms.length, vw / 2, 10);
  }}
  ctx.textAlign = "right";
  ctx.fillText((activeChipset.compactHud ? "SC:" : "SCORE:") + String(state.score).padStart(activeChipset.compactHud ? 4 : 5, "0"), vw - 4, 10);
}}

function selectChipset(c) {{
  activeChipset = c;
  canvas.width = c.width;
  canvas.height = c.height;
  canvas.style.aspectRatio = c.width + " / " + c.height;
  ctx.imageSmoothingEnabled = false;
  document.querySelectorAll(".chip-btn").forEach(b => b.classList.toggle("active", b.dataset.id === c.id));
  const targetPairs = Object.entries(c.target || {{}}).map(([k, v]) => k + "=" + v).join(", ") || "defaults";
  document.getElementById("meta").innerHTML =
    "<span><b>" + c.name + "</b> — " + c.width + "×" + c.height + "</span>" +
    "<span>OAM: " + RETRO_GAME.oamEstimate + "/" + c.maxOam + " | RAM: " + RETRO_GAME.ramEstimate + "/" + c.ramBytes + "B</span>" +
    "<span>@Target/" + c.id + ": " + targetPairs + "</span>";
}}

const chipBar = document.getElementById("chipsets");
RETRO_GAME.chipsets.forEach(c => {{
  const b = document.createElement("button");
  b.className = "chip-btn";
  b.dataset.id = c.id;
  b.textContent = c.label;
  b.onclick = () => selectChipset(c);
  chipBar.appendChild(b);
}});
selectChipset(activeChipset);

const keyMap = {{ ArrowLeft: "left", KeyA: "left", ArrowRight: "right", KeyD: "right", ArrowUp: "up", KeyW: "up", ArrowDown: "down", KeyS: "down", Space: "a", KeyZ: "a", Enter: "start" }};
window.addEventListener("keydown", e => {{ if (keyMap[e.code]) {{ state.keys[keyMap[e.code]] = true; e.preventDefault(); }} }});
window.addEventListener("keyup", e => {{ if (keyMap[e.code]) {{ state.keys[keyMap[e.code]] = false; e.preventDefault(); }} }});
document.querySelectorAll("[data-btn]").forEach(btn => {{
  const k = btn.dataset.btn;
  btn.addEventListener("pointerdown", () => {{ state.keys[k] = true; }});
  btn.addEventListener("pointerup", () => {{ state.keys[k] = false; }});
  btn.addEventListener("pointerleave", () => {{ state.keys[k] = false; }});
}});
document.getElementById("btn-reset").onclick = () => {{ state.score = 0; state.mode = 0; selectMusic(RETRO_GAME.menu.music); }};
document.getElementById("btn-mute").onclick = (e) => {{ muted = !muted; e.target.textContent = muted ? "SFX: OFF" : "SFX: ON"; }};

function loop() {{ tick(); render(); requestAnimationFrame(loop); }}
requestAnimationFrame(loop);
</script>
</body>
</html>
"##,
        safe_title = safe_title,
        game_json = game_json,
        coll_solid = COLL_SOLID,
        coll_hazard = COLL_HAZARD,
        behav_plat = BEHAV_PLATFORMER_PLAYER,
        behav_top = BEHAV_TOPDOWN_PLAYER,
        behav_pat = BEHAV_PATROL,
        aot_hazard_rules = aot_hazard_rules,
        aot_actor_rules = aot_actor_rules,
    ))
}
