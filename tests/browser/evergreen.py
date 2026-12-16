"""Evergreen browser controls, rendering, campaign and save/reload regression."""
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import tempfile
from threading import Thread

from playwright.sync_api import sync_playwright


ROOT = Path(__file__).resolve().parents[2]

# Keep the production audio graph active so tests can inspect scheduled cues.
# Only the live browser destination is silenced.
SILENCE_AUDIO_OUTPUT = """(() => {
    const connect = AudioNode.prototype.connect;
    const outputs = new WeakMap();
    AudioNode.prototype.connect = function(target, ...ports) {
        const context = this.context;
        if (target === context.destination) {
            if (!outputs.has(context)) {
                const silent = context.createGain();
                silent.gain.value = 0;
                connect.call(silent, target);
                outputs.set(context, silent);
            }
            return connect.call(this, outputs.get(context), ...ports);
        }
        return connect.call(this, target, ...ports);
    };
})();"""


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *_args):
        pass


def capture_canvas(page, path):
    # Freeze gameplay without covering the art review with the host pause banner.
    page.evaluate("""() => {
        const g=__RuneSprite2D;
        g.captureFrame=g.frame;
        g.frame=function() {
            const frame=this.captureFrame();
            if(frame.paused)frame.overlay=null;
            return frame;
        };
    }""")
    try:
        page.locator("canvas[data-rune-sprite2d]").screenshot(path=str(path))
    finally:
        page.evaluate("""() => {
            const g=__RuneSprite2D;g.frame=g.captureFrame;delete g.captureFrame;
        }""")


def click_canvas(page, x, y):
    canvas = page.locator("canvas[data-rune-sprite2d]")
    bounds = canvas.bounding_box()
    canvas.click(position={"x": x * bounds["width"] / 960, "y": y * bounds["height"] / 640})

def check_mobile_controls(browser, url):
    with browser.new_context(viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True) as mobile:
        mobile.add_init_script(SILENCE_AUDIO_OUTPUT)
        page = mobile.new_page()
        page.goto(url, wait_until="networkidle")
        page.get_by_role("button", name="Begin / Continue").tap()
        page.wait_for_function("__RuneSprite2D.app.state.status === 'playing'")
        page.get_by_role("button", name="Begin / Continue").tap()
        canvas = page.locator("canvas[data-rune-sprite2d]")
        canvas_bounds = canvas.bounding_box()
        canvas.tap(position={"x": canvas_bounds["width"] * 873 / 960,
                             "y": canvas_bounds["height"] * 139 / 640})
        page.wait_for_function("__RuneSprite2D.app.state.menu === 'atlas'")
        canvas.tap(position={"x": canvas_bounds["width"] * 830 / 960,
                             "y": canvas_bounds["height"] * 572 / 640})
        page.wait_for_function("__RuneSprite2D.app.state.status === 'playing'")
        bounds = {
            name: page.get_by_role("button", name=name, exact=True).bounding_box()
            for name in ("Move up", "Move left", "Move down", "Move right", "INTERACT")
        }
        up, left, down, right, interact = bounds.values()
        assert up["x"] == down["x"] and up["y"] < down["y"]
        assert left["y"] == down["y"] == right["y"]
        assert left["x"] < down["x"] < right["x"]
        assert all(button["width"] >= 44 and button["height"] >= 44 for button in bounds.values())
        assert interact["x"] > right["x"]
        assert page.evaluate("document.documentElement.scrollWidth === innerWidth")
        guide = page.locator(".control-guide")
        guide.locator("summary").tap()
        assert guide.evaluate("(details) => details.open")
        assert guide.get_by_text("E or Z · Right face button", exact=True).is_visible()
        guide.locator("summary").tap()
        page.evaluate("""() => {
            const g=__RuneSprite2D,s=g.app.state;
            s.player.x=s.shop_x;s.player.y=s.shop_y;
            g.invoke('refresh_hud');
        }""")
        assert page.evaluate("__RuneSprite2D.app.state.interaction_label") == "Talk to the shopkeeper"
        page.get_by_role("button", name="INTERACT", exact=True).tap()
        page.wait_for_function("__RuneSprite2D.app.state.profile.lost_ruby === 1")
        assert page.evaluate("__RuneSprite2D.app.state.chat_text.includes('Reedwater Causeway')")
        page.get_by_role("button", name="INTERACT", exact=True).tap()
        page.wait_for_function("__RuneSprite2D.app.state.menu === 'shop'")


def check_magic(page):
    page.get_by_role("button", name="Begin / Continue", exact=True).click()
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.player.x=s.wizard_x;s.player.y=s.wizard_y+32;
        s.profile.gold=100;
        s.camera_snap=true;
        g.invoke('locate_player');g.invoke('refresh_hud');
        if(s.interaction_label!=='Enter the wizard tower' ||
            !s.actors.some(a=>a.sprite==='tower/wizard'))
            throw Error('The tower must be visible and approachable');
    }""")
    page.keyboard.press("e")
    page.wait_for_function("__RuneSprite2D.app.state.shop_magic && __RuneSprite2D.app.state.menu === 'shop'")
    page.keyboard.press("3")
    assert page.evaluate("__RuneSprite2D.app.state.profile.gold") == 100
    page.keyboard.press("1")
    page.keyboard.press("1")
    assert page.evaluate("__RuneSprite2D.app.state.profile.gold") == 74
    page.keyboard.press("2")
    page.keyboard.press("3")
    page.keyboard.press("3")
    assert page.evaluate("__RuneSprite2D.app.state.profile.gold") == 32
    assert page.evaluate("__RuneSprite2D.app.state.profile.glowdust") == 9
    page.keyboard.press("e")
    page.keyboard.press("c")
    assert page.evaluate("__RuneSprite2D.app.state.ward_ticks") > 0
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.invulnerable=0;
        g.invoke('hurt_player',[1]);
        if(s.hp!==3 || s.ward_ticks!==0)
            throw Error('The ward must absorb exactly one hit');
        s.invulnerable=0;
        g.invoke('hurt_player',[1]);
        if(s.hp!==2)throw Error('A second hit must hurt after the ward fades');
    }""")
    page.keyboard.press("v")
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.magic_cd=0;
        const echo=s.enemies.find(enemy=>!enemy.boss);
        echo.x=s.player.x-45;echo.y=s.player.y;echo.hp=2;
        s.enemies=[echo];
        s.projectiles=[{x:s.player.x,y:s.player.y,kind:'spit',visible:true,vx:0,vy:0,age:0,life:60}];
        g.invoke('cast_magic');
        if(s.enemies[0].hp!==1 || s.enemies[0].timer!==72 || s.projectiles[0].visible ||
            s.profile.glowdust!==7)
            throw Error("Pip's Flash must stun a nearby echo and clear its shot");
        if(!s.hud.some(item=>item.id==='equipped_spell' && item.sprite==='item/flash'))
            throw Error('The HUD must show the selected spell');
        s.profile.gear[2]=true;
        g.invoke('equip_bow');g.invoke('refresh_hud');
        if(!s.hud.some(item=>item.id==='equipped_tool' && item.sprite==='item/bow'))
            throw Error('The HUD must show the equipped tool');
        g.flushSave();
    }""")
    page.reload(wait_until="networkidle")
    page.wait_for_function("window.__RuneSprite2D?.app.state.hud.length > 0")
    assert page.evaluate("__RuneSprite2D.app.state.profile.spells") == [True, True]
    assert page.evaluate("__RuneSprite2D.app.state.profile.spell") == 0
    assert page.evaluate("__RuneSprite2D.app.state.profile.glowdust") == 7


def check_forge_gear(page):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile.gold=681;
        evergreenWalkTo(s.forge_x,s.forge_y+22);g.invoke('interact');
        g.invoke('buy_item',[1]);g.invoke('buy_item',[2]);
        if(s.profile.blue_armor || s.profile.gold!==649)
            throw Error('Blue armor must cost 650 gold');
        s.profile.gold=650;
        g.invoke('buy_item',[2]);g.invoke('buy_item',[2]);
        if(!s.profile.shield || !s.profile.blue_armor || s.profile.gold!==0)
            throw Error('The shield and armor should each be a one-time purchase');
        g.invoke('close_shop');g.invoke('travel',['dungeon',0]);
        s.enemies.forEach(enemy=>enemy.visible=false);
        s.walls=[];s.face_x=1;s.face_y=0;s.invulnerable=0;
        g.invoke('refresh_hud');
        if(!s.player.sprite.endsWith('/blue') || !g.config.sprites[s.player.sprite])
            throw Error('Blue armor should change the displayed wanderer sprite');
        if(s.hud.some(item=>item.id==='shield_hud' || item.id==='armor_hud'))
            throw Error('Passive gear must keep the location header clear');
        g.invoke('toggle_satchel');
        if(!s.hud.some(item=>item.id==='satchel_shield') || !s.hud.some(item=>item.id==='satchel_armor'))
            throw Error('Owned shield and armor should appear in the satchel');
        g.invoke('close_satchel');
    }""")
    page.locator("canvas[data-rune-sprite2d]").focus()
    page.keyboard.down("b")
    page.wait_for_function("__RuneSprite2D.app.state.guarding")
    try:
        page.evaluate("""() => {
            const g=__RuneSprite2D,s=g.app.state;
            const hp=s.hp;
            const shield=()=>s.equipment.find(item=>item.id==='raised_shield');
            const spark=()=>s.effects.find(item=>item.id==='shield_spark');
            const clang=()=>evergreenCueCount('oscillator',1487);
            const edge=()=>evergreenCueCount('filter',3680);
            const raisedX=shield().x;
            s.face_x=-Math.SQRT1_2;s.face_y=-Math.SQRT1_2;g.invoke('refresh_hud');
            if(shield().sprite!=='item/shield/diagonal' || !shield().flip_x || shield().depth>=s.player.y)
                throw Error('A northwest guard should tilt the shield in perspective and draw it behind the player');
            s.face_x=1;s.face_y=0;g.invoke('refresh_hud');
            const clangs=clang(), edges=edge();
            const seed=(side,id)=>({kind:'spit',id,x:s.player.x+side*10,y:s.player.y,
                vx:side*-3,vy:0,age:0,life:110,visible:true,returning:false});
            s.projectiles=[seed(1,-1)];g.invoke('update_items');
            g.invoke('refresh_hud');
            if(s.hp!==hp || s.projectiles[0]?.kind!=='reflected_seed' || s.projectiles[0].vx<=0)
                throw Error('Holding B should reflect a frontal shot');
            if(shield().x!==raisedX-8 || spark()?.x!==s.player.x+18 || spark()?.y!==s.player.y-10 ||
                clang()!==clangs+1 || edge()!==edges+1)
                throw Error('A reflection should kick the shield back, spark at the bounce and play a clang');
            const initialAlpha=spark().alpha;
            g.invoke('age_presentation');g.invoke('refresh_hud');
            if(shield().x<=raisedX-8 || shield().x>=raisedX || spark().alpha>=initialAlpha)
                throw Error('The shield should ease forward as the spark fades');
            for(let tick=0;tick<8;tick++)g.invoke('age_presentation');
            g.invoke('refresh_hud');
            if(shield().x!==raisedX || spark())throw Error('The reflection effect should clear');
            s.projectiles=[seed(-1,-2)];g.invoke('update_items');
            if(s.hp!==hp-1 || s.projectiles.length || clang()!==clangs+1 || edge()!==edges+1)
                throw Error('A rear shot should bypass the shield without a clang');

            const shooter=s.enemies.find(enemy=>enemy.kind==='spitter');
            shooter.visible=true;shooter.hp=4;
            shooter.x=s.player.x+110;shooter.y=s.player.y;
            shooter.phase='windup';shooter.ranged_timer=0;shooter.vx=-3;shooter.vy=0;
            g.invoke('ranged_enemy',[shooter,-110,0,110]);
            shooter.y+=52;
            for(let tick=0;tick<40 && s.projectiles[0]?.kind==='spit';tick++)g.invoke('update_items');
            if(s.projectiles[0]?.kind!=='reflected_seed' || s.projectiles[0].vy<=0)
                throw Error('The reflection should aim at the enemy that fired the shot');
            shooter.y-=95;
            const targetX=shooter.x,targetY=shooter.y;
            g.invoke('update_items');
            if(s.projectiles[0]?.vy>=0)throw Error('The reflected shot should track the moving shooter');
            g.invoke('refresh_hud');
            if(!s.effects.some(effect=>effect.id==='reflected_trail' && effect.alpha>0))
                throw Error('The reflected shot should leave a glowing trail');
            for(let tick=0;tick<45 && s.projectiles.length;tick++)g.invoke('update_items');
            g.invoke('refresh_hud');
            if(s.projectiles.length || shooter.hp!==2 || shooter.hit_ticks!==12 ||
                shooter.x<=targetX || shooter.y>=targetY || !shooter.sprite.endsWith('/hit') ||
                !s.sparks.some(spark=>spark.color==='#fff2a4'))
                throw Error('The returning shot should damage the shooter and recoil away from the impact');
        }""")
    finally:
        page.keyboard.up("b")
    page.wait_for_function("!__RuneSprite2D.app.state.guarding")
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        g.invoke('travel',['dungeon',0]);
        const target=s.enemies[0];
        s.enemies=[target];s.walls=[];s.projectiles=[];s.player.x=500;s.player.y=350;
        s.pip.x=470;s.pip.y=350;target.x=540;target.y=350;s.pip_attack_cd=0;
        g.invoke('update_pip_attack');g.invoke('update_pip_attack');
        if(s.projectiles.length!==1 || s.projectiles[0].kind!=='pip_bolt' || s.pip_attack_cd!==71)
            throw Error('Pip should fire once at a nearby echo and start a cooldown');
        const hp=target.hp;
        for(let tick=0;tick<12;tick++)g.invoke('update_items');
        if(target.hp!==hp-1)throw Error('Pip’s bolt should damage the echo');
        s.enemies=[];s.projectiles=[];s.item_cd=0;s.face_x=1;s.face_y=0;
        s.drops=[{x:730,y:362,value:4}];
        const gold=s.profile.gold;
        g.invoke('equip_boomerang');g.invoke('use_item');
        for(let tick=0;tick<32;tick++)g.invoke('update_items');
        if(s.projectiles[0]?.returning || s.projectiles[0]?.cargo.length!==1 || s.profile.gold!==gold)
            throw Error('Armored boomerangs should fly farther and carry distant drops');
        for(let tick=0;tick<75;tick++)g.invoke('update_items');
        if(s.profile.gold!==gold+4 || s.projectiles.length || s.drops.length)
            throw Error('The drop should be collected exactly once on the boomerang’s return');
    }""")
    reloaded = page.context.new_page()
    try:
        reloaded.goto(page.url, wait_until="networkidle")
        reloaded.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        saved = reloaded.evaluate("__RuneSprite2D.app.state.profile")
        assert saved["shield"] and saved["blue_armor"] and saved["smith_rescued"], saved
    finally:
        reloaded.close()


def check_tools(page, screenshot):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        window.evergreenToolProfile=JSON.parse(JSON.stringify(s.profile));
        g.paused=true;g.invoke('travel',['village',0]);
        const sign=s.landmarks.find(item=>item.kind==='smith_sign');
        evergreenWalkTo(sign.x,sign.y);g.invoke('interact');
        if(!s.notice.includes('abducted') || !s.notice.includes('east') || s.caves[s.smith_cave].x<=sign.x)
            throw Error('The sign should point east to the blacksmith’s actual cave');
        const child=s.npcs[4];
        evergreenWalkTo(child.x,child.y);g.invoke('interact');
        if(s.chat_name!=='Child' || !s.chat_text.includes('drag the blacksmith east'))
            throw Error('The child should tell the player where the troll took the blacksmith');
        evergreenWalkTo(s.forge_x,s.forge_y+22);g.invoke('interact');
        if(s.menu==='shop' || !s.notice.includes('Seed Vault'))
            throw Error('The forge should point players to the rescue before opening');
        const cart=s.landmarks.find(item=>item.kind==='shop');
        const bounds=item=>{
            const sprite=g.config.sprites[item.sprite], scale=item.scale ?? 1;
            const x=item.x-sprite.origin[0]*scale, y=item.y-sprite.origin[1]*scale;
            return {left:x, top:y, right:x+sprite.width*scale, bottom:y+sprite.height*scale};
        };
        const cartBounds=bounds(cart);
        if(s.scenery.some(item=>{
            const treeKinds=['tree','pine','willow','dead_tree','briar'];
            if(item.y<cart.y || !treeKinds.includes(item.sprite.split('/')[0]))return false;
            const tree=bounds(item);
            return tree.left<cartBounds.right && tree.right>cartBounds.left &&
                tree.top<cartBounds.bottom && tree.bottom>cartBounds.top;
        }))throw Error('Foreground trees must leave the cart visible');
        evergreenWalkTo(s.shop_x,s.shop_y+45);
        if(s.interaction_label!=='Talk to the shopkeeper' || !s.hud.some(item=>item.id==='interaction_prompt'))
            throw Error('The outfitter should introduce the shopkeeper before opening the catalog');
        if(!s.profile.map_known.includes('shop') || !s.hud.some(item=>item.id==='map_shop'))
            throw Error('Approaching the outfitter must reveal its map marker');
        g.invoke('interact');
        if(s.profile.lost_ruby!==1 || s.chat_name!=='Shopkeeper' ||
            !s.chat_text.includes('survey chest') || !s.chat_text.includes('Reedwater Causeway') ||
            !s.hud.some(item=>item.id==='speech_bubble'))
            throw Error('Talking to the shopkeeper should give directions in a speech bubble');
        g.invoke('interact');
        if(s.menu!=='shop' || !s.hud.some(item=>item.text==='RUBY NEEDED'))
            throw Error('The shop should indicate why bomb sales are locked');
        const starterGold=s.profile.gold;
        g.invoke('buy_item',[0]);
        if(s.profile.gear[0] || s.profile.bombs || s.profile.gold!==starterGold)
            throw Error('Bomb purchases must be refused before the ruby is returned');
        g.invoke('close_shop');
        evergreenWalkTo(s.reach_cache_x,s.reach_cache_y+25);
        g.invoke('interact');g.invoke('interact');
        if(s.profile.lost_ruby!==2 || s.profile.gold!==starterGold+30 || s.profile.gear[0])
            throw Error('The survey chest should give one ruby and its usual gold');
        g.invoke('toggle_satchel');
        if(!s.hud.some(item=>item.id==='satchel_lost_ruby'))
            throw Error('The satchel should show the recovered ruby');
        g.invoke('close_satchel');
        evergreenWalkTo(s.shopkeeper_x,s.shopkeeper_y);
        if(s.interaction_label!=='Return the lost ruby')
            throw Error('The shopkeeper should accept the recovered ruby');
        g.invoke('interact');
        if(s.profile.lost_ruby!==3 || s.menu || !s.chat_text.includes('sell you bombs'))
            throw Error('Returning the ruby should unlock sales and thank the player');
        evergreenWalkTo(s.shop_x,s.shop_y+45);
        if(s.interaction_label!=='Browse Mirsklight Outfitters')
            throw Error('The catalog must stay accessible after the ruby is returned');
        // The purchase tests below exercise bomb prices with the starter purse.
        s.profile.gold=starterGold;
        g.invoke('interact');
        if(s.menu!=='shop' || s.hud.some(item=>item.text==='RUBY NEEDED'))
            throw Error('The bomb kit should be available after the ruby is returned');
        if(s.hud.some(item=>['BOW + 12 ARROWS','BOOMERANG'].includes(item.text)))
            throw Error('The outfitter must not sell the bow or boomerang');
        if(s.hud.some(a=>a.sprite && !g.config.sprites[a.sprite]))
            throw Error('The shop references missing artwork');
    }""")
    page.locator("canvas[data-rune-sprite2d]").focus()
    page.keyboard.press("2")
    assert page.evaluate("__RuneSprite2D.app.state.profile.gold") == 12
    assert page.evaluate("__RuneSprite2D.app.state.notice.includes('Buy a bow')")
    page.keyboard.press("Enter")
    assert page.evaluate("__RuneSprite2D.app.state.profile.bombs") == 3
    assert page.evaluate("__RuneSprite2D.app.state.profile.gold") == 0
    page.keyboard.press("3")
    assert page.evaluate("__RuneSprite2D.app.state.notice.includes('Not enough gold')")
    if screenshot:
        capture_canvas(page, screenshot.with_name(
            f"{screenshot.stem}-shop{screenshot.suffix}",
        ))
    page.keyboard.press("e")
    for cave_index in range(3):
        page.evaluate("""i => {
        const g=__RuneSprite2D,s=g.app.state;
            g.paused=true;
            const cave=s.caves[i];
            const cover=s.landmarks.find(item=>item.kind==='crack' && item.cave===i);
            const arch=g.config.sprites['cave/arch'], stone=g.config.sprites['cave/cracked'];
            if(!cover || stone.height!==arch.height || stone.width!==arch.width ||
                cover.y-stone.origin[1]!==cave.y-arch.origin[1])
                throw Error('The cracked stone must line up with the full arch');
            if(i===0) {
                g.invoke('explode_bomb',[{x:cave.x,y:cave.y+160}]);
                if(s.profile.caves[0])throw Error('A wall exactly 96 pixels away must be outside the blast');
                evergreenWalkTo(cave.x,cave.y+88);
                for(let tick=0;tick<12;tick++)g.step({up:true});
                if(s.entry_ticks || s.cave_active || !s.effects.some(a=>a.id==='cave_walk_in' && a.text.startsWith('SEALED')))
                    throw Error('A sealed cave must block walking and show the bomb clue');
                for(let tick=0;tick<8;tick++)g.step({down:true});
            }
            evergreenWalkTo(cave.x,cave.y+88);
            s.face_x=0;s.face_y=-1;s.item_cd=0;
            const plops=evergreenCueCount('oscillator',289);
            g.invoke('use_item');
            const bomb=s.projectiles.find(shot=>shot.kind==='bomb');
            const bombY=()=>{
                g.invoke('refresh_hud');
                return s.item_art.find(item=>item.sprite==='item/bomb').y;
            };
            const groundY=bomb.y-3;
            const startY=bombY();
            for(let tick=0;tick<4;tick++)g.invoke('update_items');
            const dropY=bombY();
            if(startY>=dropY || dropY>=groundY || evergreenCueCount('oscillator',289)!==plops)
                throw Error('The bomb should drop quietly before contact');
            g.invoke('update_items');
            if(bombY()!==groundY || evergreenCueCount('oscillator',289)!==plops+1)
                throw Error('The bomb should plop once on contact');
            for(let tick=0;tick<5;tick++)g.invoke('update_items');
            if(bombY()>=groundY || evergreenCueCount('oscillator',289)!==plops+1)
                throw Error('The bomb should rebound after the plop');
            s.camera_snap=true;g.invoke('refresh_hud');
            g.paused=true;
        }""", cave_index)
        if screenshot:
            capture_canvas(page, screenshot.with_name(
                f"{screenshot.stem}-bomb-fuse-{cave_index}{screenshot.suffix}",
            ))
        page.evaluate("""i => {
            const g=__RuneSprite2D,s=g.app.state,cave=s.caves[i];
            const fuse=evergreenCueCount('filter',3100);
            const startTicks=evergreenCueCount('oscillator',913);
            const bomb=s.projectiles.find(shot=>shot.kind==='bomb');
            if(bomb.life!==78)throw Error('The bomb should have a 1.3-second fuse');
            for(let tick=0;tick<5;tick++)g.invoke('update_items');
            g.invoke('refresh_hud');
            if(s.item_art.find(item=>item.sprite==='item/bomb').y!==s.projectiles.find(shot=>shot.kind==='bomb').y-3)
                throw Error('The bomb should settle after one bounce');
            const fuseBrightness=[];
            const fuseTicks=[];
            let previousTicks=startTicks;
            const samples=bomb.life-bomb.age;
            for(let tick=0;tick<samples;tick++){
                if(tick>0)g.invoke('update_items');
                g.invoke('refresh_hud');
                fuseBrightness.push(s.effects.find(effect=>effect.id==='bomb_fuse').alpha);
                const ticks=evergreenCueCount('oscillator',913);
                if(ticks>previousTicks)fuseTicks.push(tick);
                previousTicks=ticks;
            }
            const flashes=fuseBrightness.flatMap((alpha,tick)=>
                alpha>0.8 && alpha>fuseBrightness[tick-1] && alpha>fuseBrightness[tick+1] ? [tick] : []);
            if(flashes.length<3 || flashes.at(-1)-flashes.at(-2)>=flashes[1]-flashes[0])
                throw Error('Bomb flashes should get closer together as the fuse burns');
            if(fuseTicks.join()!==flashes.join() || previousTicks-startTicks!==flashes.length)
                throw Error('Each fuse flash should play exactly one tick at its peak');
            if(s.profile.caves[i])throw Error('The bomb exploded before its fuse ended');
            if(evergreenCueCount('filter',3100)!==fuse+1)
                throw Error('The fuse must hiss once before detonation');
            g.invoke('update_items');
            if(evergreenCueCount('oscillator',913)!==previousTicks)
                throw Error('The fuse should stop ticking on detonation');
            if(!s.profile.caves[i] || s.walls.some(w=>w.kind==='crack' && w.cave===i))
                throw Error('The bomb must remove the actual cache collision');
            g.invoke('refresh_hud');
            if(s.camera.shake_x>=-2 || s.camera.shake_x < -4 || Math.abs(s.camera.shake_y)>2.5)
                throw Error('Detonation should give the camera a small kick');
            g.paused=true;
        }""", cave_index)
        if screenshot:
            capture_canvas(page, screenshot.with_name(
                f"{screenshot.stem}-bomb-blast-{cave_index}{screenshot.suffix}",
            ))
        page.evaluate("""i => {
            const g=__RuneSprite2D,s=g.app.state,cave=s.caves[i];
            g.invoke('update_items');g.invoke('refresh_hud');
            if(s.camera.shake_x<=0)throw Error('The camera should rebound after the first kick');
            for(let tick=0;tick<12;tick++){
                g.invoke('age_presentation');g.invoke('update_items');
            }
            g.invoke('refresh_hud');
            if(s.camera.shake_x || s.camera.shake_y)
                throw Error('The camera should settle while the blast particles are still visible');
            const smoke=s.effects.filter(effect=>effect.id==='bomb_smoke');
            const smokeX=smoke.map(effect=>effect.x-s.blasts[0].x);
            if(smoke.length!==10 || Math.min(...smokeX)>-20 || Math.max(...smokeX)<20)
                throw Error('Blast sprites should spread to both sides of the impact');
            evergreenEnter(cave.x,cave.y,'cave');
            if(!s.cave_active || s.enemies.length!==3 || s.world_width!==1440)
                throw Error('An opened crack must lead to a proper cave with enemies');
            if(i===s.smith_cave){
                evergreenWalkTo(1240,246);g.invoke('interact');
                if(s.profile.smith_rescued || !s.enemies.some(enemy=>enemy.kind==='troll' && enemy.visible))
                    throw Error('The troll should keep the blacksmith captive until defeated');
            }
            evergreenWalkTo(1260,350);g.invoke('interact');
            if(s.profile.treasures[i])throw Error('Living cave echoes must guard the treasure');
            s.camera_snap=true;g.invoke('refresh_hud');
            g.paused=true;
        }""", cave_index)
        if screenshot:
            capture_canvas(page, screenshot.with_name(
                f"{screenshot.stem}-cave-{cave_index}{screenshot.suffix}",
            ))
        page.evaluate("""i => {
            const g=__RuneSprite2D,s=g.app.state;
            for(const enemy of s.enemies)g.invoke('hit_enemy',[enemy,100,1,0]);
            for(const coin of [...s.drops]) {
                evergreenWalkTo(coin.x,coin.y);g.invoke('update_items');
            }
            if(i===s.smith_cave){
                if(!s.profile.troll_down || s.profile.smith_rescued)throw Error('The troll should release the key');
                evergreenWalkTo(1240,246);g.invoke('interact');
                if(!s.profile.smith_rescued || s.landmarks.find(a=>a.kind==='smith_cage').visible!==false)
                    throw Error('The blacksmith should be freed after the troll falls');
                if(s.chat_name!=='Smith' || !s.hud.some(item=>item.id==='speech_bubble') ||
                    !s.actors.some(actor=>actor.kind==='prisoner'))
                    throw Error('The freed blacksmith should speak above his character');
            }
            evergreenWalkTo(1260,350);g.invoke('interact');
            const gold=s.profile.gold;g.invoke('interact');
            if(s.profile.gold!==gold || !s.profile.treasures[i])
                throw Error('A treasure can only be collected once');
            evergreenWalkTo(95,350);g.invoke('interact');
            if(s.cave_active || s.player.x!==s.caves[i].x || s.player.y!==s.caves[i].y+88)
                throw Error('The cave exit must return beside its actual entrance');
            g.paused=true;
        }""", cave_index)
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        if(s.profile.gold!==144 || s.profile.bombs!==0 || s.profile.memories!==0)
            throw Error('Optional caches must reward gold without changing the campaign');
        g.invoke('travel',['village',0]);
        if(s.walls.some(w=>w.kind==='crack'))
            throw Error('Opened barriers must stay open after rebuilding the world');
        g.invoke('travel',['dungeon',0]);
        g.invoke('light_lantern',[0]);
        evergreenEnter(s.grove_stairs_x,s.grove_stairs_y,'stairs');
        if(s.cellar_region!==0 || s.enemies.map(e=>e.kind).join(',')!=='snake,bat,bat')
            throw Error('Hidden Hollow Grove stairs must lead to the snake and bat chamber');
        evergreenWalkTo(1260,350);g.invoke('interact');
        if(s.profile.gear[1] || s.profile.grove_chest)
            throw Error('Living cellar enemies must guard the boomerang chest');
        for(const enemy of s.enemies)g.invoke('hit_enemy',[enemy,100,1,0]);
        const tones=evergreenAudioWaves.triangle || 0;
        const creaks=evergreenCueCount('filter',860);
        g.invoke('interact');
        const chest=()=>s.landmarks.find(a=>a.kind==='grove_chest');
        const lid=()=>s.actors.find(a=>a.id==='grove_chest_lid');
        const zoom=()=>g.frame().camera.zoom;
        if(s.grove_chest_ticks!==s.grove_chest_duration || chest().sprite!=='chest' || s.profile.gear[1] ||
            s.pickup_ticks || zoom()!==1 || evergreenCueCount('filter',860)!==creaks+1)
            throw Error('The chest should creak before granting or raising the boomerang');
        const x=s.player.x;
        for(let tick=0;tick<6;tick++)g.step({left:true});
        const lift=lid()?.sy;
        const openingZoom=zoom();
        if(!(lift>0 && lift<1) || s.player.x!==x || s.profile.gear[1] ||
            openingZoom<=1 || !s.lighting.some(a=>a.id==='grove_chest_glow' && a.alpha>0))
            throw Error('The lid should lift and gold light should spill from the chest before the pickup');
        for(let tick=0;tick<10;tick++)g.step({});
        const remaining=s.grove_chest_ticks;
        g.invoke('interact');
        if(lid()?.sy<=lift || s.pickup_ticks || s.grove_chest_ticks!==remaining ||
            zoom()<=openingZoom || evergreenCueCount('filter',860)!==creaks+1)
            throw Error('The opening scene should progress once without restarting');
        for(let tick=0;tick<remaining;tick++)g.step({});
        if(!s.profile.gear[1] || !s.profile.grove_chest || s.selected_item!==1 ||
            s.player.sprite!=='wanderer/prize' || !s.hud.some(a=>a.id==='pickup_reward' && a.sprite==='item/boomerang') ||
            chest().sprite!=='chest/open' || lid() || (evergreenAudioWaves.triangle || 0)<tones+5)
            throw Error('The chest must grant and celebrate the boomerang');
        g.step({left:true});
        if(s.player.x!==x)throw Error('Movement should wait while the hero raises the reward');
        const revealZoom=zoom();
        if(revealZoom<1.08 || revealZoom>1.14)throw Error('The chest reveal should use a modest camera zoom');
        const revealTicks=s.pickup_ticks;
        for(let tick=0;tick<revealTicks;tick++)g.step({});
        if(zoom()!==revealZoom)throw Error('The camera should stay close through the overhead pose');
        const zoomSteps=[revealZoom];
        for(let tick=0;tick<s.grove_chest_zoom_out_duration;tick++){
            g.step(tick===0 ? {left:true} : {});
            zoomSteps.push(zoom());
            if(s.camera.x+480+480/zoom()>s.world_width+0.001)
                throw Error('Zooming out must keep the edge of the cellar in frame');
        }
        if(s.player.x>=x || zoom()!==1 || zoomSteps.slice(1).some((value,i)=>value>=zoomSteps[i]) ||
            zoomSteps[0]-zoomSteps[1]>=zoomSteps[10]-zoomSteps[11])
            throw Error('The camera should ease back to normal while returning movement immediately');
        g.invoke('interact');
        if(s.pickup_ticks || zoom()!==1)throw Error('An open chest must not replay the reveal');
        evergreenWalkTo(95,350);g.invoke('interact');
        if(s.cellar_region!==-1 || s.cave_active || s.room!=='dungeon' || !s.lanterns[0].lit || s.sequence!==1 ||
            s.player.y<s.grove_stairs_y+s.stair_entry_front)
            throw Error('The stairs must return to Hollow Grove with its progress intact');
        g.invoke('travel',['village',0]);
        evergreenWalkTo(s.forge_x,s.forge_y+22);g.invoke('interact');
        if(!s.shop_forge || !s.hud.some(item=>item.text==='BOW + 12 ARROWS'))
            throw Error('The rescued blacksmith must sell the bow in his clearing');
    }""")
    page.keyboard.press("1")
    page.keyboard.press("e")
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        evergreenWalkTo(s.shop_x,s.shop_y);g.invoke('interact');
    }""")
    page.keyboard.press("2")
    assert page.evaluate("__RuneSprite2D.app.state.profile.gold") == 108
    assert page.evaluate("__RuneSprite2D.app.state.profile.arrows") == 24
    page.keyboard.press("3")
    page.keyboard.press("3")
    assert page.evaluate("__RuneSprite2D.app.state.profile.potions") == 2
    assert page.evaluate("__RuneSprite2D.app.state.profile.gold") == 88
    page.keyboard.press("e")
    page.get_by_role("button", name="CYCLE / Q", exact=True).click()
    assert page.evaluate("__RuneSprite2D.app.state.selected_item") == 0
    page.get_by_role("button", name="CYCLE / Q", exact=True).click()
    assert page.evaluate("__RuneSprite2D.app.state.selected_item") == 1
    page.evaluate("__RuneSprite2D.paused=false")
    page.keyboard.press("i")
    assert page.evaluate("__RuneSprite2D.app.state.menu") == "satchel"
    page.keyboard.press("ArrowRight")
    page.keyboard.press("Enter")
    assert page.evaluate("__RuneSprite2D.app.state.selected_item") == 2
    assert page.evaluate("__RuneSprite2D.app.state.status") == "playing"
    page.get_by_role("button", name="Satchel / I", exact=True).click()
    click_canvas(page, 250, 196)
    click_canvas(page, 723, 472)
    assert page.evaluate("__RuneSprite2D.app.state.selected_item") == 1
    assert page.evaluate("__RuneSprite2D.app.state.menu") == ""
    page.evaluate("__RuneSprite2D.invoke('open_shop')")
    page.evaluate("__RuneSprite2D.paused=false")
    click_canvas(page, 225, 270)
    assert page.evaluate("__RuneSprite2D.app.state.menu_choice") == 2
    if screenshot:
        capture_canvas(page, screenshot.with_name(
            f"{screenshot.stem}-shop-potion{screenshot.suffix}",
        ))
    page.evaluate("__RuneSprite2D.paused=true")
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile.bombs=18;s.profile.arrows=90;
        g.invoke('buy_item',[0]);g.invoke('buy_item',[1]);
        if(s.profile.gold!==88 || !s.hud.some(a=>a.text?.includes('too full')))
            throw Error('Full packs must reject refills visibly, without spending gold');
        s.profile.bombs=0;s.profile.arrows=24;
        g.invoke('close_shop');
        g.invoke('drink_potion');
        if(s.profile.potions!==2)throw Error('Full crystals must not consume a potion');
        s.hp=2;g.invoke('drink_potion');
        if(s.hp!==s.max_hp || s.profile.potions!==1)throw Error('A potion restores up to four crystals');
        g.invoke('travel',['dungeon',0]);
        s.player.x=400;s.player.y=450;s.face_x=1;s.face_y=0;s.walls=[];
        s.enemies=[s.enemies[0]];const target=s.enemies[0];
        target.x=450;target.y=450;target.hp=5;
        g.invoke('equip_boomerang');g.invoke('use_item');
        for(let i=0;i<21;i++)g.invoke('update_items');
        g.invoke('use_item');
        if(s.projectiles.length!==1 || target.hp!==4 || target.timer!==60)
            throw Error('One boomerang throw must stun and hit only once');
        for(let i=0;i<100;i++)g.invoke('update_items');
        if(s.projectiles.length || target.hp!==4)throw Error('The boomerang must return');
        g.invoke('equip_bow');target.x=450;g.invoke('use_item');
        for(let i=0;i<7;i++)g.invoke('update_items');
        g.invoke('refresh_hud');
        if(s.projectiles.length || !s.equipment.some(a=>a.sprite==='item/bow/drawn') ||
            !s.equipment.some(a=>a.sprite==='item/arrow'))
            throw Error('The bow must draw and nock an arrow before release');
        g.paused=true;
    }""")
    if screenshot:
        capture_canvas(page, screenshot.with_name(
            f"{screenshot.stem}-bow-draw{screenshot.suffix}",
        ))
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state,target=s.enemies[0];
        g.invoke('update_items');
        if(target.hp!==2 || s.profile.arrows!==23)
            throw Error('Arrows must consume ammunition and damage the target');
        g.invoke('travel',['field',0]);
        if(!s.enemies.some(e=>e.kind==='spitter') || !s.enemies.some(e=>e.kind==='wisp'))
            throw Error('The countryside needs distinct enemy behaviors');
        const spitter=s.enemies.find(e=>e.kind==='spitter');
        const x=spitter.x,y=spitter.y;s.player.x=x+180;s.player.y=y;
        g.invoke('ranged_enemy',[spitter,180,0,180]);
        const warning=evergreenCueCount('oscillator',615);
        spitter.ranged_timer=34;g.invoke('ranged_enemy',[spitter,180,0,180]);
        g.invoke('ranged_enemy',[spitter,180,0,180]);
        if(spitter.phase!=='windup' || s.projectiles.length)
            throw Error('Enemy shots need a visible windup');
        if(evergreenCueCount('oscillator',615)!==warning+1)
            throw Error('A ranged windup must play its warning once');
        s.camera_snap=true;g.invoke('refresh_hud');
        const spitterFace=()=>s.actors.find(a=>a.sprite==='enemy/face/spitter/side' && a.depth===spitter.y);
        if(!spitterFace() || spitterFace().flip_x)
            throw Error('The spitter must turn toward the eastbound shot');
        const early=s.actors.find(a=>a.sprite==='enemy/charged_seed' && Math.abs(a.x-spitter.x)<24);
        spitter.ranged_timer=4;g.invoke('ranged_enemy',[spitter,-180,0,180]);
        g.invoke('refresh_hud');
        const loaded=s.actors.find(a=>a.sprite==='enemy/charged_seed' && Math.abs(a.x-spitter.x)<24);
        if(!early || !loaded || loaded.scale<=early.scale || spitter.sy>=0.85 || spitter.rot>=-0.2 ||
            !spitterFace() || spitterFace().flip_x)
            throw Error('The spitter must visibly brace and build its shot');
        if(s.effects.some(e=>e.kind==='line' && e.x1===spitter.x && e.y1===spitter.y-10))
            throw Error('The ranged windup must have no aiming line');
        const release=evergreenCueCount('filter',2680);
        spitter.ranged_timer=0;g.invoke('ranged_enemy',[spitter,-180,0,180]);
        if(s.projectiles[0]?.kind!=='spit' || s.projectiles[0].vx!==3 ||
            evergreenCueCount('filter',2680)!==release+1)
            throw Error('Spitters must play the release cue when they fire');
        g.invoke('refresh_hud');
        if(spitter.rot<=0.17 || !spitterFace() || spitterFace().flip_x ||
            s.actors.some(a=>a.sprite==='enemy/charged_seed' && Math.abs(a.x-spitter.x)<24))
            throw Error('The spitter should snap forward and release the seed');
        const releasedLean=spitter.rot;
        for(let tick=0;tick<6;tick++)g.invoke('age_presentation');
        g.invoke('refresh_hud');
        if(spitter.follow_ticks!==6 || spitter.rot<=0 || spitter.rot>=releasedLean)
            throw Error('The shooting pose should ease out of its follow-through');
        for(let tick=0;tick<6;tick++)g.invoke('age_presentation');
        g.invoke('refresh_hud');
        if(spitter.follow_ticks || Math.abs(spitter.rot)>0.01)
            throw Error('The spitter should settle into its normal pose');
        const attackPoses=[
            [0,1,null,false], [1,1,'front_diagonal',false], [1,0,'side',false],
            [1,-1,'back_diagonal',false], [0,-1,'back',false],
            [-1,-1,'back_diagonal',true], [-1,0,'side',true], [-1,1,'front_diagonal',true],
        ];
        for(const family of ['prowler','spitter','wisp','guardian']){
            const enemy={...spitter,kind:family,boss:family==='guardian',base_sprite:'boss/stag'};
            for(const [dx,dy,pose,flip] of attackPoses){
                const count=s.equipment.length;
                g.invoke('enemy_face',[enemy,dx,dy]);
                const view=pose ?? (family==='spitter' ? 'front' : null);
                if(view===null){
                    if(s.equipment.length!==count)throw Error('South should show the front face');
                } else {
                    const face=s.equipment.pop();
                    if(face.sprite!==`enemy/face/${family}/${view}` || face.flip_x!==flip || !g.config.sprites[face.sprite])
                        throw Error(`Missing ${family} pose for aim ${dx},${dy}`);
                }
            }
        }
        const originalEnemies=s.enemies, originalWalls=s.walls;
        const playerX=s.player.x, playerY=s.player.y;
        const walker={...spitter,kind:'prowler',base_sprite:'echo',phase:'walk',follow_ticks:0};
        s.enemies=[walker];s.walls=[];
        const positionWalker=(dx,dy,distance)=>{
            walker.x=1000;walker.y=750;walker.step_distance=0;
            walker.turn_angle=(Math.atan2(dy,dx)*180/Math.PI+360)%360;
            walker.move_angle=walker.turn_angle;walker.turn_step=0;walker.walk_blend=0;
            s.player.x=walker.x+dx*distance/Math.hypot(dx,dy);
            s.player.y=walker.y+dy*distance/Math.hypot(dx,dy);
        };
        const walkFrame=()=>{
            g.invoke('update_enemies');
            s.camera_snap=true;g.invoke('refresh_hud');
        };
        const walkingFace=()=>s.actors.find(a=>a.sprite.startsWith('enemy/face/'));
        const walkParts=()=>s.actors.filter(a=>a.sprite.startsWith('enemy/walk/'));
        for(const [dx,dy,pose,flip] of attackPoses){
            positionWalker(dx,dy,190);
            walkFrame();
            const face=walkingFace(), feet=walkParts();
            if(pose ? !face || !face.sprite.endsWith('/'+pose) || face.flip_x!==flip : face)
                throw Error(`Prowler should face its actual walk direction ${dx},${dy}`);
            if(feet.length!==2 || feet.some(foot=>
                Math.cos(foot.rot+Math.PI/2)*dx+Math.sin(foot.rot+Math.PI/2)*dy<0.9))
                throw Error('Both walking feet must point in the direction of travel');
        }
        positionWalker(1,0,190);walkFrame();
        s.player.x=walker.x-190;
        const turnHeadings=[];
        for(let tick=0;tick<8;tick++){
            walkFrame();turnHeadings.push(walker.turn_angle);
        }
        if(turnHeadings[0]!==336 || turnHeadings.at(-1)!==180 ||
            turnHeadings.slice(1).some((heading,i)=>turnHeadings[i]-heading>24))
            throw Error('A reversal should ease through intermediate directions');
        positionWalker(1,0,190);walkFrame();
        const startingStepAlpha=walkParts()[0].alpha;
        const firstStride=walkParts().map(part=>part.x-walker.x);
        for(let tick=0;tick<7;tick++)walkFrame();
        const nextStride=walkParts().map(part=>part.x-walker.x);
        if(firstStride[0]*nextStride[0]>=0 || firstStride[1]*nextStride[1]>=0)
            throw Error('The walk cycle must alternate which foot is ahead');
        if(startingStepAlpha<=0 || startingStepAlpha>=walkParts()[0].alpha || walkParts()[0].alpha!==1)
            throw Error('An enemy should ease into a full walking stride');
        s.walls=[{x:walker.x+14.2,y:walker.y-20,w:18,h:40}];
        walkFrame();
        if(walker.walking || !(walkParts()[0].alpha<1 && walkParts()[0].alpha>0))
            throw Error('A blocked enemy should ease out of its last stride');
        for(let tick=0;tick<5;tick++)walkFrame();
        if(walker.walking || walkParts().length || walkingFace()?.sprite!=='enemy/face/prowler/side')
            throw Error('A blocked enemy should stop stepping and keep its last facing');
        const idleClock=s.clock;
        const restX=walker.x, restY=walker.y;
        const breaths=[0,22,44,66].map(offset=>{
            s.clock=idleClock+offset;g.invoke('refresh_hud');
            const face=walkingFace();
            if(walker.x!==restX || walker.y!==restY || walkParts().length ||
                face?.sprite!=='enemy/face/prowler/side' || face.flip_x)
                throw Error('Breathing must keep a blocked prowler planted and facing east');
            return walker.sy;
        });
        if(Math.max(...breaths)-Math.min(...breaths)<0.04)
            throw Error('An idle prowler should visibly breathe');
        s.clock=idleClock;
        s.walls=[];
        walker.kind='spitter';walker.base_sprite='spitter/tide';walker.ranged_timer=100;
        positionWalker(1,0,100);walkFrame();
        for(let tick=0;tick<7;tick++)walkFrame();
        if(walker.x>=1000 || walkingFace()?.flip_x!==true ||
            walkingFace()?.sprite!=='enemy/face/spitter/side/tide' || walkParts()[0]?.sprite!=='enemy/walk/spitter_foot/tide')
            throw Error('A retreating spitter should face away from the player');
        const attached=(dx,dy)=>{
            const body=s.actors.find(actor=>actor.sprite===walker.sprite), legs=walkParts();
            return legs.length===2 && legs.every((leg,i)=>{
                const side=i===0 ? -1 : 1;
                const x=(side*(14-Math.abs(dx)*5)+dx*2)*body.sx;
                const y=(-12+side*dx*2)*body.sy;
                return Math.abs(leg.x-body.x-Math.cos(body.rot)*x+Math.sin(body.rot)*y)<0.001 &&
                    Math.abs(leg.y-body.y-Math.sin(body.rot)*x-Math.cos(body.rot)*y)<0.001 && leg.alpha===body.alpha;
            });
        };
        if(!attached(walker.facing_x,walker.facing_y))throw Error('Spitter legs must stay attached as the body leans and walks');
        for(const palette of ['seed','tide','ember','moon','root']) {
            const suffix=palette==='seed' ? '' : '/'+palette;
            walker.base_sprite='spitter/'+palette;
            positionWalker(0,1,180);g.invoke('refresh_hud');
            if(walkingFace()?.sprite!=='enemy/face/spitter/front'+suffix || !attached(0,1) ||
                walkParts().some(leg=>leg.sprite!=='enemy/walk/spitter_foot'+suffix))
                throw Error('Each spitter needs a matching south-facing head and planted legs at rest');
        }
        walker.kind='wisp';walker.base_sprite='wisp/moon';walker.ranged_timer=100;
        positionWalker(0,-1,180);walkFrame();
        walkFrame();walkFrame();
        const wing=walkParts()[0];
        walkFrame();
        if(walker.x<=1000 || walker.y>=750 || walkingFace()?.sprite!=='enemy/face/wisp/back_diagonal/moon' ||
            wing?.sprite!=='enemy/walk/wisp_wing/moon' || wing.rot===walkParts()[0]?.rot)
            throw Error('A wisp should face its orbit and beat its wings as it moves');
        const hoverX=walker.x, hoverY=walker.y;
        s.player.x=hoverX+370;s.player.y=hoverY;
        walkFrame();
        for(let tick=0;tick<6;tick++)walkFrame();
        const hoverPositions=[0,18,36,54].map(offset=>{
            s.clock=idleClock+offset;g.invoke('refresh_hud');
            const body=s.actors.find(a=>a.sprite==='wisp/moon'), face=walkingFace();
            if(walker.walking || walker.x!==hoverX || walker.y!==hoverY || !body || body.y>=hoverY ||
                face?.sprite!=='enemy/face/wisp/back_diagonal/moon' || face.flip_x ||
                Math.abs(face.y-(body.y-Math.cos(body.rot)*26*body.sy))>0.001)
                throw Error('The idle wisp should hover in place with its face attached');
            return body.y;
        });
        if(Math.max(...hoverPositions)-Math.min(...hoverPositions)<3)
            throw Error('An idle wisp should bob vertically');
        for(const [palette,color] of Object.entries({tide:'#79aeb4',ember:'#ab7a6b',moon:'#9d94be',root:'#9eb380'})){
            const face=g.config.sprites[`enemy/face/prowler/back_diagonal/${palette}`];
            const foot=g.config.sprites[`enemy/walk/prowler_foot/${palette}`];
            const wing=g.config.sprites[`enemy/walk/wisp_wing/${palette}`];
            if(face?.defs.material.stops[1][1]!==color || foot?.defs.limb.stops[1][1]!==color ||
                wing?.defs.wing.stops[0][1]!==color+'c2')
                throw Error(`Directional art must inherit the ${palette} colors`);
        }
        s.clock=idleClock;
        walker.boss=true;walker.kind='prowler';walker.base_sprite='boss/stag';walker.pattern_timer=100;
        positionWalker(-1,1,190);walkFrame();
        if(walkingFace()?.sprite!=='enemy/face/guardian/front_diagonal' || walkingFace()?.flip_x!==true ||
            walkParts()[0]?.sprite!=='enemy/walk/guardian_foot')
            throw Error('A moving guardian should turn and use its own stride');
        const aimsWest=()=>walkingFace()?.sprite==='enemy/face/guardian/side' && walkingFace().flip_x;
        s.player.x=walker.x-100;s.player.y=walker.y;walkFrame();
        if(walker.phase!=='windup' || !aimsWest() || walkParts().length)
            throw Error('A charge windup should snap to its aim and interrupt walking immediately');
        walker.timer=1;walkFrame();
        walker.timer=1;s.player.x=walker.x+190;walkFrame();
        const chargeLean=walker.rot;
        if(walker.phase!=='stunned' || walker.follow_kind!=='charge' || chargeLean>=-0.25 || !aimsWest())
            throw Error('A finished charge should lean through its locked direction');
        for(let tick=0;tick<18;tick++)g.invoke('age_presentation');
        g.invoke('refresh_hud');
        if(walker.follow_ticks || walker.rot<=chargeLean || walker.sy>=0.8)
            throw Error('A charging guardian should settle into its recovery slump');
        walker.timer=1;walkFrame();
        for(let tick=0;tick<8;tick++)walkFrame();
        if(walker.phase!=='walk' || walkParts().length!==2 || walkingFace()?.flip_x)
            throw Error('A recovered guardian should be able to turn and resume walking');
        const previousEffects={remnants:s.remnants, drops:s.drops, impacts:s.impacts, sparks:s.sparks};
        s.remnants=[];s.drops=[];s.impacts=[];s.sparks=[];
        walker.boss=false;walker.base_sprite='echo';walker.hp=3;walker.hit_ticks=0;
        positionWalker(-1,-1,190);walkFrame();
        const beforeHit={x:walker.x,y:walker.y};
        g.invoke('hit_enemy',[walker,1,1,1]);g.invoke('refresh_hud');
        const struck=s.actors.find(a=>a.sprite==='echo/hit');
        const hitFace=walkingFace();
        if(walker.hp!==2 || walker.x<=beforeHit.x || walker.y<=beforeHit.y ||
            !struck || struck.x<=walker.x || struck.y<=walker.y || struck.rot<=0 ||
            hitFace?.sprite!=='enemy/face/prowler/back_diagonal' || hitFace.flip_x!==true)
            throw Error('A diagonal hit must recoil away on both axes and preserve facing');
        g.invoke('hit_enemy',[walker,2,1,1]);g.invoke('refresh_hud');
        const defeated=s.remnants[0];
        if(walker.visible || !defeated || walkingFace()?.sprite!==hitFace.sprite ||
            !walkingFace().flip_x || walkingFace().alpha!==defeated.alpha)
            throw Error('A defeated enemy should start fading in its last directional pose');
        const initialAlpha=defeated.alpha;
        for(let tick=0;tick<12;tick++)g.invoke('age_presentation');
        g.invoke('refresh_hud');
        if(defeated.x<=defeated.origin_x || defeated.y<=defeated.origin_y || defeated.alpha>=initialAlpha ||
            walkingFace()?.sprite!==hitFace.sprite || !walkingFace().flip_x || walkingFace().alpha!==defeated.alpha)
            throw Error('The defeated body and face should drift away from the hit and fade together');
        for(let tick=0;tick<12;tick++)g.invoke('age_presentation');
        g.invoke('refresh_hud');
        if(s.remnants.length || walkingFace())throw Error('The whole defeat pose should disappear');
        Object.assign(s,previousEffects);
        s.enemies=originalEnemies;s.walls=originalWalls;s.player.x=playerX;s.player.y=playerY;
        s.hp=1;s.invulnerable=0;s.walls=[];
        s.pip.x=s.player.x+30;s.pip.y=s.player.y-8;s.camera_snap=true;
        s.projectiles=[
            {kind:'spit',x:s.player.x+6,y:s.player.y,vx:-3,vy:0,age:0,life:110,visible:true,returning:false},
            {kind:'bomb',x:s.player.x,y:s.player.y,age:59,life:60,visible:true,returning:false},
        ];
        const notes=[515,385,286];
        const previous=notes.map(hz=>evergreenCueCount('oscillator',hz));
        g.invoke('update_items');
        if(s.projectiles.length || s.blasts.length)
            throw Error('A fatal projectile must stop later gameplay updates in the same tick');
        g.paused=false;
        const poses=[['wanderer/side',false],['wanderer/up',false],['wanderer/side',true],['wanderer',false]];
        for(const [sprite,flipped] of poses) {
            for(let i=0;i<4;i++)g.step({});
            if(s.player.sprite!==sprite || s.player.flip_x!==flipped)
                throw Error('The wanderer must spin through all four directions on defeat');
        }
        for(let i=16;i<60;i++)g.step({});
        g.paused=true;
        if(s.player.rot<1.2)throw Error('The wanderer must fall at the end of the spin');
        if(notes.some((hz,i)=>evergreenCueCount('oscillator',hz)!==previous[i]+1))
            throw Error('Defeat must play all three descending cues once');
        if(s.status!=='fallen' || s.pip.sprite!=='pip/fall' || s.pip.alpha!==0.5 ||
            s.hud.filter(a=>a.id==='life_crystal' && a.sprite==='life/empty').length!==s.max_hp)
            throw Error('Defeat must show empty crystals and Pip losing light');
        if(g.audioState.isPlaying)throw Error('The defeat sequence must stop the score');
    }""")
    if screenshot:
        capture_canvas(page, screenshot.with_name(
            f"{screenshot.stem}-pip-defeat{screenshot.suffix}",
        ))
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        g.paused=false;for(let i=0;i<60;i++)g.step({});
        if(s.pip.visible || s.pip.alpha!==0)throw Error('Pip must finish fading');
        if(!s.hud.some(item=>item.text==='22 GOLD LOST   ·   66 GOLD REMAINING'))
            throw Error('The defeat screen must report the exact gold loss');
        const notes=[587.33,739.989,880,1174.659];
        const before=notes.map(hz=>evergreenCueCount('oscillator',hz));
        g.invoke('start');
        if(!s.pip.visible || s.hp!==s.max_hp || s.profile.gold!==66 || s.story_active)
            throw Error('Continuing restores Pip and keeps the post-defeat purse');
        const ring=s.effects.find(item=>item.id==='rebirth_ring');
        if(!ring || ring.x!==s.player.x || ring.y!==s.player.y || s.player.alpha>=1 ||
            !s.lighting.some(item=>item.id==='rebirth_beam'))
            throw Error('Continuing should reveal the wanderer in a pillar of light');
        if(notes.some((hz,i)=>evergreenCueCount('oscillator',hz)!==before[i]+1))
            throw Error('Rebirth should play one rising four-note cue');
        const zooms=[g.frame().camera.zoom];
        for(let tick=0;tick<18;tick++){
            g.step({});
            zooms.push(g.frame().camera.zoom);
        }
        if(s.player.alpha!==1 || s.effects.find(item=>item.id==='rebirth_ring').rx<=ring.rx)
            throw Error('The wanderer should emerge as the light expands');
        for(let tick=18;tick<48;tick++){
            g.step({});
            zooms.push(g.frame().camera.zoom);
        }
        if(s.rebirth_ticks || s.effects.some(item=>item.id==='rebirth_ring') ||
            s.lighting.some(item=>item.id==='rebirth_beam'))
            throw Error('The rebirth light should dissipate');
        const zoomPeak=zooms.indexOf(Math.max(...zooms));
        if(zooms[0]!==1 || zooms.at(-1)!==1 || zoomPeak<=0 || zooms[zoomPeak]<1.08 || zooms[zoomPeak]>1.15 ||
            zooms.slice(1).some((zoom,i)=>i<zoomPeak ? zoom<=zooms[i] : zoom>=zooms[i]))
            throw Error('The camera should ease in briefly and return to normal as the rebirth light fades');
        g.paused=true;
    }""")
    reloaded = page.context.new_page()
    try:
        reloaded.goto(page.url, wait_until="networkidle")
        reloaded.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        saved = reloaded.evaluate("__RuneSprite2D.app.state.profile")
        assert (saved["gold"], saved["bombs"], saved["arrows"], saved["potions"]) == (66, 0, 23, 1), saved
        assert all(saved["gear"][:3]) and all(saved["caves"]) and all(saved["treasures"]), saved
        assert saved["lost_ruby"] == 3, "Returned rubies must keep bomb sales unlocked after reload"
        assert saved["smith_rescued"] and saved["troll_down"] and saved["grove_chest"], saved
        assert {"shop", "cave_0"}.issubset(saved["map_known"]), saved["map_known"]
    finally:
        reloaded.close()
    check_forge_gear(page)
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile=window.evergreenToolProfile;delete window.evergreenToolProfile;
        g.invoke('travel',['village',0]);g.paused=false;
    }""")


def check_restoration_points(page):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        window.evergreenCheckpointProfile=JSON.parse(JSON.stringify(s.profile));
        s.profile.checkpoints.fill(false);
        s.profile.active_checkpoint=-1;
        g.invoke('travel',['village',0]);
        const home=s.restoration_points.find(point=>point.index===0);
        const approach=point=>evergreenWalkTo(point.x,point.y+point.radius+14);
        const walkIn=()=>{
            for(let tick=0;tick<7;tick++)g.step({up:true});
        };
        if(s.restoration_points.length!==8 || s.profile.active_checkpoint!==-1 ||
            s.restoration_points.some(point=>point.sprite!=='checkpoint/stone'))
            throw Error('The dungeon and town restoration points should start dormant');
        for(const point of s.restoration_points){
            approach(point);
            g.step({});
            if(s.profile.active_checkpoint!==-1)
                throw Error('The stones should stay dormant until the player steps into range');
        }
        g.invoke('toggle_atlas');
        if(s.atlas_entries.some(site=>site.kind==='checkpoint') || s.hud.some(item=>item.id?.startsWith('map_checkpoint_')))
            throw Error('Walking past a dormant restoration stone should not reveal it on the atlas');
        g.invoke('close_atlas');
        approach(home);
        s.hp=1;walkIn();
        if(s.hp!==s.max_hp || s.profile.active_checkpoint!==0 || home.sprite!=='checkpoint/active' ||
            !s.effects.some(item=>item.text==='ACTIVE CHECKPOINT'))
            throw Error('Walking up to a restoration point should refill light and make the stone glow');
        s.hp=1;g.step({});g.step({up:true});
        if(s.hp!==1)throw Error('Staying beside the stone must not repeatedly heal');
        for(let tick=0;tick<8;tick++)g.step({down:true});
        walkIn();
        if(s.hp!==s.max_hp)throw Error('Leaving and returning to a stone should restore light again');
        const crown=s.restoration_points.find(point=>point.index===5);
        approach(crown);walkIn();
        if(s.profile.active_checkpoint!==5 || !s.profile.checkpoints[0] || home.sprite!=='checkpoint/lit')
            throw Error('Selecting a new checkpoint should leave the earlier one lit');
        g.invoke('toggle_atlas');
        const marker=id=>s.hud.find(item=>item.id===id);
        const active=marker('map_checkpoint_5');
        const lit=marker('map_checkpoint_0');
        if(s.atlas_entries.filter(site=>site.kind==='checkpoint').length!==2 ||
            s.atlas_entries[s.atlas_choice].id!=='checkpoint_5' ||
            active?.sprite!=='checkpoint/map/active' || lit?.sprite!=='checkpoint/map' ||
            marker('map_respawn_ring')?.x!==active.x || marker('atlas_status_checkpoint_5')?.text!=='RESPAWN')
            throw Error('The atlas should highlight the current respawn point and show earlier activated stones');
        g.invoke('onClick',[lit.x-3,lit.y-3]);
        if(s.atlas_entries[s.atlas_choice].id!=='checkpoint_0' ||
            !s.hud.some(item=>item.text==='Activated restoration stone') ||
            marker('map_checkpoint_5')?.sprite!=='checkpoint/map/active')
            throw Error('A stone beside a dungeon should be selectable without changing the respawn point');
        g.invoke('close_atlas');
        s.profile.checkpoints=s.profile.checkpoints.slice(0,6);
        g.invoke('travel',['village',0]);
        if(s.profile.checkpoints.length!==8 || s.profile.active_checkpoint!==5 || !s.profile.checkpoints[0])
            throw Error('Existing six-stone saves should retain their checkpoints and gain the new slots');
        const shop=s.restoration_points.find(point=>point.index===6);
        const tree=s.restoration_points.find(point=>point.index===7);
        if(Math.hypot(shop.x-s.shop_x,shop.y-s.shop_y)>130 || Math.hypot(tree.x-s.tree_x,tree.y-s.tree_y)>135)
            throw Error('The new stones should sit beside the outfitter and Mirsklight Tree');
        approach(shop);walkIn();
        if(s.profile.active_checkpoint!==6)throw Error('The outfitter stone should activate automatically');
        approach(tree);walkIn();
        if(s.profile.active_checkpoint!==7 || !s.profile.checkpoints[6])
            throw Error('The tree stone should become the next respawn point');
        evergreenEnter(s.final_gate_x,s.final_gate_y,'crown');
        const gold=s.profile.gold;
        s.hp=1;s.invulnerable=0;g.invoke('hurt_player',[1,1,0]);
        if(s.status!=='fallen' || s.profile.gold!==gold-Math.min(30,Math.ceil(gold/4)))
            throw Error('Defeat should still deduct the usual gold');
        for(let tick=0;tick<90;tick++)g.step({});
        if(!s.hud.some(item=>item.text==='Press Enter to respawn') ||
            s.hud.some(item=>item.text?.includes('return to the village')))
            throw Error('Defeat should show the Enter respawn prompt with an outdoor checkpoint');
        g.paused=true;
    }""")
    page.locator("canvas[data-rune-sprite2d]").focus()
    page.keyboard.press("Enter")
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        const crown=s.restoration_points.find(point=>point.index===5);
        if(s.room!=='field' || s.player.x!==crown.x || s.player.y!==crown.y+30 ||
            s.hp!==s.max_hp || !s.rebirth_ticks)
            throw Error('Enter should respawn the player at the outdoor dungeon stone');
        g.flushSave();
    }""")
    reloaded = page.context.new_page()
    try:
        reloaded.goto(page.url, wait_until="networkidle")
        reloaded.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        assert reloaded.evaluate("""() => {
            const g=__RuneSprite2D,s=g.app.state;
            if(s.profile.active_checkpoint!==5 || !s.profile.checkpoints[0] || !s.profile.checkpoints[7])return false;
            g.invoke('start');
            const crown=s.restoration_points.find(point=>point.index===5);
            if(s.player.x!==crown.x || s.player.y!==crown.y+30 || crown.sprite!=='checkpoint/active')return false;
            g.invoke('toggle_atlas');
            return s.atlas_entries[s.atlas_choice].name==='Crown Restoration Stone' &&
                s.hud.some(item=>item.id==='map_checkpoint_0' && item.sprite==='checkpoint/map') &&
                s.hud.some(item=>item.id==='map_checkpoint_5' && item.sprite==='checkpoint/map/active') &&
                s.hud.some(item=>item.id==='map_checkpoint_7' && item.sprite==='checkpoint/map');
        }"""), "Continue after reload should start at the saved restoration point"
    finally:
        reloaded.close()
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile=window.evergreenCheckpointProfile;delete window.evergreenCheckpointProfile;
        g.invoke('travel',['village',0]);
    }""")


def check_warp_stone(page):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        window.evergreenWarpProfile=JSON.parse(JSON.stringify(s.profile));
        s.profile.map_known=s.profile.map_known.filter(id=>id!=='stone_5');
        s.profile.checkpoints.fill(false);
        s.profile.active_checkpoint=-1;
        g.invoke('travel',['field',1]);
        for(const index of [6,7])g.invoke('use_restoration_point',[s.restoration_points[index]]);
        const discover=index=>{
            const stone=s.waystones[index];
            evergreenWalkTo(stone.x,stone.y+35);
        };
        const select=index=>{
            const row=s.atlas_entries.findIndex(site=>site.id==='stone_'+index);
            if(row<0)throw Error('The approached waystone should be discovered');
            g.invoke('select_atlas_entry',[row]);g.invoke('refresh_hud');
        };
        discover(0);g.invoke('toggle_atlas');select(0);
        if(s.hud.some(item=>item.id==='atlas_fast_travel') ||
            !s.hud.some(item=>item.text==='Warp Stone: below the Drowned Temple'))
            throw Error('Before the treasure, the atlas should give a clue and show no warp action');
        const checkpointRow=s.atlas_entries.findIndex(site=>site.id==='checkpoint_7');
        g.invoke('select_atlas_entry',[checkpointRow]);g.invoke('refresh_hud');
        if(checkpointRow<0 || s.hud.some(item=>item.id==='atlas_fast_travel'))
            throw Error('A lit restoration stone still needs the Warp Stone');
        select(0);
        const start={x:s.player.x,y:s.player.y};
        g.invoke('onKey',['Enter']);
        if(s.menu || s.player.x!==start.x || s.player.y!==start.y)
            throw Error('A discovered waystone should not allow fast travel before the Warp Stone');

        g.invoke('travel',['dungeon',1]);
        evergreenSolvePuzzle(true);
        evergreenWalkTo(720,375);g.invoke('interact');
        evergreenFinishTide();
        evergreenEnter(s.warp_stairs_x,s.warp_stairs_y,'stairs');
        if(s.cellar_region!==1 || !s.cave_active || !s.area_name.includes('Sunken Reliquary'))
            throw Error('The Temple stairs should descend into a separate hidden chamber');
        evergreenWalkTo(1260,350);g.invoke('interact');
        if(s.profile.warp_stone || s.grove_chest_ticks)throw Error('The hidden treasure should be guarded');
        for(const enemy of s.enemies)g.invoke('hit_enemy',[enemy,100,1,0]);
        g.invoke('interact');
        const opening=s.grove_chest_ticks;
        if(!opening || s.profile.warp_stone)throw Error('The chest should open before awarding the Warp Stone');
        for(let tick=0;tick<opening;tick++)g.step({});
        if(!s.profile.warp_stone || s.profile.grove_chest || !s.hud.some(item=>item.id==='pickup_reward' && item.sprite==='item/warp_stone'))
            throw Error('The Warp Stone should be a distinct overhead treasure pickup');
        const hold=s.pickup_ticks;
        for(let tick=0;tick<hold;tick++)g.step({});
        evergreenWalkTo(95,350);g.invoke('interact');
        if(s.cellar_region!==-1 || s.region!==1 || !s.puzzle || !s.tide_north || !s.tide_south || !s.tide_high ||
            !s.walls.some(wall=>wall.kind==='tide_barrier' && wall.y===349))
            throw Error('The way back upstairs should keep the Temple water level and bells');
        g.invoke('toggle_atlas');select(0);
        if(s.hud.some(item=>item.id==='atlas_fast_travel'))throw Error('Warping should start outdoors');
        const dungeonCheckpoint=s.atlas_entries.findIndex(site=>site.id==='checkpoint_7');
        g.invoke('select_atlas_entry',[dungeonCheckpoint]);g.invoke('refresh_hud');
        g.invoke('warp_to_site',[s.atlas_entries[dungeonCheckpoint]]);
        if(s.hud.some(item=>item.id==='atlas_fast_travel') || s.warp_ticks)
            throw Error('A checkpoint cannot be warped to from inside a dungeon');
        g.invoke('close_atlas');g.invoke('travel',['village',0]);
        g.invoke('toggle_satchel');
        if(!s.hud.some(item=>item.id==='satchel_warp_stone'))throw Error('The treasure should appear in the satchel');
        g.invoke('close_satchel');
        discover(1);g.invoke('toggle_atlas');select(0);
        if(!s.hud.some(item=>item.id==='atlas_fast_travel') || s.atlas_entries.some(site=>site.id==='stone_5'))
            throw Error('The atlas should offer warp only to discovered waystones');
        const before={x:s.player.x,y:s.player.y,gold:s.profile.gold,checkpoint:s.profile.active_checkpoint};
        g.invoke('warp_to_site',[s.map_sites.find(site=>site.id==='stone_5')]);
        if(s.menu!=='atlas' || s.player.x!==before.x || s.player.y!==before.y)
            throw Error('An undiscovered waystone must remain locked');
        const gather=evergreenCueCount('oscillator',346);
        g.invoke('onKey',['Enter']);
        if(!s.warp_ticks || s.menu || s.player.x!==before.x || s.player.y!==before.y ||
            !s.item_art.some(item=>item.id==='warp_raised_stone') || !s.lighting.some(item=>item.id==='warp_stone_glow') ||
            evergreenCueCount('oscillator',346)!==gather+1)
            throw Error('The Warp Stone should glow and sound its cue before departure');
        for(let tick=0;tick<s.warp_departure_ticks-2;tick++)g.step({left:true});
        if(s.player.alpha!==0 || s.pip.alpha!==0 || !s.effects.some(item=>item.id==='warp_swirl') ||
            s.player.x!==before.x || s.player.y!==before.y)
            throw Error('The hero and Pip should vanish in the swirl before leaving');
        const chime=evergreenAudioWaves.sine || 0;
        g.step({});g.step({});
        const target=s.waystones[0];
        if(s.status!=='playing' || Math.hypot(s.player.x-target.x,s.player.y-target.y)>65 ||
            s.profile.gold!==before.gold || s.profile.active_checkpoint!==before.checkpoint)
            throw Error('Warp should land beside the selected waystone and preserve the purse and checkpoint');
        if(s.player.alpha!==0 || s.pip.alpha!==0 || (evergreenAudioWaves.sine || 0)<chime+4)
            throw Error('The arrival chime should start before the party reappears');
        for(let tick=0;tick<8;tick++)g.step({});
        if(s.player.alpha<=0 || s.player.alpha>=1 || s.pip.alpha<=0 || !s.effects.some(item=>item.id==='warp_swirl'))
            throw Error('Both characters should fade in through the arrival swirl');
        const remaining=s.warp_ticks;
        for(let tick=0;tick<remaining;tick++)g.step({});
        if(s.player.alpha!==1 || s.pip.alpha<=0 || s.effects.some(item=>item.id==='warp_swirl'))
            throw Error('The party should be visible and the warp effect should clear');
        g.invoke('toggle_atlas');select(1);
    }""")
    click_canvas(page, 650, 572)
    assert page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state,target=s.waystones[1];
        const remaining=s.warp_ticks;
        for(let tick=0;tick<remaining;tick++)g.step({});
        g.flushSave();
        return s.menu==='' && Math.hypot(s.player.x-target.x,s.player.y-target.y)<=65;
    }"""), "The atlas Warp button should travel to the selected waystone"
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        g.invoke('toggle_atlas');
        const shop=s.atlas_entries.findIndex(site=>site.id==='checkpoint_6');
        const dormant=s.map_sites.find(site=>site.id==='checkpoint_4');
        if(shop<0 || s.atlas_entries.some(site=>site.id===dormant.id))
            throw Error('Only activated restoration stones should be selectable');
        g.invoke('warp_to_site',[dormant]);
        if(s.warp_ticks || s.menu!=='atlas')throw Error('Dormant stones must reject direct warp attempts');
        g.invoke('select_atlas_entry',[shop]);g.invoke('refresh_hud');
        if(!s.hud.some(item=>item.id==='atlas_fast_travel') || s.profile.active_checkpoint!==7)
            throw Error('A lit stone should offer Warp even when it is not the active checkpoint');
        const gold=s.profile.gold;
        s.hp=2;
        g.invoke('onKey',['Enter']);
        if(!s.warp_ticks)throw Error('Enter should begin the restoration-stone warp');
        for(let tick=s.warp_ticks;tick>0;tick--)g.step({});
        const point=s.restoration_points[6];
        if(Math.hypot(s.player.x-point.x,s.player.y-point.y)>65 ||
            s.hp!==2 || s.profile.gold!==gold || s.profile.active_checkpoint!==7)
            throw Error('Warping to a lit stone should preserve light, gold and the active respawn point');
        g.invoke('toggle_atlas');
        if(s.atlas_entries[s.atlas_choice].id!=='checkpoint_7' || !s.hud.some(item=>item.id==='atlas_fast_travel'))
            throw Error('The active respawn point should also offer the Warp button');
    }""")
    click_canvas(page, 650, 572)
    assert page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        if(!s.warp_ticks)return false;
        for(let tick=s.warp_ticks;tick>0;tick--)g.step({});
        const point=s.restoration_points[7];
        return s.menu==='' && s.profile.active_checkpoint===7 &&
            Math.hypot(s.player.x-point.x,s.player.y-point.y)<=65;
    }"""), "The atlas Warp button should travel to the active restoration stone"
    reloaded = page.context.new_page()
    try:
        reloaded.goto(page.url, wait_until="networkidle")
        reloaded.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        assert reloaded.evaluate("__RuneSprite2D.app.state.profile.warp_stone"), "The Warp Stone must survive reload"
    finally:
        reloaded.close()
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile=window.evergreenWarpProfile;delete window.evergreenWarpProfile;
        g.invoke('travel',['village',0]);
    }""")


def check_field_discoveries(page):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        window.evergreenFieldProfile=JSON.parse(JSON.stringify(s.profile));
        g.paused=true;
        s.profile.map_known=s.profile.map_known.filter(id=>!id.startsWith('field_'));
        s.profile.gear[0]=true;s.profile.gear[2]=true;
        s.profile.bombs=0;s.profile.arrows=0;s.profile.potions=0;
        g.invoke('travel',['village',0]);
        g.invoke('toggle_atlas');
        if(s.atlas_entries.some(site=>site.kind==='field_cache'))
            throw Error('The atlas should conceal unvisited field caches');
        g.invoke('close_atlas');
        for(const [i,site] of s.field_discoveries.entries()){
            evergreenWalkTo(site.x,site.y+30);
            const guards=s.enemies.filter(e=>e.discovery===i);
            const chest=s.landmarks.find(e=>e.kind==='field_cache' && e.index===i);
            const roles=new Set(guards.map(e=>e.kind));
            if(guards.length!==3 || roles.size!==3 || chest?.sprite!=='chest')
                throw Error(site.name+' needs three types of guard and a closed cache');
            g.invoke('toggle_atlas');
            const entry=s.atlas_entries.findIndex(entry=>entry.id==='field_'+i);
            if(entry<0)throw Error(site.name+' should appear on approach');
            g.invoke('select_atlas_entry',[entry]);g.invoke('refresh_hud');
            if(!s.hud.some(item=>item.text==='Guarded cache'))
                throw Error(site.name+' should show cache status on the atlas');
            g.invoke('close_atlas');
            const previousGold=s.profile.gold;
            if(!s.interaction_label.includes('Ward active') ||
                !s.lighting.some(a=>a.id==='monster_ward_field_cache' && a.x===chest.x))
                throw Error(site.name+' should show a visible ward while guards remain');
            g.invoke('interact');
            if(s.profile.gold!==previousGold || s.profile.field_caches[i] ||
                !s.notice.includes(site.name))
                throw Error(site.name+' must require settling its guards');
            for(const guard of guards)g.invoke('hit_enemy',[guard,guard.hp,1,0]);
            g.invoke('interact');
            if(s.profile.gold!==previousGold+site.gold || !s.profile.field_caches[i] ||
                chest.sprite!=='chest/open' || !s.notice.includes(site.line))
                throw Error(site.name+' should pay its reward and reveal its note');
            g.invoke('interact');
            if(s.profile.gold!==previousGold+site.gold || s.notice!==site.line)
                throw Error(site.name+' should let players reread its note without paying twice');
        }
        if(s.profile.bombs!==3 || s.profile.arrows!==8 || s.profile.potions!==2)
            throw Error('Field caches should stock the appropriate supplies');
        g.invoke('toggle_atlas');
        const entry=s.atlas_entries.findIndex(entry=>entry.id==='field_3');
        g.invoke('select_atlas_entry',[entry]);g.invoke('refresh_hud');
        if(!s.hud.some(item=>item.text==='Cache collected'))
            throw Error('The atlas should record collected caches');
        g.invoke('close_atlas');
        g.flushSave();
    }""")
    reloaded = page.context.new_page()
    try:
        reloaded.goto(page.url, wait_until="networkidle")
        reloaded.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        assert reloaded.evaluate("""() => {
            const g=__RuneSprite2D,s=g.app.state;
            g.invoke('travel',['village',0]);
            return s.profile.field_caches.every(Boolean) && s.profile.map_known.includes('field_3') &&
                s.enemies.every(enemy=>enemy.discovery==null) &&
                s.landmarks.filter(item=>item.kind==='field_cache' && item.sprite==='chest/open').length===4;
        }"""), "Collected field caches must stay open and their guards must stay settled"
    finally:
        reloaded.close()
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile=window.evergreenFieldProfile;delete window.evergreenFieldProfile;
        g.invoke('travel',['village',0]);
        g.flushSave();
    }""")



def check_necklace_of_riz(page):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        window.evergreenRizProfile=JSON.parse(JSON.stringify(s.profile));
        g.invoke('travel',['dungeon',4]);g.paused=false;
        s.invulnerable=10000;
        evergreenSolvePuzzle(true);
        const seed=[s.root_seed.x,s.root_seed.y];
        s.dungeon_read=true;
        const at=(x,y)=>{evergreenWalkTo(x,y);g.invoke('interact');};
        at(s.riz_door_x,s.riz_door_y+22);
        if(s.entry_target?.kind!=='riz_door' || !s.entry_ticks)
            throw Error('The hidden gallery door should begin an entrance animation');
        const entry=s.entry_ticks;
        for(let i=0;i<entry;i++)g.step({});
        if(s.cellar_region!==4 || !s.area_name.includes('Chamber of Riz') || s.enemies.length)
            throw Error('The hidden door should lead to a separate stone puzzle');
        const start=[s.player.x,s.player.y];
        s.player.x=1045;s.player.y=350;
        g.invoke('move_player',[12,0]);
        if(s.player.x!==1045)throw Error('The necklace seal must physically block the chest');
        [s.player.x,s.player.y]=start;
        at(780,416);
        if(s.riz_stones[1].y!==378)throw Error('The moon stone should collide with the pier');
        at(636,349);
        if(s.riz_stones[0].y!==234)throw Error('Pushing should move the stone and its collision footprint');
        at(425,375);
        if(s.riz_stones[0].y!==306 || s.riz_stones[1].x!==780)
            throw Error('The room reset must restore both stones');
        at(636,349);at(594,234);at(664,234);
        if(s.riz_solved)throw Error('One matching rune must leave the seal closed');
        at(824,378);at(752,378);
        if(!s.riz_solved || s.walls.some(w=>w.kind==='riz_seal'))
            throw Error('Matching both runes should open the seal');
        at(s.riz_chest_x,s.riz_chest_y);
        if(!s.profile.riz_necklace || !s.hud.some(a=>a.id==='pickup_reward' && a.sprite==='item/riz_necklace'))
            throw Error('The chest should award the Necklace of Riz with an overhead reveal');
        for(let i=s.pickup_ticks;i>0;i--)g.step({});
        g.invoke('toggle_satchel');
        if(!s.hud.some(a=>a.id==='satchel_riz_necklace'))
            throw Error('The satchel should show the necklace and its control');
        g.invoke('close_satchel');
        at(100,350);
        if(s.cellar_region!==-1 || s.region!==4 || !s.puzzle || !s.dungeon_read ||
            s.root_seed.x!==seed[0] || s.root_seed.y!==seed[1])
            throw Error('Returning through the door must preserve progress in the Root Cathedral');
        const base={...s.enemies[0],hp:8,max_hp:8,visible:true,phase:'casting',boss:false};
        s.player.x=700;s.player.y=350;s.face_x=1;s.face_y=0;s.invulnerable=10000;
        s.enemies=[[823,350],[580,350],[705,468],[873,350]].map(([x,y])=>({...base,x,y}));
        s.walls=[{x:677,y:398,w:49,h:18}];
        const firstId=s.swing_id;
        g.step({fire:true});
        if(s.swing_id!==firstId+1 || !s.sword_ticks || s.spin_charge)
            throw Error('Holding sword should begin with one immediate regular swing');
        for(let i=0;i<24;i++)g.step({fire:true});
        if(s.sword_ticks || s.spin_charge || s.spin_ticks)
            throw Error('The spin charge must wait for the regular swing to finish');
        for(let i=0;i<s.spin_charge_goal;i++)g.step({fire:true});
        if(s.spin_charge!==s.spin_charge_goal || s.swing_id!==firstId+1 ||
            s.enemies.some(enemy=>enemy.hp!==8) || !s.effects.some(a=>a.id==='riz_charge_ring'))
            throw Error('Continuing to hold should charge without repeating the opening swing');
        g.step({});
        if(!s.spin_ticks || s.swing_id!==firstId+2)
            throw Error('Releasing a full charge should start one spin immediately');
        for(let i=0;i<4;i++)g.step({});
        const hit=8-(s.profile.memories>=3 ? 4 : 3);
        if(s.enemies[0].hp!==hit || s.enemies[1].hp!==hit ||
            s.enemies[2].hp!==8 || s.enemies[3].hp!==8 ||
            !s.sword_effects.some(a=>a.id==='riz_spin_wave'))
            throw Error('The spin should hit all directions at long range while respecting cover');
        for(let i=0;i<50;i++)g.step({});
        if(s.enemies[0].hp!==hit || s.enemies[1].hp!==hit)
            throw Error('One spin must only hit an enemy once');
        const tapId=s.swing_id;
        g.step({fire:true});g.step({});
        if(!s.sword_ticks || s.spin_ticks || s.swing_id!==tapId+1)
            throw Error('A quick tap and release should still produce exactly one slash');
        for(let i=0;i<30;i++)g.step({});
        for(let i=0;i<72 && s.spin_charge!==s.spin_charge_goal;i++)g.step({fire:true});
        if(s.spin_charge!==s.spin_charge_goal)throw Error('The next held swing should recharge the spin');
        g.step({power:true});
        if(!s.dodge_ticks || s.spin_ticks || s.spin_charge || s.spin_buffer)
            throw Error('A dodge should cancel the charged spin even on release');
        g.flushSave();
    }""")
    reloaded = page.context.new_page()
    try:
        reloaded.goto(page.url, wait_until="networkidle")
        reloaded.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        assert reloaded.evaluate("__RuneSprite2D.app.state.profile.riz_necklace"),             "The Necklace of Riz should survive reload"
    finally:
        reloaded.close()
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile=window.evergreenRizProfile;delete window.evergreenRizProfile;
        g.invoke('travel',['village',0]);
    }""")



def check_full_satchel(page, screenshot):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        window.evergreenSatchelProfile=JSON.parse(JSON.stringify(s.profile));
        window.evergreenSatchelTool=s.selected_item;
        s.profile.gear=[true,true,true,true];
        s.profile.spells=[true,true];
        s.profile.potions=3;s.profile.glowdust=6;
        s.profile.shield=true;s.profile.blue_armor=true;s.profile.riz_necklace=true;
        s.profile.warp_stone=true;s.profile.lost_ruby=2;
        g.invoke('toggle_satchel');
        const tiles=s.hud.filter(a=>a.id?.startsWith('satchel_tile_'));
        const panel=s.hud.find(a=>a.id==='satchel_detail');
        const overlaps=(a,b)=>a.x<b.x+b.w && a.x+a.w>b.x && a.y<b.y+b.h && a.y+a.h>b.y;
        if(tiles.length!==13 || tiles.some((a,i)=>!panel || overlaps(a,panel) || a.y+a.h>520 ||
            tiles.slice(i+1).some(b=>overlaps(a,b))))
            throw Error('A full satchel should show every owned item without overlapping the inspector');
    }""")
    def select_item(item):
        tile = page.evaluate("""item => __RuneSprite2D.app.state.hud.find(a=>a.id==='satchel_tile_'+item)""", item)
        click_canvas(page, tile["x"] + tile["w"] / 2, tile["y"] + tile["h"] / 2)

    select_item("riz_necklace")
    assert page.evaluate("""() => {
        const s=__RuneSprite2D.app.state;
        return s.hud.some(a=>a.id==='satchel_preview_riz_necklace' && a.scale>1.5) &&
            s.hud.some(a=>a.text?.includes('keep holding')) &&
            !s.hud.some(a=>a.id==='satchel_equip');
    }"""), "The necklace should have a large preview and its own instructions"
    if screenshot:
        capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-full-satchel{screenshot.suffix}"))
    select_item("ward")
    assert page.evaluate("__RuneSprite2D.app.state.profile.spell") == 1
    select_item("tool_3")
    click_canvas(page, 723, 472)
    assert page.evaluate("__RuneSprite2D.app.state.selected_item") == 3
    assert page.evaluate("__RuneSprite2D.app.state.menu") == ""
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile=window.evergreenSatchelProfile;delete window.evergreenSatchelProfile;
        s.selected_item=window.evergreenSatchelTool;delete window.evergreenSatchelTool;
        g.invoke('refresh_hud');
    }""")



def check_whip_and_pond(page):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        window.evergreenWhipProfile=JSON.parse(JSON.stringify(s.profile));
        s.profile.gear[1]=true;
        s.profile.blue_armor=false;
        g.invoke('travel',['dungeon',3]);g.paused=false;s.invulnerable=10000;
        evergreenSolvePuzzle(true);
        const at=(x,y)=>{evergreenWalkTo(x,y);g.invoke('interact');};
        at(s.whip_door_x,s.whip_door_y+22);
        if(s.entry_target?.kind!=='whip_door' || !s.entry_ticks)
            throw Error('The Mirror Sanctuary door should open onto the Stillwater Vault');
        for(let i=s.entry_ticks;i>0;i--)g.step({});
        if(s.cellar_region!==3 || !s.area_name.includes('Stillwater Vault'))
            throw Error('The vault must be a separate side room');
        at(s.whip_chest_x,s.whip_chest_y);
        if(!s.profile.gear[3] || !s.hud.some(a=>a.id==='pickup_reward' && a.sprite==='item/whip'))
            throw Error('The whip chest should teach the new item with an overhead reveal');
        for(let i=s.pickup_ticks;i>0;i--)g.step({});
        g.invoke('toggle_satchel');
        if(!s.hud.some(a=>a.sprite==='item/whip'))throw Error('The whip should appear in the satchel');
        g.invoke('close_satchel');

        const shore=s.pond_x-30, pondY=s.pond_y+s.pond_h/2;
        const crystal=()=>s.drops.find(item=>item.pond);
        evergreenWalkTo(shore,pondY);
        g.invoke('move_player',[26,0]);
        if(s.player.x!==shore)throw Error('The pond should block walking to its crystal');
        const oldX=crystal().x,oldLight=s.max_hp;
        s.face_x=1;s.face_y=0;
        g.invoke('equip_boomerang');
        g.step({tool:true});
        const splashes=evergreenCueCount('filter',1480);
        let dragged=false, splashed=false;
        for(let i=0;i<85;i++){
            g.step({});
            if(crystal()?.tugged_by && crystal().x<oldX)dragged=true;
            if(!crystal()?.tugged_by && s.water.some(a=>a.id==='pond_crystal_splash' && a.x===crystal()?.x) &&
                s.water.some(a=>a.id==='pond_crystal_droplet'))splashed=true;
        }
        if(!dragged || !splashed || evergreenCueCount('filter',1480)!==splashes+1 ||
            crystal().x>=oldX || crystal().tugged_by || s.profile.pond_crystal ||
            s.max_hp!==oldLight || !s.chat_text.includes('too heavy for the boomerang'))
            throw Error('The boomerang should tug and drop the crystal with a splash and Pip’s hint');

        g.invoke('equip_whip');g.invoke('refresh_hud');
        if(!s.hud.some(item=>item.id==='equipped_tool' && item.sprite==='item/whip'))
            throw Error('The equipped whip should have its own HUD icon');
        evergreenWalkTo(shore,pondY);s.face_x=1;s.face_y=0;g.step({tool:true});
        let reeling=false;
        const wake=new Set();
        for(let i=0;i<45 && !s.profile.pond_crystal;i++){
            g.step({});
            if(crystal()?.tugged_by && s.sword_effects.some(a=>a.id==='whip_lash'))reeling=true;
            for(const mark of s.water)if(mark.id==='pond_crystal_ripple')wake.add(mark.x);
        }
        if(wake.size<2 || !reeling || !s.profile.pond_crystal || crystal() || s.max_hp!==oldLight+1 || s.hp!==s.max_hp ||
            !s.hud.some(a=>a.id==='pickup_reward' && a.sprite==='life/crystal'))
            throw Error('The whip should leave a rippling wake, then award permanent life on shore');
        for(let i=s.pickup_ticks;i>0;i--)g.step({});
        if(s.pond_marks.length || s.water.some(a=>a.id==='pond_crystal_ripple'))
            throw Error('Ripples should fade while the crystal pickup plays');
        at(100,350);
        if(s.cellar_region!==-1 || s.region!==3 || !s.puzzle || !s.mirror_slopes.every(Boolean))
            throw Error('Leaving the vault must preserve the Mirror Sanctuary puzzle');

        s.player.x=700;s.player.y=300;s.face_x=1;s.face_y=0;s.item_cd=0;
        s.invulnerable=10000;
        const enemy={...s.enemies[0],x:904,y:300,hp:8,max_hp:8,visible:true,boss:false,phase:'casting'};
        s.enemies=[enemy];
        const stopWall={x:782,y:270,w:18,h:60};
        s.walls=[stopWall];
        g.step({tool:true});for(let i=0;i<28;i++)g.step({});
        if(enemy.hp!==8)throw Error('The whip must stop at solid walls');
        s.walls=[];s.item_cd=0;
        g.step({tool:true});for(let i=0;i<29;i++)g.step({});
        if(enemy.hp!==6)throw Error('The whip should deal one hit at long range');
        s.enemies=[];s.item_cd=0;s.face_x=0;s.face_y=1;
        const gold=s.profile.gold;
        s.drops=[{x:700,y:456,value:4}];
        g.step({tool:true});for(let i=0;i<29;i++)g.step({});
        if(s.profile.gold!==gold+4 || s.drops.length)
            throw Error('The whip should retrieve regular drops as well as the crystal');
        g.flushSave();
    }""")
    reloaded = page.context.new_page()
    try:
        reloaded.goto(page.url, wait_until="networkidle")
        reloaded.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        assert reloaded.evaluate("""() => {
            const g=__RuneSprite2D,s=g.app.state;
            g.invoke('start');
            return s.profile.gear[3] && s.profile.pond_crystal &&
                s.max_hp===4+s.profile.boss_crystals.filter(Boolean).length;
        }"""), "The whip and pond crystal must both survive reloading"
    finally:
        reloaded.close()
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile=window.evergreenWhipProfile;delete window.evergreenWhipProfile;
        g.invoke('update_capacity');s.hp=s.max_hp;
        g.invoke('travel',['village',0]);
    }""")



def check_horse_rescue(page, screenshot):
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        window.evergreenHorseProfile=JSON.parse(JSON.stringify(s.profile));
        s.profile.gear[3]=true;
        g.invoke('travel',['field',3]);g.paused=false;s.invulnerable=10000;
        evergreenWalkTo(s.horse_bog_x-98,s.horse_bog_y);
        const ward=()=>s.lighting.find(item=>item.id==='monster_ward_horse_tether');
        const guards=s.enemies.filter(enemy=>enemy.horse_guard);
        if(!s.profile.map_known.includes('mire_hollow') || guards.length!==3 || !ward() ||
            !s.interaction_label.includes('Ward active'))
            throw Error('Mire Hollow should reveal a horse protected by three local echoes and a purple ward');
        g.invoke('whistle_for_horse');
        if(s.horse_call_ticks || Math.hypot(s.horse.x-s.horse_bog_x,s.horse.y-s.horse_bog_y)>0)
            throw Error('Whistling should leave the trapped horse in the bog');
        for(const guard of guards)guard.phase='casting';
        g.invoke('equip_whip');s.face_x=1;s.face_y=0;
        g.step({tool:true});for(let i=0;i<29;i++)g.step({});
        if(s.profile.horse_rescued || !ward() || !s.chat_text.includes('Clear the echoes'))
            throw Error('The whip must not free the horse while the ward is active');
        for(const guard of guards.slice(0,2))g.invoke('hit_enemy',[guard,guard.hp,1,0]);
        g.invoke('refresh_hud');
        if(!s.interaction_label.includes('Ward active'))throw Error('Every local guard must be defeated');
        const last=guards[2];
        g.invoke('hit_enemy',[last,last.hp,1,0]);g.invoke('refresh_hud');
        const alpha=ward()?.alpha;
        if(s.interaction_label!=='Inspect the trapped horse' || !alpha)
            throw Error('The final guard should unlock the horse and begin fading the ward');
        for(let i=0;i<16;i++)g.step({});
        if(ward() || s.profile.horse_rescued)
            throw Error('The ward should fade, and the horse should still need the whip');
        g.step({tool:true});
        for(let i=0;i<45 && (!s.profile.horse_rescued || s.horse_pull_ticks);i++)g.step({});
        if(!s.profile.horse_rescued || s.horse_pull_ticks || Math.abs(s.player.x-s.horse.x)>55 ||
            s.landmarks.some(item=>item.kind==='horse_tether' && item.visible))
            throw Error('The whip should pull the horse onto the bank');
        if(s.interaction_label!=='Mount the horse')throw Error('The rescued horse should be rideable');
        const horseAtRest=s.actors.find(a=>a.id==='horse');
        g.step({roll:true});
        const riderAtStart=s.actors.find(a=>a.sprite===s.player.sprite && a.depth===s.player.y);
        const horseAtStart=s.actors.find(a=>a.id==='horse');
        if(!s.horse_transfer || !s.horse_mounted || riderAtStart?.y!==s.player.y ||
            Math.abs(horseAtStart.x-horseAtRest.x)>1)
            throw Error('Mounting should start with the rider on the ground beside the horse');
        const start=s.player.x;
        g.step({left:true});
        if(start-s.player.x!==7 || s.horse.gait<=0 || s.horse.gait>=1)
            throw Error('Riding should move at full speed while the first stride eases in');
        let sawHop=false;
        for(let i=1;i<8;i++){
            g.step({left:true});
            const rider=s.actors.find(a=>a.sprite===s.player.sprite && a.depth===s.player.y);
            sawHop ||= s.player.sprite.startsWith('wanderer/saddle_hop') && rider?.y<s.player.y-10;
        }
        if(!sawHop || !g.config.sprites['wanderer/saddle_hop/blue'])
            throw Error('The rider should hop into the saddle with a pose in both palettes');
        if(!s.horse_mounted || start-s.player.x<54 || s.horse.x!==s.player.x ||
            !s.actors.some(a=>a.id==='horse') || s.hud.some(a=>a.id==='speech_bubble'))
            throw Error('Mounting should make the horse visible and increase travel speed');
        const origin={x:s.player.x,y:s.player.y};
        const heading=s.horse.heading;
        g.step({right:true});
        const turn=(s.horse.heading-heading+8)%8;
        if(s.player.x!==origin.x+7 || ![1,7].includes(turn) || s.horse.gait!==1)
            throw Error('A reversal should move immediately and turn the horse through an intermediate pose');
        for(let i=0;i<9;i++)g.step({left:true});
        const testOrigin={x:s.player.x,y:s.player.y};
        const directions=[
            [{right:true}, 'side', false, 'side'],
            [{down:true,right:true}, 'front_quarter', false, 'diagonal_down'],
            [{down:true}, 'front', false, 'wanderer'],
            [{down:true,left:true}, 'front_quarter', true, 'diagonal_down'],
            [{left:true}, 'side', true, 'side'],
            [{up:true,left:true}, 'back_quarter', true, 'diagonal_up'],
            [{up:true}, 'back', false, 'up'],
            [{up:true,right:true}, 'back_quarter', false, 'diagonal_up'],
        ];
        for(const [input,pose,mirrored,rider] of directions){
            const sprite='horse/'+pose;
            const frames=new Set();
            for(let tick=0;tick<24;tick++){
                Object.assign(s.player,testOrigin);
                g.step(input);
                const legs=s.actors.find(a=>a.id==='horse_legs');
                if(legs?.sprite.startsWith(sprite+'/legs/') && legs.flip_x===mirrored){
                    if(!g.config.sprites[legs.sprite])throw Error('Missing gallop art '+legs.sprite);
                    frames.add(legs.sprite.split('/').at(-1));
                }
            }
            const run=s.actors.find(a=>a.id==='horse');
            if(run?.sprite!==sprite || run.flip_x!==mirrored || !g.config.sprites[run.sprite] ||
                !['reach','plant','gather'].every(frame=>frames.has(frame)))
                throw Error('Wrong gallop sprite for '+JSON.stringify(input)+': '+JSON.stringify(run));
            if(s.player.sprite!==(rider==='wanderer' ? rider : 'wanderer/'+rider) || s.player.flip_x!==mirrored)
                throw Error('The rider should face the same way as the horse');
            if(input.down){
                const head=s.actors.findIndex(a=>a.id==='horse_head');
                const riderIndex=s.actors.findIndex(a=>a.sprite===s.player.sprite && a.depth===s.player.y);
                if(riderIndex<0 || head<=riderIndex || !g.config.sprites[s.actors[head].sprite])
                    throw Error('The horse head must draw in front of the rider when facing south');
            }
            const stopped={x:s.player.x,y:s.player.y};
            g.step({});
            if(s.horse.gait<=0 || s.horse.gait>=1 || s.player.x!==stopped.x || s.player.y!==stopped.y)
                throw Error('The rider should stop immediately while the gallop settles');
            for(let tick=0;tick<9;tick++)g.step({});
            const idle=s.actors.find(a=>a.id==='horse_legs');
            if(s.horse.gait!==0 || idle?.sprite!==sprite+'/legs/idle' || idle.flip_x!==mirrored)
                throw Error('The horse should settle into idle and hold its facing');
        }
        Object.assign(s.player,origin);
        for(let i=0;i<7;i++)g.step({left:true});
        Object.assign(s.player,origin);
        g.step({});
    }""")
    if screenshot:
        capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-horse{screenshot.suffix}"))
    whistles = page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        if(s.interaction_label!=='Dismount')throw Error('Riding should offer the dismount action');
        g.step({roll:true});
        const start=s.player.x;
        if(s.horse_mounted || !s.horse_transfer)throw Error('Dismounting should start the swing at once');
        g.step({left:true});
        if(Math.abs(start-s.player.x-2.7)>0.001)throw Error('Walking should respond during dismount');
        let sawSwing=false;
        for(let i=1;i<8;i++){
            g.step({left:true});
            const rider=s.actors.find(a=>a.sprite===s.player.sprite && a.depth===s.player.y);
            sawSwing ||= s.player.sprite.startsWith('wanderer/saddle_swing') &&
                Math.abs(rider?.x-s.player.x)>6 && rider?.y<s.player.y;
        }
        if(start-s.player.x>=25 || !sawSwing || !g.config.sprites['wanderer/saddle_swing/blue'])
            throw Error('Dismounting should restore walking speed while the rider swings down');
        g.step({});g.step({});
        if(s.horse_transfer || !s.actors.some(a=>a.sprite===s.player.sprite && a.y===s.player.y))
            throw Error('The rider should return to their ground pose within ten ticks');
        evergreenWalkTo(s.horse_bog_x-250,s.horse_bog_y+70);
        return evergreenCueCount('oscillator',970);
    }""")
    page.locator("canvas[data-rune-sprite2d]").focus()
    page.keyboard.press("l")
    page.evaluate("""whistles => {
        const g=__RuneSprite2D,s=g.app.state;
        const distance=()=>Math.hypot(s.horse.x-s.player.x,s.horse.y-s.player.y);
        const start=distance();
        if(start<=58 || !s.horse_call_ticks || evergreenCueCount('oscillator',970)!==whistles+1)
            throw Error('L should play a whistle and summon the distant horse');
        let sawGallop=false;
        for(let i=0;i<60 && s.horse_call_ticks;i++){
            g.step({});
            if(s.horse_call_running && distance()<start){
                const legs=s.actors.find(a=>a.id==='horse_legs');
                sawGallop ||= legs?.sprite.startsWith('horse/front_quarter/legs/') &&
                    !legs.sprite.endsWith('/idle') && legs.flip_x;
            }
        }
        if(!sawGallop || s.horse_call_ticks || s.horse_mounted || distance()>44 ||
            s.interaction_label!=='Mount the horse')
            throw Error('The horse should gallop to within mounting range');
        evergreenWalkTo(s.horse_bog_x+110,s.horse_bog_y+30);
    }""", whistles)
    page.get_by_role("button", name="WHISTLE / L", exact=True).click()
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        if(!s.horse_call_ticks)throw Error('The Whistle button should summon the horse');
        for(let i=0;i<60 && s.horse_call_ticks;i++)g.step({});
        if(s.horse_call_ticks || Math.hypot(s.horse.x-s.player.x,s.horse.y-s.player.y)>44 ||
            s.interaction_label!=='Mount the horse')
            throw Error('The horse should arrive within reach across the bog');
        g.invoke('toggle_atlas');
        const index=s.atlas_entries.findIndex(site=>site.id==='mire_hollow');
        g.invoke('select_atlas_entry',[index]);g.invoke('refresh_hud');
        if(index<0 || !s.hud.some(item=>item.text==='Horse rescued'))
            throw Error('The atlas should record the rescued horse');
        g.invoke('close_atlas');
        g.flushSave();
    }""")
    reloaded = page.context.new_page()
    try:
        reloaded.goto(page.url, wait_until="networkidle")
        reloaded.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        assert reloaded.evaluate("""() => {
            const g=__RuneSprite2D,s=g.app.state;
            g.invoke('start');
            return s.profile.horse_rescued && !s.horse_mounted &&
                Math.hypot(s.horse.x-s.player.x,s.horse.y-s.player.y)<40 &&
                !s.enemies.some(e=>e.horse_guard);
        }"""), "The rescued horse should rejoin the hero after reload"
    finally:
        reloaded.close()
    page.evaluate("""() => {
        const g=__RuneSprite2D,s=g.app.state;
        s.profile=window.evergreenHorseProfile;delete window.evergreenHorseProfile;
        g.invoke('travel',['village',0]);
    }""")



def check(binary, screenshot, browser_name):
    with tempfile.TemporaryDirectory(prefix="evergreen-") as directory:
        html = subprocess.run(
            [str(binary), str(ROOT / "examples/games/sprite2d/evergreen/evergreen.rune"), "-o", "html"],
            capture_output=True, text=True, check=True,
        ).stdout
        Path(directory, "index.html").write_text(html, encoding="utf-8")
        server = ThreadingHTTPServer(
            ("127.0.0.1", 0), partial(QuietHandler, directory=directory),
        )
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as pw:
                browser = getattr(pw, browser_name).launch()
                context = browser.new_context(viewport={"width": 1100, "height": 1100})
                context.add_init_script("""window.evergreenFinishTide=(step=true)=>{
                    const g=__RuneSprite2D,s=g.app.state;
                    const ticks=s.tide_ticks;
                    for(let i=0;i<ticks;i++){
                        if(step)g.step({});
                        else g.invoke('advance_tide');
                    }
                    g.invoke('refresh_hud');
                };
                window.evergreenSolvePuzzle=(walk=false)=>{
                    const g=__RuneSprite2D,s=g.app.state;
                    const at=(x,y)=>{
                        if(walk)evergreenWalkTo(x,y);
                        else {s.player.x=x;s.player.y=y;}
                        g.invoke('interact');
                    };
                    const control=(i,dy=25)=>{
                        const entry=s.puzzle_controls[i];
                        at(entry.x,entry.y+dy);
                    };
                    if(s.final_dungeon){
                        control(0);control(0);
                        if(s.crown_pairs[0])throw Error('One carving cannot match itself');
                        control(3);
                        if(s.puzzle || !s.crown_pairs[0] || s.walls.some(w=>w.kind==='puzzle_seal'))
                            throw Error('The first pair should open the gallery without completing the Crown');
                        control(1);control(4);control(2);control(5);
                    } else if(s.region===0){
                        at(465,235);
                        if(s.sequence!==0)throw Error('A wrong lantern should reset the Grove');
                        for(const lamp of s.lanterns)at(lamp.x,lamp.y+30);
                    } else if(s.region===1){
                        const checkCrossings=(north,south)=>{
                            const player=[s.player.x,s.player.y];
                            for(const [lane,open] of [[247,north],[391,south]]){
                                s.player.x=367;s.player.y=lane;
                                g.invoke('move_player',[12,0]);
                                if((s.player.x>367)!==open)
                                    throw Error('The tide should physically swap the two crossings');
                            }
                            [s.player.x,s.player.y]=player;
                        };
                        const shape=id=>s.water.find(item=>item.id===id);
                        const surface=()=>shape('temple_water_surface').y;
                        const bridge=()=>shape('temple_floating_bridge').y;
                        const flooded=()=>shape('temple_causeway_water')?.w ?? 0;
                        const riseSound=evergreenCueCount('filter',1180);
                        checkCrossings(false,true);
                        control(0);
                        g.invoke('refresh_hud');
                        if(!s.tide_ticks || evergreenCueCount('filter',1180)!==riseSound+1 ||
                            !s.hud.some(item=>item.id==='temple_tide' && item.text==='WATER RISING'))
                            throw Error('Turning the wheel should start one soft water rush and show the rising tide');
                        checkCrossings(false,false);
                        const low={surface:surface(),bridge:bridge()};
                        const half=Math.floor(s.tide_duration/2);
                        const stepTide=()=>{
                            for(let i=0;i<half;i++){
                                if(walk)g.step({});
                                else g.invoke('advance_tide');
                            }
                            g.invoke('refresh_hud');
                        };
                        stepTide();
                        if(!(surface()<low.surface && bridge()<low.bridge && flooded()>0 && flooded()<196))
                            throw Error('The water and bridge should visibly rise before the lanes switch');
                        const midway={surface:surface(),bridge:bridge(),flooded:flooded()};
                        checkCrossings(false,false);
                        evergreenFinishTide(walk);
                        checkCrossings(true,false);
                        if(!(surface()<midway.surface && bridge()<midway.bridge && flooded()>midway.flooded))
                            throw Error('The bridge should reach the landings after the water rises');
                        control(2,20);
                        if(s.puzzle || !s.tide_north)throw Error('The north bell alone must not open the gallery');
                        const high={surface:surface(),bridge:bridge(),flooded:flooded()};
                        control(1);
                        if(evergreenCueCount('filter',1180)!==riseSound+2)
                            throw Error('Lowering the water should play the rush again');
                        checkCrossings(false,false);
                        stepTide();
                        if(!(surface()>high.surface && bridge()>high.bridge && flooded()>0 && flooded()<high.flooded))
                            throw Error('The causeway should emerge gradually as the bridge sinks');
                        evergreenFinishTide(walk);
                        checkCrossings(false,true);
                        if(flooded()!==0)throw Error('Low water should fully expose the causeway');
                        control(3,20);
                        if(!s.tide_south)throw Error('Low water must expose the south bell');
                    } else if(s.region===2){
                        control(1);
                        if(s.ember_timer || s.puzzle_controls[1].lit)
                            throw Error('The steam valve should be cold before the furnace is pumped');
                        control(0);control(1);
                        if(!s.ember_timer || !s.puzzle_controls[1].lit || s.puzzle)
                            throw Error('The furnace requires both valves while hot');
                        control(2);
                    } else if(s.region===3){
                        control(0);
                        g.invoke('refresh_hud');
                        if(s.puzzle || !s.effects.some(e=>e.x1===305 && e.y1===291 && e.y2===419))
                            throw Error('The first mirror should send light to the second');
                        control(1,-26);
                        g.invoke('refresh_hud');
                        if(!s.effects.some(e=>e.x1===305 && e.x2===700 && e.y2===419))
                            throw Error('The second mirror should hit the receiver');
                    } else if(s.region===4){
                        at(500,384);at(451,265);
                        if(s.root_seed.x!==s.root_socket_x || s.root_seed.y!==s.root_socket_y)
                            throw Error('Pushing the seed should move it physically onto the socket');
                    }
                    if(!s.puzzle)throw Error('Unsolvable dungeon puzzle '+s.region);
                };""")
                context.add_init_script("""window.evergreenSolveTrial=(walk=false)=>{
                    const g=__RuneSprite2D,s=g.app.state;
                    const approach=(x,y)=>{
                        if(walk)evergreenWalkTo(x,y);
                        else {s.player.x=x;s.player.y=y;}
                    };
                    approach(s.trial_rack_x,s.trial_rack_y);
                    const gear=JSON.stringify(s.profile.gear), bombs=s.profile.bombs, arrows=s.profile.arrows;
                    const tool=s.trial_tool;
                    g.invoke('interact');
                    if(JSON.stringify(s.profile.gear)!==gear || s.profile.bombs!==bombs || s.profile.arrows!==arrows)
                        throw Error('Trial instructions must not lend tools or ammunition');
                    s.profile.gear[tool]=true;
                    if(tool===0)s.profile.bombs=Math.max(1,bombs);
                    if(tool===2)s.profile.arrows=Math.max(1,arrows);
                    g.invoke('interact');
                    approach(1760,350);
                    s.face_x=1;s.face_y=0;s.item_cd=0;s.sword_ticks=0;s.dodge_ticks=0;
                    g.invoke('use_item');
                    for(let tick=0;tick<Math.max(62,s.bomb_fuse_ticks);tick++)g.invoke('update_items');
                    g.invoke('refresh_hud');
                    if(!s.trial_done || !s.dungeon_sanctum_open)
                        throw Error('The trial tool must open the sanctum after the echoes are settled');
                    if(s.profile.bombs!==(tool===0 ? Math.max(1,bombs)-1 : bombs) ||
                        s.profile.arrows!==(tool===2 ? Math.max(1,arrows)-1 : arrows))
                        throw Error('Gallery trials must consume owned ammunition only');
                    s.profile.gear=JSON.parse(gear);s.profile.arrows=arrows;s.profile.bombs=bombs;
                };""")
                context.add_init_script(SILENCE_AUDIO_OUTPUT + """(() => {
                    window.evergreenAudioNodes={};
                    window.evergreenAudioWaves={};
                    window.evergreenPitchParams=new WeakSet();
                    const cueCounts={};
                    const cueParams=new WeakMap();
                    window.evergreenCueCount=(kind,hz)=>cueCounts[kind+':'+hz] || 0;
                    const Audio=window.AudioContext || window.webkitAudioContext;
                    if(!Audio)return;
                    const setValue=AudioParam.prototype.setValueAtTime;
                    AudioParam.prototype.setValueAtTime=function(value,time) {
                        const kind=cueParams.get(this);
                        if(kind) {
                        const key=kind+':'+Math.round(value*1000)/1000;
                            cueCounts[key]=(cueCounts[key] || 0)+1;
                        }
                        return setValue.call(this,value,time);
                    };
                    for(const name of ['createConvolver','createDelay','createBiquadFilter',
                                       'createOscillator','createBufferSource']) {
                        const original=Audio.prototype[name];
                        Audio.prototype[name]=function(...args) {
                            evergreenAudioNodes[name]=(evergreenAudioNodes[name] || 0)+1;
                            const node=original.apply(this,args);
                            if(name==='createOscillator') {
                                evergreenPitchParams.add(node.detune);
                                cueParams.set(node.frequency,'oscillator');
                                const start=node.start;
                                node.start=function(...times) {
                                    evergreenAudioWaves[this.type]=(evergreenAudioWaves[this.type] || 0)+1;
                                    return start.apply(this,times);
                                };
                            } else if(name==='createBiquadFilter') {
                                cueParams.set(node.frequency,'filter');
                            }
                            return node;
                        };
                    }
                    const connect=GainNode.prototype.connect;
                    GainNode.prototype.connect=function(target,...args) {
                        if(evergreenPitchParams.has(target))
                            evergreenAudioNodes.pitchConnections=(evergreenAudioNodes.pitchConnections || 0)+1;
                        return connect.call(this,target,...args);
                    };
                })()""")
                page = context.new_page()
                errors = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.goto(f"http://127.0.0.1:{server.server_port}/", wait_until="networkidle")
                page.wait_for_function("window.__RuneSprite2D?.app.state.hud.length > 0")
                assert page.evaluate("__RuneSprite2D.app.state.menu") == "title"
                assert page.evaluate("__RuneSprite2D.app.state.hud.some(item=>item.text==='EVERGREEN')")
                assert page.evaluate("""() => {
                    const g=__RuneSprite2D;
                    return g.app.state.hud[0].sprite==='title/clearing' &&
                        g.app.state.hud.some(item=>item.sprite==='title/frame') &&
                        g.config.sprites['title/clearing'] && g.config.sprites['title/frame'];
                }"""), "The illustrated title and its frame must load"
                if screenshot:
                    capture_canvas(page, screenshot.with_name(
                        f"{screenshot.stem}-title{screenshot.suffix}",
                    ))
                click_canvas(page, 480, 504)
                assert page.evaluate("__RuneSprite2D.app.state.menu") == "reset"
                assert page.evaluate("__RuneSprite2D.app.state.menu_choice") == 0
                if screenshot:
                    capture_canvas(page, screenshot.with_name(
                        f"{screenshot.stem}-reset{screenshot.suffix}",
                    ))
                click_canvas(page, 330, 386)
                assert page.evaluate("__RuneSprite2D.app.state.menu") == "title"
                page.evaluate("""() => {
                    window.evergreenWalkTo=(x,y)=>{
                        const g=__RuneSprite2D,s=g.app.state,spacing=10;
                        const width=Math.ceil(s.world_width/spacing)+1;
                        const height=Math.ceil(s.world_height/spacing)+1;
                        const point=node=>[(node%width)*spacing,Math.floor(node/width)*spacing];
                        const id=(px,py)=>Math.round(py/spacing)*width+Math.round(px/spacing);
                        const clear=node=>{
                            const [px,py]=point(node), dungeon=s.room==='dungeon';
                            return px>=48 && px<=s.world_width-48 &&
                                py>=(dungeon?164:100) && py<=(dungeon?490:s.world_height-40) &&
                                !s.walls.some(w=>px>w.x-11 && px<w.x+w.w+11 &&
                                    py>w.y-8 && py<w.y+w.h+8);
                        };
                        const start=id(s.player.x,s.player.y),end=id(x,y);
                        if(!clear(start) || !clear(end))
                            throw Error('Walking probe starts or ends inside collision');
                        const previous=new Int32Array(width*height).fill(-1);
                        previous[start]=start;
                        const queue=[start];
                        for(let head=0;head<queue.length && previous[end]<0;head++) {
                            const current=queue[head],col=current%width,row=Math.floor(current/width);
                            const neighbors=[];
                            if(col>0)neighbors.push(current-1);
                            if(col<width-1)neighbors.push(current+1);
                            if(row>0)neighbors.push(current-width);
                            if(row<height-1)neighbors.push(current+width);
                            for(const next of neighbors)if(previous[next]<0 && clear(next)) {
                                previous[next]=current;queue.push(next);
                            }
                        }
                        if(previous[end]<0)throw Error('Unreachable walking target '+x+','+y);
                        const route=[end];
                        while(route[route.length-1]!==start)
                            route.push(previous[route[route.length-1]]);
                        const targets=route.reverse().map(point);targets.push([x,y]);
                        for(const [px,py] of targets) {
                            let steps=0;
                            while(Math.abs(s.player.x-px)>0.001 || Math.abs(s.player.y-py)>0.001) {
                                if(++steps>20)throw Error('Walking segment exceeded its step budget');
                                const oldX=s.player.x,oldY=s.player.y;
                                g.invoke('move_player',[
                                    Math.max(-2.7,Math.min(2.7,px-oldX)),
                                    Math.max(-2.7,Math.min(2.7,py-oldY))
                                ]);
                                if(s.player.x===oldX && s.player.y===oldY)
                                    throw Error('Blocked walking route at '+oldX+','+oldY);
                            }
                            g.invoke('locate_player');
                        }
                        g.invoke('refresh_hud');
                    };
                    window.evergreenEnter=(x,y,kind)=>{
                        const g=__RuneSprite2D,s=g.app.state;
                        const front=kind==='stairs' ? s.stair_entry_front : (kind==='cave' ? s.cave_entry_front : s.dungeon_entry_front);
                        evergreenWalkTo(x,y+front+12);
                        g.invoke('interact');
                        if(s.entry_ticks)throw Error('Pressing interact must not start a walk-in entrance');
                        for(let tick=0;tick<12 && !s.entry_ticks;tick++)g.step({up:true});
                        if(s.entry_target?.kind!==kind || s.entry_ticks!==s.entry_duration)
                            throw Error('Walking north through the front must start the '+kind+' transition');
                        if(kind==='dungeon' || kind==='crown'){
                            const index=kind==='crown' ? 5 : s.entry_target.index;
                            const point=s.restoration_points.find(entry=>entry.index===index);
                            if(!point || Math.hypot(s.player.x-point.x,s.player.y-point.y)>point.radius ||
                                s.profile.active_checkpoint!==index || !s.profile.checkpoints[index])
                                throw Error('Walking into the dungeon must activate its outdoor checkpoint before the fade');
                        }
                        const before=s.player.y;
                        for(let tick=0;tick<12;tick++)g.step({left:true});
                        if(s.player.y>=before || s.player.x!==x || s.player.sy>=1 ||
                            !s.hud.some(a=>a.id==='walk_in_fade') || !s.player.sprite.startsWith('wanderer/up'))
                            throw Error('The entry animation should carry the hero through the entrance');
                        const remaining=s.entry_ticks;
                        for(let tick=0;tick<remaining;tick++)g.step({});
                        if(s.entry_ticks || !s.hud.some(a=>a.id==='walk_in_fade'))
                            throw Error('The transition should finish with a brief fade into the destination');
                    };
                }""")
                page.get_by_role("button", name="Begin / Continue", exact=True).click()
                page.wait_for_function("__RuneSprite2D.app.state.status === 'playing'")
                assert page.evaluate("__RuneSprite2D.app.state.max_hp") == 3
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    window.evergreenOpeningTo=(beat,tick)=>{
                        g.paused=false;
                        for(let frame=0;frame<1500 && s.story_active &&
                            (s.story_index<beat || (s.story_index===beat && s.story_ticks<tick));frame++)g.step({});
                        if(!s.story_active || s.story_index!==beat || s.story_ticks<tick)
                            throw Error('The opening did not reach beat '+beat+' at '+tick);
                        g.paused=true;
                    };
                    const villager=()=>s.hud.find(item=>item.id==='opening_villager_4');
                    if(!villager() || g.audioState.track!=='opening_day' || g.audioState.tempo!==100 ||
                        !s.hud.some(a=>a.text==='MIRSKLIGHT') || s.hud.some(a=>a.id==='opening_keeper'))
                        throw Error('The opening should introduce Mirsklight with its new daytime theme');
                    const firstX=villager().x, playerX=s.player.x;
                    evergreenOpeningTo(0,126);
                    if(villager().x===firstX || s.player.x!==playerX || s.opening_beats.reduce((sum,n)=>sum+n,0)<1440)
                        throw Error('The longer opening should animate the villagers and pause gameplay');
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-opening-village{screenshot.suffix}"))
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    const keeper=()=>s.hud.find(item=>item.id==='opening_keeper');
                    evergreenOpeningTo(1,62);
                    const highY=keeper()?.y;
                    evergreenOpeningTo(1,185);
                    if(!keeper() || keeper().y<=highY+100 || g.audioState.track!=='opening_omen' ||
                        s.hud.some(a=>a.id==='opening_caption' || a.id==='opening_shockwave'))
                        throw Error('The Keeper should descend before the attack and dialogue');
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-opening-descent{screenshot.suffix}"))
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    const impacts=evergreenCueCount('filter',1260);
                    evergreenOpeningTo(2,s.opening_impact_tick+18);
                    if(!s.hud.some(a=>a.id==='opening_shockwave') || evergreenCueCount('filter',1260)!==impacts+1)
                        throw Error('The opening shockwave should play its impact cue once');
                    evergreenOpeningTo(2,191);
                    if(!s.hud.some(a=>a.id==='opening_ruin_0' && a.alpha===1) ||
                        !s.hud.some(a=>a.id==='opening_dry_river' && a.alpha===1))
                        throw Error('The attack should leave the cottages ruined and the river dry');
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-opening-aftermath{screenshot.suffix}"))
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    const hero=()=>s.hud.find(a=>a.id==='opening_wanderer');
                    evergreenOpeningTo(3,42);
                    const start=hero().y;
                    evergreenOpeningTo(3,145);
                    if(hero().y>=start-110 || !s.hud.some(a=>a.id==='opening_pip') || g.audioState.track!=='opening_after')
                        throw Error('The wanderer should walk up to the bridge before meeting Pip');
                    evergreenOpeningTo(4,10);
                    if(!s.hud.some(a=>a.id==='opening_caption' && a.text.startsWith('There used to be water')))
                        throw Error('The dry bridge dialogue should follow the approach');
                    g.paused=false;
                    delete window.evergreenOpeningTo;
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-opening{screenshot.suffix}"))
                page.keyboard.press("Enter")
                assert not page.evaluate("__RuneSprite2D.app.state.story_active")
                assert page.evaluate("""() => {
                    const s=__RuneSprite2D.app.state;
                    return s.area_name==='Mirsklight' && s.map_sites.some(site=>site.id==='briar' && site.name==='Mirsklight') &&
                        s.hud.filter(item=>item.id?.startsWith('map_')).map(item=>item.id).join(',')==='map_briar';
                }"""), "The starting map must hide undiscovered landmarks"
                page.keyboard.press("m")
                assert page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    return !s.map_visible && !s.hud.some(item=>item.id==='minimap') && !g.muted;
                }"""), "M hides the minimap while leaving volume alone"
                click_canvas(page, 873, 139)
                assert page.evaluate("__RuneSprite2D.app.state.status === 'playing'")
                page.keyboard.press("m")
                assert page.evaluate("__RuneSprite2D.app.state.hud.some(item=>item.id==='minimap' && item.x===804 && item.y===94)")
                click_canvas(page, 700, 139)
                assert page.evaluate("__RuneSprite2D.app.state.status === 'playing'")
                click_canvas(page, 873, 139)
                assert page.evaluate("__RuneSprite2D.app.state.menu === 'atlas'")
                click_canvas(page, 830, 572)
                page.keyboard.press("n")
                assert page.evaluate("""() => {
                    const s=__RuneSprite2D.app.state;
                    return s.menu==='atlas' && s.atlas_entries.length===1 &&
                        s.hud.some(item=>item.text==='EVERGREEN ATLAS');
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-atlas{screenshot.suffix}"))
                click_canvas(page, 830, 572)
                assert page.evaluate("__RuneSprite2D.app.state.status === 'playing'")
                page.keyboard.press("i")
                assert page.evaluate("""() => {
                    const s=__RuneSprite2D.app.state;
                    return s.menu==='satchel' && s.menu_choice===-1 &&
                        s.hud.every(item=>!item.sprite?.startsWith('item/'));
                }"""), "An empty satchel must hide unowned items and spells"
                page.keyboard.press("g")
                assert page.evaluate("""() => {
                    const s=__RuneSprite2D.app.state;
                    return s.satchel_memories && s.hud.filter(item=>item.id?.startsWith('memory_card_')).length===6 &&
                        s.hud.every(item=>!item.id?.startsWith('memory_art_'));
                }"""), "The Memories tab should open by keyboard and conceal unrecovered artwork"
                click_canvas(page, 766, 549)
                assert page.evaluate("!__RuneSprite2D.app.state.satchel_memories")
                page.keyboard.press("i")
                assert page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    return s.hud.some(item=>item.sprite==='journal/frame') &&
                        s.terrain_art.some(item=>item.sprite==='briar/riverbed/dry') &&
                        s.terrain_art.some(item=>item.sprite==='briar/bridge') &&
                        s.landmarks.some(item=>item.kind==='shop' && item.y>=2160) &&
                        s.scenery.some(item=>item.sprite==='house/ruined') &&
                        s.npcs.filter(npc=>npc.present).map(npc=>npc.id).join(',')==='0,4' &&
                        ['journal/frame','briar/riverbed/dry','briar/bridge']
                            .every(sprite=>g.config.sprites[sprite]);
                }"""), "The village must load the journal, dry riverbed and bridge artwork"
                assert page.evaluate("""() => {
                    const a=__RuneSprite2D.audioState;
                    return a.isPlaying && a.track==='evergreen' && a.totalBars===8;
                }"""), "The layered village score must actually start"
                page.get_by_role("button", name="Begin / Continue", exact=True).click()
                assert page.evaluate("__RuneSprite2D.audioState.isPlaying"), \
                    "Continue while already playing must not stop the soundtrack"
                page.wait_for_function("""() =>
                    evergreenAudioNodes.createConvolver>0 &&
                    evergreenCueCount('filter',2900)>0 &&
                    evergreenCueCount('filter',2400)>0 &&
                    evergreenAudioWaves.triangle>0 &&
                    evergreenAudioWaves.sine>0
                """)
                assert page.locator("canvas[data-rune-sprite2d]").count() == 1
                assert page.evaluate("""() => {
                    const c = document.querySelector('canvas[data-rune-sprite2d]');
                    const pixels = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
                    const colors = new Set();
                    for (let i=0; i<pixels.length; i+=16)
                        colors.add(`${pixels[i]},${pixels[i+1]},${pixels[i+2]}`);
                    return colors.size > 100;
                }"""), "The game must render artwork, not a blank canvas"
                if screenshot:
                    page.screenshot(path=str(screenshot), full_page=True)
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state,npc=s.npcs[0];
                    s.player.x=npc.x;s.player.y=npc.y;g.invoke('interact');
                    const bubble=s.hud.find(item=>item.id==='speech_bubble');
                    if(s.chat_name!=='Mara' || s.chat_text!==s.notice || !bubble ||
                        bubble.w>288 || bubble.y<90 || bubble.y+bubble.h>526 ||
                        !s.hud.some(item=>item.id==='speech_tail') ||
                        s.hud.some(item=>item.id==='dialogue_panel' || item.text===s.chat_text))
                        throw Error('Villager speech must use a compact bubble without a duplicate journal line');
                    g.paused=true;
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(
                        f"{screenshot.stem}-villager-chat{screenshot.suffix}",
                    ))
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    g.invoke('travel',['village',0]);s.face_x=0;s.face_y=-1;
                    s.pip.x=s.player.x;s.pip.y=s.player.y+20;
                    g.invoke('sword');s.sword_ticks=18;g.invoke('refresh_hud');
                    const blade=s.actors.findIndex(a=>a.sprite==='blade');
                    const player=s.actors.findIndex(a=>a===s.player);
                    const pip=s.actors.findIndex(a=>a===s.pip);
                    if(!(player<blade && blade<pip) || s.sword_effects.length!==8 ||
                        g.config.layers.some(layer=>layer.state==='equipment'))
                        throw Error('North-facing blade and trail must not overlay foreground Pip');
                    const wings=s.actors.filter(actor=>actor.sprite==='pip/wing');
                    if(wings.length!==2 || wings.some(wing=>wing.depth>=s.pip.y || Math.abs(wing.x-s.pip.x)>14) ||
                        s.actors.filter(actor=>actor.sprite==='blade').length!==1)
                        throw Error('Pip’s wings should attach behind the body while the hero swings a single blade');
                    g.paused=true;
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(
                        f"{screenshot.stem}-sword-north{screenshot.suffix}",
                    ))
                scene_fingerprints = set()
                for room in ["field", "dungeon"]:
                    for region in range(5):
                        page.evaluate("""([room,region]) => {
                            const g = __RuneSprite2D;
                            g.invoke('travel', [room,region]);
                            g.paused = false;
                        }""", [room, region])
                        page.evaluate("""() => new Promise(resolve =>
                            requestAnimationFrame(() => requestAnimationFrame(resolve)))""")
                        fingerprint = page.evaluate("""() => {
                            const c = document.querySelector('canvas[data-rune-sprite2d]');
                            const ctx = c.getContext('2d');
                            const p = ctx.getImageData(0, c.height*0.14, c.width, c.height*0.68).data;
                            let hash = 2166136261;
                            for(let i=0;i<p.length;i+=16)
                                hash = Math.imul(hash ^ p[i] ^ (p[i+1]<<8) ^ (p[i+2]<<16), 16777619);
                            return hash >>> 0;
                        }""")
                        scene_fingerprints.add(fingerprint)
                        assert page.evaluate("""() => {
                            const g=__RuneSprite2D, s=g.app.state;
                            const actors=g.frame().layers.filter(l=>l.type==='sprites')
                                .flatMap(l=>l.items);
                            return actors.length >= 40 &&
                                actors.every(a=>g.config.sprites[a.sprite]) &&
                                s.actors.every((a,i)=>i===0 ||
                                    (a.depth ?? a.y)>=(s.actors[i-1].depth ?? s.actors[i-1].y));
                        }"""), "Every scene must contain valid, depth-ordered artwork"
                        if screenshot:
                            scene_image = screenshot.with_name(
                                f"{screenshot.stem}-{room}-{region}{screenshot.suffix}",
                            )
                            capture_canvas(page, scene_image)
                assert len(scene_fingerprints) == 10, "All ten regional scenes must be visually distinct"
                for region in range(5):
                    page.evaluate("""region => {
                        const g=__RuneSprite2D,s=g.app.state;
                        const memories=s.profile.memories;
                        g.invoke('travel',['field',region]);
                        const gate=s.entrances[region];
                        evergreenEnter(gate.x,gate.y,'dungeon');
                        if(s.room!=='dungeon')throw Error('Actual outdoor entrance did not enter the dungeon');
                        s.profile.memories=memories;g.paused=false;
                        s.invulnerable=100000;
                        if(s.world_width!==2880 || s.enemies.length!==3)
                            throw Error('Dungeons need three connected chambers and separated encounters');
                        if(s.dungeon_lights.length!==6 ||
                            !s.world_terrain.some(a=>a.sprite.startsWith('dungeon/medallion')) ||
                            !s.landmarks.some(a=>a.kind==='relief' && a.sprite.startsWith('dungeon/relief/')))
                            throw Error('Dungeons need bespoke materials, lights and regional reliefs');
                        window.evergreenDungeonFootprints ??= new Set();
                        const footprint=JSON.stringify(s.walls.filter(w=>w.kind==='gallery' || w.kind==='sanctum_cover'));
                        if(!s.walls.some(w=>w.kind==='sanctum_cover') || window.evergreenDungeonFootprints.has(footprint))
                            throw Error('Each region needs a distinct gallery and sanctum');
                        window.evergreenDungeonFootprints.add(footprint);
                        if(region===3 && (s.reflections.length!==2 || s.reflections[0].sy>=0))
                            throw Error('The polished sanctuary must show inverted floor reflections');
                        s.player.x=920;s.player.y=350;
                        g.invoke('move_player',[12,0]);
                        if(s.player.x!==920)throw Error('Puzzle seal must physically block the gallery');
                        evergreenSolvePuzzle(true);
                        s.player.x=920;s.player.y=350;
                        g.invoke('move_player',[12,0]);
                        if(s.player.x!==932)throw Error('Solving the puzzle must open the first seal');
                        g.invoke('refresh_hud');
                        if(!s.effects.some(e=>e.id==='seal_petals'))
                            throw Error('Opening a seal must release fading memory petals');
                        s.player.x=1880;g.invoke('move_player',[12,0]);g.invoke('refresh_hud');
                        if(s.player.x!==1880 || !s.lighting.some(a=>a.id==='monster_ward_guard_seal'))
                            throw Error('The sanctum seal should show a purple ward while echoes remain');
                        const settle=index=>{
                            const enemy=s.enemies[index];
                            for(let attack=0;attack<enemy.max_hp+1 && enemy.visible;attack++) {
                                s.player.x=enemy.x-40;s.player.y=enemy.y;
                                s.face_x=1;s.face_y=0;s.sword_cd=0;
                                g.invoke('sword');
                                for(let tick=0;tick<29;tick++)g.step({});
                            }
                            if(enemy.visible)throw Error('Dungeon echo cannot be settled');
                        };
                        window.evergreenSettleEnemy=settle;
                        const walk=(x,y)=>{
                            evergreenWalkTo(x,y);
                        };
                        settle(0);
                        walk(s.player.x,450);walk(620,450);walk(620,350);
                        walk(1740,350);settle(2);
                        if(s.dungeon_sanctum_open)throw Error('The sanctum must also require its tool trial');
                        evergreenSolveTrial(true);
                        walk(s.player.x,350);walk(1430,350);walk(1430,240);
                        g.invoke('interact');
                        if(!s.dungeon_read || s.notice!==s.dungeon_words[region])
                            throw Error('Each gallery must reveal its own story relief');
                        walk(1430,465);s.hp=1;g.invoke('interact');
                        if(s.hp!==3 || !s.dungeon_rest_used)throw Error('The spring must heal two light once');
                        g.invoke('refresh_hud');
                        if(s.landmarks.find(a=>a.kind==='spring').sprite!=='dungeon/spring/quiet' ||
                            s.effects.some(e=>e.id==='spring_drop'))
                            throw Error('Using the spring must visibly quiet its magical light');
                        g.invoke('interact');
                        if(s.hp!==3)throw Error('A used spring must not provide unlimited healing');
                        walk(1430,350);walk(2450,350);
                        s.camera_snap=true;g.invoke('refresh_hud');g.invoke('select_music');
                        if(s.camera.x!==1920 || s.dungeon_chamber!==2 ||
                            s.ground.length>=s.world_ground.length || g.audioState.track!=='guardian_song')
                            throw Error('The sanctuary must scroll, cull terrain and start guardian music');
                        const guardian=s.enemies[1];
                        const kind=region===2 ? 'filter' : 'oscillator';
                        const hz=[523,349,1250,1410,194][region];
                        const cue=evergreenCueCount(kind,hz);
                        const timer=guardian.pattern_timer, count=guardian.pattern_count, hazards=s.hazards;
                        const phase=guardian.phase, phaseTimer=guardian.timer;
                        const follow={follow_kind:guardian.follow_kind,follow_ticks:guardian.follow_ticks,
                            follow_duration:guardian.follow_duration};
                        s.hazards=[];guardian.pattern_timer=1;guardian.phase='windup';
                        g.invoke('update_boss_patterns');
                        if(s.hazards.length || evergreenCueCount(kind,hz)!==cue)
                            throw Error('A guardian pattern must wait for the charge to finish');
                        guardian.phase='walk';
                        const playerX=s.player.x, playerY=s.player.y;
                        s.player.x=guardian.x-100;s.player.y=guardian.y-80;
                        g.invoke('update_boss_patterns');
                        g.invoke('update_boss_patterns');
                        s.player.x=playerX;s.player.y=playerY;
                        if(guardian.phase!=='casting' || evergreenCueCount(kind,hz)!==cue+1)
                            throw Error('Each guardian pattern needs one distinct warning cue');
                        g.invoke('refresh_hud');
                        const castingScale=guardian.sy;
                        const palette=['','/tide','/ember','/moon','/root'][region];
                        if(!s.actors.some(a=>a.sprite==='enemy/face/guardian/back_diagonal'+palette && a.flip_x))
                            throw Error('A guardian must face the locked cast direction');
                        if(!s.effects.some(item=>item.id==='boss_cast_mote') ||
                            s.effects.some(item=>item.id==='boss_beam'))
                            throw Error('Guardian windups must use animated particles without guide lines');
                        s.hazards[0].age=s.hazards[0].warning-1;
                        g.invoke('refresh_hud');
                        if(guardian.sy<=castingScale+0.1)
                            throw Error('The guardian should visibly rise as the cast gathers');
                        if(region===3) {
                            if(s.effects.some(item=>item.id==='boss_blue_fire'))
                                throw Error('The blue fire must wait for the warning to finish');
                            s.hazards[0].age=s.hazards[0].warning+1;
                            g.invoke('refresh_hud');
                            if(!s.effects.some(item=>item.id==='boss_blue_fire' && item.sprite==='hazard/blue_fire'))
                                throw Error('The active mirror attack must visibly burn with blue fire');
                        }
                        for(const hazard of s.hazards)hazard.age=hazard.life-1;
                        g.invoke('update_boss_patterns');
                        g.invoke('refresh_hud');
                        if(guardian.phase!=='stunned' || guardian.follow_kind!=='cast' || guardian.sy<=0.95)
                            throw Error('The guardian should finish its cast before slumping');
                        for(let tick=0;tick<24;tick++)g.invoke('age_presentation');
                        g.invoke('refresh_hud');
                        if(guardian.sy>=0.8)throw Error('The guardian should visibly slump during recovery');
                        guardian.pattern_timer=timer;guardian.pattern_count=count;
                        guardian.phase=phase;guardian.timer=phaseTimer;s.hazards=hazards;Object.assign(guardian,follow);
                        s.player.x=2680;s.player.y=455;g.invoke('interact');
                        if(s.room!=='dungeon')throw Error('The far end must stay in the dungeon');
                        s.hp=s.max_hp;g.paused=true;
                    }""", region)
                    if screenshot:
                        for chamber in [1, 2]:
                            page.evaluate("""chamber => {
                                const g=__RuneSprite2D,s=g.app.state;
                                s.player.x=chamber*960+480;s.player.y=350;
                                s.pip.x=s.player.x-28;s.pip.y=342;s.camera_snap=true;
                                g.invoke('refresh_hud');
                            }""", chamber)
                            capture_canvas(page, screenshot.with_name(
                                f"{screenshot.stem}-dungeon-{region}-chamber-{chamber}{screenshot.suffix}",
                            ))
                    page.evaluate("""() => {
                        const g=__RuneSprite2D,s=g.app.state;
                        const memories=s.profile.memories,x=s.return_x,y=s.return_y;
                        g.paused=false;
                        evergreenSettleEnemy(1);
                        if(!s.dungeon_altar_ready || s.landmarks.some(a=>a.kind==='shortcut'))
                            throw Error('Defeating the guardian should ready the altar without opening an exit');
                        evergreenWalkTo(2680,455);g.invoke('interact');
                        if(s.room!=='dungeon' || s.profile.memories!==memories)
                            throw Error('The former shortcut must not leave the dungeon or grant a memory');
                        evergreenWalkTo(76,354);g.invoke('interact');
                        if(s.room!=='field' || s.player.x!==x || s.player.y!==y ||
                            s.profile.memories!==memories)
                            throw Error('The entrance must still allow retreat without restoring the memory');
                        g.paused=true;
                    }""")
                if screenshot:
                    for region in range(5):
                        page.evaluate("""region => {
                            const g=__RuneSprite2D,s=g.app.state;
                            g.invoke('travel',['field',region]);
                            const gate=s.entrances[region];
                            s.player.x=gate.x;s.player.y=gate.y+65;
                            s.pip.x=s.player.x-28;s.pip.y=s.player.y-8;
                            s.camera_snap=true;
                            g.invoke('refresh_hud');g.paused=true;
                        }""", region)
                        capture_canvas(page,
                            screenshot.with_name(f"{screenshot.stem}-entrance-{region}{screenshot.suffix}"),
                        )
                    for border, point in enumerate([(1440, 530), (2880, 530), (720, 1080), (2160, 1080), (3600, 1080)]):
                        page.evaluate("""([x,y]) => {
                            const g=__RuneSprite2D,s=g.app.state;
                            g.invoke('travel',['field',0]);s.player.x=x;s.player.y=y;
                            s.pip.x=x-28;s.pip.y=y-8;s.camera_snap=true;
                            g.invoke('locate_player');g.invoke('refresh_hud');g.paused=true;
                        }""", point)
                        capture_canvas(page,
                            screenshot.with_name(f"{screenshot.stem}-border-{border}{screenshot.suffix}"),
                        )
                    for country, point in enumerate([(5100, 1850), (3440, 2700), (5100, 2740)]):
                        page.evaluate("""([x,y]) => {
                            const g=__RuneSprite2D,s=g.app.state;
                            g.invoke('travel',['field',4]);s.player.x=x;s.player.y=y;
                            s.pip.x=x-28;s.pip.y=y-8;s.camera_snap=true;
                            g.invoke('locate_player');g.invoke('refresh_hud');g.paused=true;
                        }""", point)
                        capture_canvas(page,
                            screenshot.with_name(f"{screenshot.stem}-country-{country}{screenshot.suffix}"),
                        )
                page.evaluate("""() => {
                    const g=__RuneSprite2D;
                    g.invoke('travel',['village',0]);
                    g.paused=false;
                }""")
                page.locator("canvas[data-rune-sprite2d]").focus()

                initial_x = page.evaluate("__RuneSprite2D.app.state.player.x")
                page.keyboard.down("d")
                page.wait_for_timeout(180)
                page.keyboard.up("d")
                assert page.evaluate("__RuneSprite2D.app.state.player.x") > initial_x + 10
                page.keyboard.press("p")
                assert page.evaluate("__RuneSprite2D.paused")
                paused_x = page.evaluate("__RuneSprite2D.app.state.player.x")
                page.wait_for_timeout(100)
                assert page.evaluate("__RuneSprite2D.app.state.player.x") == paused_x
                page.keyboard.press("p")
                assert not page.evaluate("__RuneSprite2D.paused")
                page.locator("[data-sprite2d-mute]").click()
                assert page.evaluate("__RuneSprite2D.muted")
                page.locator("[data-sprite2d-mute]").click()
                page.wait_for_timeout(150)
                assert page.evaluate("""() => {
                    const g=__RuneSprite2D, beat=g.audioState.currentBeat;
                    for(let i=0;i<30;i++)g.invoke('select_music');
                    return g.audioState.currentBeat>=beat;
                }"""), "Unchanged music must continue rather than restarting"
                page.wait_for_function("""() => {
                    const music=__RuneSprite2D.audioState;
                    return music.isPlaying && music.track==='evergreen' && music.currentBeat>=1;
                }""")
                beat = page.evaluate("__RuneSprite2D.audioState.currentBeat")
                page.keyboard.press("Enter")
                assert page.evaluate("""beat => {
                    const g=__RuneSprite2D, music=g.audioState;
                    return g.app.state.status==='playing' && music.isPlaying &&
                        music.track==='evergreen' && music.currentBeat>=beat;
                }""", beat), "Enter during exploration must preserve the soundtrack and its playback position"
                check_tools(page, screenshot)
                check_restoration_points(page)
                check_warp_stone(page)
                check_field_discoveries(page)
                check_necklace_of_riz(page)
                check_whip_and_pond(page)
                check_full_satchel(page, screenshot)
                check_horse_rescue(page, screenshot)

                # Freeze wall-clock simulation; exercise the actual engine's input ticks.
                page.evaluate("__RuneSprite2D.paused = true")
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    g.invoke('travel',['village',0]);g.paused=false;
                    s.player.x=2100;s.player.y=1250;s.invulnerable=10000;
                    const cameraY=s.camera.y;
                    const villageTheme=g.audioState.track;
                    if(villageTheme!=='evergreen' || g.audioState.tempo!==80 || g.audioState.totalBars!==8)
                        throw Error('Mirsklight should use its quieter village score before restoration');
                    const earth=evergreenCueCount('filter',730);
                    for(let i=0;i<100;i++)g.step({up:true});
                    if(evergreenCueCount('filter',730)<=earth)
                        throw Error('Walking outdoors must play footsteps');
                    if(s.region!==1 || s.camera.y>=cameraY-200)
                        throw Error('Northern trail must scroll into Sunken Valley');
                    if(g.audioState.track!==villageTheme)
                        throw Error('The village theme must carry across the immediate border');
                    for(let i=0;i<40;i++)g.step({up:true});
                    if(g.audioState.track!=='wandering' || g.audioState.totalBars!==16 || s.music_fade!==2)
                        throw Error('Exploration music did not switch to the longer score');
                    if(evergreenAudioNodes.createDelay<2 || evergreenAudioNodes.createBiquadFilter===0)
                        throw Error('The woodland score should still construct its echo, chorus and damping nodes');
                    for(let i=0;i<40;i++)g.step({down:true});
                    if(g.audioState.track!=='wandering')
                        throw Error('Returning near the border must not restart village music');
                    for(let i=0;i<70;i++)g.step({});
                    if(g.audioState.track!=='valley_song' || g.audioState.totalBars!==8)
                        throw Error('The valley must eventually use its harp and choir arrangement');
                    for(let i=0;i<405;i++)g.step({left:true});
                    if(s.region!==0 || s.camera.x>=650)
                        throw Error('Western trail must scroll into Whispering Woods');
                    if(s.ground.length>=s.world_ground.length)
                        throw Error('Off-camera terrain must be culled');
                    const f=g.frame();
                    const ui=f.layers.filter(l=>l.type==='ui').flatMap(l=>l.items);
                    if(!ui.some(x=>x.sprite==='journal/frame' && x.x===0 && x.y===0) ||
                        !ui.some(x=>x.text?.startsWith("PIP'S JOURNAL") && x.y===558))
                        throw Error('Journal must remain screen-fixed');
                    const gate=s.entrances[0];
                    evergreenWalkTo(gate.x+42,gate.y+s.dungeon_entry_front+1);
                    g.step({up:true});
                    if(s.entry_ticks)throw Error('Walking beside a gate must not trigger entry');
                    evergreenWalkTo(gate.x,gate.y+s.dungeon_entry_front-4);
                    for(let i=0;i<4;i++)g.step({down:true});
                    if(s.entry_ticks)throw Error('Crossing the threshold outward must not trigger entry');
                    evergreenWalkTo(gate.x+44,gate.y+24);
                    for(let i=0;i<10 && !s.entry_ticks;i++)g.step({up:true,left:true});
                    if(s.entry_target?.kind!=='dungeon' || s.entry_target.from_x<=gate.x+24)
                        throw Error('An angled approach already past the old threshold must enter without backing up');
                    const entry=s.entry_ticks;
                    for(let i=0;i<entry;i++)g.step({});
                    if(s.room!=='dungeon' || s.region!==0 || s.camera.x!==0 || s.camera.y!==0)
                        throw Error('Walking to the actual Hollow Grove entrance must enter it');
                    if(s.chat_name!=='Pip' || !s.hud.some(item=>item.id==='speech_bubble') ||
                        s.hud.some(item=>item.id==='dialogue_panel'))
                        throw Error('Pip should greet the player in a compact bubble at the dungeon entrance');
                    s.player.x=76;s.player.y=354;g.invoke('interact');
                    if(s.room!=='field' || s.player.x!==1000 || s.player.y!==470)
                        throw Error('Dungeon exit must return beside its outdoor entrance');
                    evergreenWalkTo(gate.x+31,gate.y+17);
                    for(let i=0;i<4 && !s.entry_ticks;i++)g.step({left:true});
                    if(s.entry_target?.kind!=='dungeon')
                        throw Error('A small sideways correction at the mouth must also enter');
                    g.paused=true;
                }""")

                # Find collision-safe paths and physically walk to all five outdoor gates.
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    const profile=JSON.parse(JSON.stringify(s.profile));
                    for(let region=0;region<5;region++) {
                        g.invoke('travel',['village',0]);
                        const gate=s.entrances[region];
                        evergreenEnter(gate.x,gate.y,'dungeon');
                        if(s.room!=='dungeon' || s.region!==region)
                            throw Error('Outdoor gate entered the wrong dungeon');
                    }
                    s.profile=profile;g.invoke('travel',['village',0]);g.paused=true;
                }""")
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;g.paused=false;
                    for(let i=0;i<200;i++)g.step({});
                    const npc=s.npcs[0];
                    if(npc.y>=s.village_y+410 || s.npcs[4].x<=s.village_x+765)
                        throw Error('Villagers must follow their own walking routines');
                    s.player.x=npc.x+20;s.player.y=npc.y;
                    g.step({roll:true});
                    const x=npc.x,y=npc.y;
                    for(let i=0;i<60;i++)g.step({});
                    if(npc.talk<=0 || npc.x!==x || npc.y!==y)
                        throw Error('A moving villager must pause to talk');
                    s.player.x=s.tree_x;s.player.y=s.tree_y+48;s.hp=1;
                    g.step({roll:true});
                    if(s.hp!==s.max_hp)throw Error('Resting at the tree must heal the wanderer');
                    g.paused=true;
                }""")
                page.evaluate("""() => {
                    const g = __RuneSprite2D;
                    g.invoke('travel', ['field', 0]);
                    g.paused = false;
                    const s = g.app.state;
                    s.player.x = s.keepsakes[0].x; s.player.y = s.keepsakes[0].y;
                    g.step({});
                    g.step({roll:true}); g.step({}); g.step({roll:true});
                    if (!s.profile.secrets[0]) throw Error('Interact did not collect keepsake');
                    g.invoke('travel', ['dungeon', 0]);
                    s.enemies=[];s.walls=[];
                    const startX=s.player.x;
                    g.step({right:true});
                    if(Math.abs(s.player.x-startX-2.7)>0.001 || s.player_walk_blend!==1)
                        throw Error('Movement must start immediately while the walk pose blends in');
                    for(let tick=0;tick<6;tick++)g.step({right:true});
                    const eastX=s.player.x;
                    g.step({left:true});
                    if(Math.abs(s.player.x-eastX+2.7)>0.001 || s.player_turn_angle===180 || s.player.flip_x)
                        throw Error('Movement must reverse before the visual turn completes');
                    for(let tick=0;tick<5;tick++)g.step({left:true});
                    if(!s.player.flip_x || s.player_turn_angle!==180 || s.player_walk_blend!==6)
                        throw Error('The wanderer should turn left through intermediate poses');
                    const stopX=s.player.x,stopY=s.player.y;
                    g.step({});
                    if(s.player_walk_blend!==5 || s.player.x!==stopX || s.player.y!==stopY)
                        throw Error('The walk pose should ease out while movement stops immediately');
                    for(let tick=0;tick<5;tick++)g.step({});
                    const breathScales=[s.player.sy];
                    for(let sample=0;sample<4;sample++){
                        for(let tick=0;tick<24;tick++)g.step({});
                        breathScales.push(s.player.sy);
                    }
                    if(!s.player.flip_x || s.player_walk_blend || s.player.x!==stopX || s.player.y!==stopY ||
                        Math.max(...breathScales)-Math.min(...breathScales)<0.025)
                        throw Error('The wanderer should breathe in place and keep the last facing');
                    g.step({right:true,fire:true});
                    for(let tick=0;tick<13;tick++)g.step({});
                    if(s.sword_ticks!==11 || s.player.sprite!=='wanderer/follow_side' || Math.abs(s.player.rot)<0.2)
                        throw Error('The sword should carry into a distinct directional finish');
                    for(let tick=0;tick<10;tick++)g.step({left:true});
                    if(s.sword_ticks!==1 || s.player.sprite.startsWith('wanderer/follow') || s.equipment[0]?.alpha>=0.5)
                        throw Error('The sword should lower and blend into a walking pose');
                    const afterSwingX=s.player.x;
                    g.step({left:true});
                    if(s.sword_ticks || Math.abs(s.player.x-afterSwingX+2.7)>0.001)
                        throw Error('Full movement speed should return on the first tick after the swing');
                    g.step({right:true,power:true});
                    for(let tick=0;tick<11;tick++)g.step({left:true});
                    if(s.dodge_ticks!==1 || s.player.sprite!=='wanderer/land_side')
                        throw Error('The dodge should brace into a clear landing pose');
                    const dashEndX=s.player.x;
                    g.step({left:true});
                    if(s.dodge_ticks || s.dodge_landing_ticks!==6 || !s.player.sprite.startsWith('wanderer/land') ||
                        Math.abs(s.player.x-dashEndX+2.7)>0.001)
                        throw Error('The player should be able to reverse immediately during the landing pose');
                    g.step({left:true,fire:true});
                    if(s.sword_ticks!==24 || s.dodge_landing_ticks || s.player.sprite!=='wanderer/attack_side' || !s.player.flip_x)
                        throw Error('A sword input should interrupt the cosmetic landing immediately');
                    s.dodge_cd=0;
                    g.step({right:true,power:true});
                    for(let tick=0;tick<12;tick++)g.step({});
                    const landingScale=s.player.sy;
                    for(let tick=0;tick<6;tick++)g.step({});
                    if(s.dodge_landing_ticks || s.player.sy<=landingScale+0.15 || s.player.sprite.startsWith('wanderer/land'))
                        throw Error('The landing crouch should ease back into idle');
                    s.invulnerable=0;s.hp=s.max_hp;
                    const beforeHitX=s.player.x, beforeHitY=s.player.y;
                    s.projectiles=[{kind:'spit',x:beforeHitX-5,y:beforeHitY-5,vx:2,vy:2,age:0,life:110,visible:true}];
                    g.invoke('update_items');g.invoke('refresh_hud');
                    const paintedPlayer=()=>s.actors.find(actor=>actor.sprite===s.player.sprite);
                    const hurt=paintedPlayer();
                    if(s.hp!==s.max_hp-1 || s.player.x!==beforeHitX || s.player.y!==beforeHitY ||
                        s.player.sprite!=='wanderer/hurt_diagonal_up' || !s.player.flip_x ||
                        !hurt || hurt.x<=beforeHitX+5 || hurt.y<=beforeHitY+5)
                        throw Error('A diagonal projectile must recoil the player away while facing the hit');
                    g.step({left:true});
                    if(Math.abs(s.player.x-beforeHitX+2.7)>0.001 || !s.player.sprite.startsWith('wanderer/hurt'))
                        throw Error('The hurt pose should allow movement immediately');
                    for(let tick=0;tick<8;tick++)g.step({left:true});
                    const recovering=paintedPlayer();
                    if(s.player.sprite.startsWith('wanderer/hurt') || s.player_walk_blend!==6 ||
                        recovering.x<=s.player.x || recovering.x-s.player.x>=hurt.x-beforeHitX)
                        throw Error('The recoil should ease into the current walking pose');
                    for(let tick=0;tick<5;tick++)g.step({left:true});
                    if(s.hurt_ticks || paintedPlayer().x!==s.player.x || paintedPlayer().y!==s.player.y)
                        throw Error('The rendered player should return to its normal position');
                    g.invoke('travel', ['dungeon', 0]);
                    s.hp=s.max_hp;
                    s.player.x = 390; s.player.y = 450;
                    s.sword_cd=0;s.dodge_cd=0;
                    s.face_x = -1; s.face_y = 0;
                    s.enemies[0].x = 350; s.enemies[0].y = 450;
                    g.step({fire:true});
                    if(s.enemies[0].hp!==2)throw Error('Sword must have a windup');
                    for(let i=0;i<5;i++)g.step({});
                    if (s.enemies[0].hp !== 1) throw Error('Sword input did not damage echo');
                    if (s.sparks.length!==9) throw Error('Missing sword impact particles');
                    if (!s.sword_effects.some(e=>e.kind==='poly')) throw Error('Missing depth-safe sword arc');
                    if(s.equipment[0]?.sprite!=='blade' || s.player.sprite!=='wanderer/attack_side')
                        throw Error('Missing animated sword and body pose');
                    if(s.equipment[0].scale>0.6 || s.enemies[0].sprite!=='echo/hit' ||
                        !s.effects.some(e=>e.id==='damage_number'))
                        throw Error('Compact blade and enemy hit feedback must be visible');
                    const blade=s.equipment[0];
                    const bladeHeading=Math.atan2(s.swing_y,s.swing_x)+s.swing_angle*Math.PI/180;
                    if(Math.abs(blade.x-(s.player.x+Math.cos(bladeHeading)*11))>0.001 ||
                        Math.abs(blade.y-(s.player.y-16+Math.sin(bladeHeading)*9))>0.001)
                        throw Error('The sword should move around the player with its swing angle');
                    for(let i=0;i<23;i++) g.step({});
                    if(s.enemies[0].hp!==1)throw Error('A swing must only hit each echo once');
                    g.step({fire:true});
                    for(let i=0;i<5;i++)g.step({});
                    if (s.enemies[0].visible) throw Error('Echo should be settled');
                    g.step({power:true});
                    if (s.dodge_cd !== 50) throw Error('Dodge input did not activate');
                    if (!s.hud.some(e=>e.text==='DODGE RECOVERING'))
                        throw Error('Dodge cooldown must be visible');
                    for(let i=0;i<44;i++)g.step({});
                    g.step({power:true});
                    for(let i=0;i<5;i++)g.step({});
                    if(s.dodge_cd!==50 || s.dodge_ticks!==12)
                        throw Error('A brief dodge press near the end of recovery must queue');
                    g.paused = true;
                }""")
                if screenshot:
                    page.evaluate("""() => {
                        const g=__RuneSprite2D,s=g.app.state;
                        g.invoke('travel',['dungeon',0]);
                        s.player.x=310;s.player.y=440;s.face_x=-1;s.face_y=0;
                        s.invulnerable=10000;s.sword_cd=0;
                        g.invoke('sword');g.paused=false;
                        for(let i=0;i<5;i++)g.step({});
                        g.paused=true;
                    }""")
                    capture_canvas(page,
                        screenshot.with_name(f"{screenshot.stem}-enemy-hit{screenshot.suffix}"),
                    )
                    page.evaluate("""() => {
                        const g=__RuneSprite2D;g.paused=false;
                        for(let i=0;i<23;i++)g.step({});
                        g.invoke('sword');
                        for(let i=0;i<5;i++)g.step({});
                        g.paused=true;
                    }""")
                    capture_canvas(page,
                        screenshot.with_name(f"{screenshot.stem}-enemy-settled{screenshot.suffix}"),
                    )
                    page.evaluate("""() => {
                        const g=__RuneSprite2D,s=g.app.state,enemy=s.enemies[1];
                        s.player.x=enemy.x;s.player.y=enemy.y;s.invulnerable=0;
                        enemy.phase='charge';enemy.vx=0;enemy.vy=0;enemy.timer=5;
                        g.invoke('update_enemies');g.invoke('refresh_hud');
                    }""")
                    capture_canvas(page,
                        screenshot.with_name(f"{screenshot.stem}-player-hurt{screenshot.suffix}"),
                    )
                    page.evaluate("""() => {
                        const g=__RuneSprite2D,s=g.app.state;
                        g.invoke('travel',['dungeon',0]);
                        s.player.x=475;s.player.y=350;s.face_x=1;s.face_y=0;
                        s.invulnerable=10000;s.sword_cd=0;s.dodge_ticks=0;
                        g.invoke('sword');g.invoke('refresh_hud');g.paused=true;
                    }""")
                    for pose, ticks in [("windup", 0), ("strike", 6), ("followthrough", 7), ("recovery", 8)]:
                        page.evaluate("""ticks => {
                            const g=__RuneSprite2D;g.paused=false;
                            for(let i=0;i<ticks;i++)g.step({});
                            g.paused=true;
                        }""", ticks)
                        capture_canvas(page,
                            screenshot.with_name(f"{screenshot.stem}-sword-{pose}{screenshot.suffix}"),
                        )

                page.evaluate("""() => {
                    const g = __RuneSprite2D, s = g.app.state;
                    for(let r=0;r<5;r++) {
                        if(r===1){s.profile.smith_rescued=true;s.profile.troll_down=true;}
                        g.invoke('travel', ['field',r]);
                        s.player.x=s.entrances[r].x;s.player.y=s.entrances[r].y+55;
                        g.invoke('locate_player');g.invoke('refresh_hud');
                        if(!s.profile.map_known.includes('dungeon_'+r) || !s.hud.some(item=>item.id==='map_dungeon_'+r))
                            throw Error('A nearby dungeon must appear on the map after discovery');
                        s.player.x=s.keepsakes[r].x; s.player.y=s.keepsakes[r].y;
                        g.invoke('interact'); g.invoke('interact');
                        g.invoke('travel', ['dungeon',r]);
                        evergreenSolvePuzzle();
                        if (!s.puzzle) throw Error('Unsolvable dungeon '+r);
                        s.enemies=[];
                        evergreenSolveTrial();
                        s.player.x=s.altar_x;s.player.y=s.altar_y;g.invoke('interact');
                        if(s.profile.memories!==r+1) throw Error('Missing restored memory');
                        if(s.status!=='cinematic' || s.room!=='village' ||
                            !s.hud.some(item=>item.id==='memory_art_'+r && g.config.sprites[item.sprite]))
                            throw Error('The altar must play the restored memory’s illustrated scene');
                        const villageTracks=['village_return','village_return','shared_light','shared_light','village_home'];
                        const villageTempos=[92,92,100,100,104];
                        if(g.audioState.track!==villageTracks[r] || g.audioState.tempo!==villageTempos[r])
                            throw Error('Returning each memory should select the current village arrangement');
                        if(r===4 && (!s.hud.some(item=>item.text==='MIRSKLIGHT RESTORED') ||
                            !s.hud.some(item=>item.text?.includes('Next · The Crown of Remembering'))))
                            throw Error('The fifth memory scene should point to the remaining final trial');
                        if(r===0){
                            const x=s.player.x;s.story_ticks=s.memory_scene_ticks-1;
                            g.invoke('tick',[{right:true}]);
                            if(s.status!=='playing' || s.story_active || s.player.x!==x)
                                throw Error('The scene should end automatically and return control');
                        } else {
                            g.invoke('onKey',['KeyE']);
                        }
                        if(s.npcs.filter(npc=>npc.present).length!==[4,6,8,9,10][r])
                            throw Error('Every restored memory must bring people back to the village');
                        if(r===1 && (!g.config.sprites['briar/riverbed/restored'] ||
                            !s.terrain_art.some(item=>item.sprite==='briar/riverbed/restored')))
                            throw Error('The valley memory must replace the dry riverbed with water');
                        if(r<4) {
                            s.player.x=s.npcs[r].x; s.player.y=s.npcs[r].y;
                            g.invoke('interact');
                            if(!s.profile.threads[r]) throw Error('Villager did not remember');
                        }
                    }
                    if(s.status!=='playing' || s.room!=='village' || s.profile.final_complete)
                        throw Error('Healing the tree must return home before the separate final trial');
                    if(s.chat_name!=='Pip' || !s.chat_text.includes('The Keeper is still waiting') ||
                        !s.hud.some(item=>item.text===s.crown_route_hint))
                        throw Error('Pip and the journal should guide the player after the fifth memory');
                    const discovered=s.profile.map_known;
                    s.profile.map_known=discovered.filter(id=>id!=='crown');
                    g.invoke('toggle_atlas');
                    if(!s.hud.some(item=>item.text===s.crown_route_hint) ||
                        s.atlas_entries.some(site=>site.id==='crown'))
                        throw Error('The atlas should give directions while keeping the undiscovered entrance hidden');
                    g.invoke('close_atlas');s.profile.map_known=discovered;
                    g.invoke('toggle_satchel');g.invoke('toggle_memories');
                    for(let i=0;i<5;i++)if(!s.hud.some(item=>item.id==='memory_art_'+i) ||
                        !s.hud.some(item=>item.id==='memory_state_'+i && item.text.startsWith('Cleared')))
                        throw Error('The satchel must illustrate each recovered memory');
                    if(s.hud.some(item=>item.id==='memory_art_5'))throw Error('The Crown memory is still locked');
                    g.invoke('close_satchel');g.invoke('travel',['field',0]);
                    s.player.x=s.entrances[0].x;s.player.y=s.entrances[0].y+45;s.camera_snap=true;
                    g.invoke('locate_player');g.invoke('refresh_hud');
                    if(!s.hud.some(item=>item.id==='dungeon_walk_in' && item.text==='CLEARED · WALK IN') ||
                        !s.hud.some(item=>item.id==='map_dungeon_0' && item.sprite==='memory/check'))
                        throw Error('A cleared dungeon must show its status at the entrance and minimap');
                    g.invoke('toggle_atlas');
                    const index=s.atlas_entries.findIndex(site=>site.id==='dungeon_0');
                    g.invoke('select_atlas_entry',[index]);g.invoke('refresh_hud');
                    if(!s.hud.some(item=>item.id==='atlas_status_dungeon_0' && item.text==='CLEARED') ||
                        !s.hud.some(item=>item.id==='map_dungeon_0' && item.sprite==='memory/check'))
                        throw Error('The atlas must mark cleared dungeons by text and symbol');
                    g.invoke('close_atlas');
                    evergreenEnter(s.final_gate_x,s.final_gate_y,'crown');
                    if(!s.final_dungeon || s.puzzle_controls.length!==6 || s.enemies[1].base_sprite!=='boss/crown')
                        throw Error('The far-country gate must open a distinct final dungeon');
                    g.paused=true;
                }""")
                if screenshot:
                    for chamber, x in enumerate([480, 1440, 2400]):
                        page.evaluate("""x => {
                            const g=__RuneSprite2D,s=g.app.state;
                            s.player.x=x;s.player.y=350;
                            s.pip.x=x-28;s.pip.y=342;s.camera_snap=true;
                            g.invoke('refresh_hud');
                        }""", x)
                        capture_canvas(page, screenshot.with_name(
                            f"{screenshot.stem}-crown-{chamber}{screenshot.suffix}",
                        ))
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    s.player.x=185;s.player.y=350;s.camera_snap=true;
                    s.invulnerable=100000;g.paused=false;
                    evergreenSolvePuzzle(true);
                    evergreenSettleEnemy(0);evergreenSettleEnemy(2);
                    evergreenSolveTrial(true);
                    evergreenWalkTo(2450,350);evergreenSettleEnemy(1);
                    const crystal=s.drops.find(drop=>drop.kind==='life');
                    if(!crystal || crystal.slot!==5 || s.max_hp!==3)
                        throw Error('The Crown must drop an unclaimed capacity crystal');
                    const tones=evergreenAudioWaves.triangle || 0;
                    evergreenWalkTo(crystal.x,crystal.y);g.invoke('update_items');g.invoke('refresh_hud');
                    if(s.max_hp!==4 || s.hp!==4 || !s.profile.boss_crystals[5])
                        throw Error('Collecting the Crown crystal must add life and fully heal');
                    const pickup={pose:s.player.sprite, glow:s.hud.some(a=>a.id==='pickup_glow'),
                        reward:s.hud.find(a=>a.id==='pickup_reward')?.sprite, slots:s.hud.filter(a=>a.id==='life_crystal').length,
                        notes:(evergreenAudioWaves.triangle || 0)-tones, lifeSlot:s.pickup_life_slot, ticks:s.pickup_ticks};
                    if(pickup.pose!=='wanderer/prize' || !pickup.glow || pickup.reward!=='life/crystal' || pickup.slots!==3 || pickup.notes<4)
                        throw Error('The hero should raise the glowing crystal and play its jingle before filling the new HUD slot '+JSON.stringify(pickup));
                    for(let tick=0;tick<s.pickup_hold_ticks+s.pickup_fly_ticks+4;tick++)g.step({});
                    if(!s.hud.some(a=>a.id==='pickup_life_pop') ||
                        !s.hud.some(a=>a.id==='life_crystal' && a.x===770 && a.scale>1))
                        throw Error('The extra life crystal should pop into its HUD place');
                    for(let tick=0;tick<s.pickup_pop_ticks;tick++)g.step({});
                    evergreenWalkTo(s.altar_x,s.altar_y+35);g.invoke('interact');
                    if(s.status!=='cinematic' || !s.profile.final_complete)
                        throw Error('The final guardian must lead into the Keeper scene');
                    g.paused=true;
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(
                        f"{screenshot.stem}-keeper{screenshot.suffix}",
                    ))
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    g.invoke('onKey',['KeyE']);
                    g.invoke('tick',[{roll:true}]);
                    if(s.story_index!==1)throw Error('Held confirmation must not skip a story line');
                    g.invoke('tick',[{}]);g.invoke('tick',[{fire:true}]);
                    if(s.story_index!==2)throw Error('Gamepad/touch action must advance the Keeper scene');
                    g.invoke('onClick',[480,470]);
                    if(s.status!=='map')throw Error('Click confirmation must reach the final choice');
                    g.invoke('finish',[2]);
                    if(s.status!=='map' || s.profile.ending!=='')
                        throw Error('True ending must remain locked');
                    g.invoke('onKey',['KeyE']);
                    s.player.x=s.npcs[4].x; s.player.y=s.npcs[4].y;
                    g.invoke('interact');
                    g.invoke('enter_final');
                    evergreenSolvePuzzle();
                    s.enemies=[]; evergreenSolveTrial();g.invoke('restore_memory');
                    for(let i=0;i<3;i++)g.invoke('next_story');
                    g.paused=true;
                }""")
                canvas = page.locator("canvas[data-rune-sprite2d]")
                canvas.focus()
                page.keyboard.press("3")
                assert page.evaluate("__RuneSprite2D.app.state.profile.ending") == "share"
                assert page.evaluate("__RuneSprite2D.app.state.pip.visible")
                assert page.evaluate("""() => {
                    const music=__RuneSprite2D.audioState;
                    return music.track==='shared_light' && music.tempo===100 && music.totalBars===8;
                }"""), "The restored Mirsklight arrangement should carry through the ending"
                if screenshot:
                    capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-ending{screenshot.suffix}"))
                page.evaluate("""() => {
                    const g=__RuneSprite2D;g.paused=false;
                    for(let i=0;i<1500;i++)g.step({});
                    g.paused=true;
                    if(!g.app.state.hud.some(item=>item.text==='Built with Vectrune / Sprite2D'))
                        throw Error('The ending must advance into readable credits');
                }""")
                if screenshot:
                    capture_canvas(page, screenshot.with_name(f"{screenshot.stem}-credits{screenshot.suffix}"))
                page.evaluate("__RuneSprite2D.flushSave()")
                assert page.evaluate("__RuneSprite2D.saveStatus") == "saved"
                page.reload(wait_until="networkidle")
                page.wait_for_function("window.__RuneSprite2D?.app.state.hud.length > 0")
                assert page.evaluate("__RuneSprite2D.app.state.profile.memories") == 5
                assert page.evaluate("__RuneSprite2D.app.state.profile.threads.every(Boolean)")
                assert page.evaluate("__RuneSprite2D.app.state.profile.ending") == "share"
                assert page.evaluate("__RuneSprite2D.app.state.profile.final_complete")
                assert page.evaluate("__RuneSprite2D.app.state.profile.boss_crystals[5]")
                page.get_by_role("button", name="Begin / Continue", exact=True).click()
                assert page.evaluate("""() => {
                    const s=__RuneSprite2D.app.state;
                    const crown=s.restoration_points.find(point=>point.index===5);
                    return s.profile.active_checkpoint===5 && s.room==='field' &&
                        s.player.x===crown.x && s.player.y===crown.y+30 &&
                        s.hp===3+s.profile.boss_crystals.filter(Boolean).length;
                }"""), "Continuing a completed save should use the last dungeon's checkpoint"
                assert page.evaluate("""() => {
                    const s=__RuneSprite2D.app.state;
                    return s.tree_stage===5 &&
                        s.scenery.find(a=>a.id==='briar_tree').sprite==='briar/bloom';
                }""")
                if screenshot:
                    page.evaluate("__RuneSprite2D.paused=true")
                    for stage in range(6):
                        page.evaluate("""stage => {
                            const g=__RuneSprite2D,s=g.app.state;
                            s.profile.memories=stage;
                            s.profile.restored=s.profile.restored.map((_,i)=>i<stage);
                            s.hp=s.max_hp;
                            g.invoke('travel',['village',0]);
                            s.story_active=false;g.invoke('refresh_hud');
                        }""", stage)
                        capture_canvas(page,
                            screenshot.with_name(f"{screenshot.stem}-tree-{stage}{screenshot.suffix}"),
                        )
                    page.evaluate("__RuneSprite2D.app.state.profile.memories=5")
                    page.evaluate("""() => {
                        const g=__RuneSprite2D,s=g.app.state;
                        s.tree_heal_ticks=180;g.invoke('refresh_hud');
                    }""")
                    capture_canvas(page, screenshot.with_name(
                        f"{screenshot.stem}-tree-healing{screenshot.suffix}",
                    ))

                # The canvas has a touch-sized escape from the final choice.
                page.evaluate("""() => {
                    const g=__RuneSprite2D, s=g.app.state;
                    g.invoke('enter_final');
                    evergreenSolvePuzzle();
                    s.enemies=[]; evergreenSolveTrial();g.invoke('restore_memory');
                    for(let i=0;i<3;i++)g.invoke('next_story');
                    g.invoke('refresh_hud');
                    if(s.status!=='map')throw Error('Escape test must begin at the actual final choice');
                }""")
                bounds = canvas.bounding_box()
                canvas.click(position={
                    "x": bounds["width"] * 480 / 960,
                    "y": bounds["height"] * 488 / 640,
                })
                page.wait_for_function("__RuneSprite2D.app.state.room === 'village'")
                assert page.evaluate("__RuneSprite2D.app.state.profile.ending") == "share"
                # A completed save made before the extra trial remains compatible.
                page.evaluate("""() => {
                    delete __RuneSprite2D.app.state.profile.final_complete;
                    __RuneSprite2D.flushSave();
                }""")
                page.reload(wait_until="networkidle")
                page.wait_for_function("window.__RuneSprite2D?.app.state.hud.length > 0")
                page.get_by_role("button", name="Begin / Continue", exact=True).click()
                assert page.evaluate("__RuneSprite2D.app.state.profile.final_complete")
                assert page.evaluate("__RuneSprite2D.app.state.profile.ending") == "share"
                page.locator("canvas[data-rune-sprite2d]").focus()
                page.keyboard.press("t")
                assert page.evaluate("__RuneSprite2D.app.state.menu") == "title"
                assert page.evaluate("__RuneSprite2D.app.state.profile.memories") == 5
                click_canvas(page, 480, 504)
                page.keyboard.press("Escape")
                assert page.evaluate("__RuneSprite2D.app.state.menu") == "title"
                assert page.evaluate("__RuneSprite2D.app.state.profile.memories") == 5
                click_canvas(page, 480, 444)
                assert page.evaluate("__RuneSprite2D.app.state.status") == "playing"
                page.get_by_role("button", name="New game / R", exact=True).click()
                page.keyboard.press("Enter")
                assert page.evaluate("__RuneSprite2D.app.state.menu") == ""
                assert page.evaluate("__RuneSprite2D.app.state.profile.memories") == 5
                page.get_by_role("button", name="New game / R", exact=True).click()
                page.get_by_role("button", name="Move right", exact=True).click()
                assert page.evaluate("__RuneSprite2D.app.state.menu_choice") == 1
                page.get_by_role("button", name="Move left", exact=True).click()
                assert page.evaluate("__RuneSprite2D.app.state.menu_choice") == 0
                page.get_by_role("button", name="Move right", exact=True).click()
                page.get_by_role("button", name="INTERACT", exact=True).click()
                assert page.evaluate("__RuneSprite2D.app.state.profile.memories") == 5
                assert page.evaluate("__RuneSprite2D.app.state.menu") == ""
                page.get_by_role("button", name="New game / R", exact=True).click()
                click_canvas(page, 630, 386)
                assert page.evaluate("""() => {
                    const s=__RuneSprite2D.app.state;
                    return s.status==='playing' && s.menu==='' && s.hp===3 &&
                        s.tree_stage===0 && s.profile.memories===0 &&
                        s.profile.secrets.every(v=>!v) && s.profile.threads.every(v=>!v) &&
                        s.profile.ending==='' && !s.profile.final_complete &&
                        s.hazards.length===0 && s.remnants.length===0;
                }"""), "Confirmed reset must replace the entire journey"
                page.evaluate("__RuneSprite2D.flushSave()")
                page.reload(wait_until="networkidle")
                page.wait_for_function("window.__RuneSprite2D?.app.state.hud.length > 0")
                assert page.evaluate("__RuneSprite2D.app.state.menu") == "title"
                assert page.evaluate("__RuneSprite2D.app.state.profile.memories") == 0
                assert page.evaluate("__RuneSprite2D.app.state.profile.ending") == ""
                page.evaluate("""() => {
                    const g=__RuneSprite2D,s=g.app.state;
                    g.invoke('start');
                    if(s.world_width!==5760 || s.world_height!==4320)
                        throw Error('The southern expansion must be part of the connected world');
                    s.player.x=2890;s.player.y=3740;
                    for(let i=0;i<732;i++) g.invoke('move_player',[2.7,0]);
                    g.invoke('locate_player');
                    if(s.player.x<4850 || s.area_name!=='Lantern Reach')
                        throw Error('The Reedwater Causeway must be traversable on foot');
                    for(let i=0;i<74;i++) g.invoke('move_player',[0,2.7]);
                    g.invoke('interact');g.invoke('interact');
                    if(s.profile.gold!==42 || !s.profile.reach_cache)
                        throw Error("The surveyor's chest must award gold only once");
                    g.flushSave();
                }""")
                page.reload(wait_until="networkidle")
                page.wait_for_function("window.__RuneSprite2D?.app.state.hud.length > 0")
                assert page.evaluate("__RuneSprite2D.app.state.profile.reach_cache")
                assert page.evaluate("__RuneSprite2D.app.state.profile.lost_ruby") == 2
                assert page.evaluate("__RuneSprite2D.app.state.profile.gold") == 42
                check_magic(page)
                assert not errors, errors
                context.close()
                check_mobile_controls(browser, f"http://127.0.0.1:{server.server_port}/")
                browser.close()
        finally:
            server.shutdown()
            server.server_close()
            thread.join()
    print(f"Evergreen {browser_name}: rendering, controls, puzzles, ending and persistence passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/vectrune")
    parser.add_argument("--screenshot", type=Path)
    parser.add_argument("--browser", choices=["chromium", "webkit"], default="chromium")
    args = parser.parse_args()
    check(args.binary.resolve(), args.screenshot, args.browser)
