use host::Snapshot;
use lifecycle::Game;
fn main() -> Result<(), String> {
    campaign_cases()?;
    let mut game = State::default();
    game.initialize()?;
    assert_eq!(game.v_status.string(), "title");
    game.tick(&Default::default())?;
    assert_eq!(game.f_logo, "STARFALL");
    assert_eq!(game.f_scenery[1].f_model, "sf/kepler_exterior");
    game.validate()?;
    game.command("board")?;
    for _ in 0..12 { game.tick(&Default::default())?; }
    assert_eq!(game.v_blackout.num(), 1.0);
    assert!(game.f_crawl_text.contains("HELIOS"));
    for _ in 0..12 { game.tick(&Default::default())?; }
    assert!(game.v_crawl_distance.num() > 0.0);
    assert!(game.f_logo.is_empty());
    assert_eq!(game.v_status.string(), "intro");
    game.command("board")?;
    let mut input = std::collections::BTreeMap::new();
    for _ in 0..132 {
        game.tick(&input)?;
    }
    assert_eq!(game.v_status.string(), "playing");
    game.command("toggle_map")?;
    input.insert("right".into(), true);
    game.tick(&input)?;
    assert_eq!(game.v_player.get("x").num(), 9.);
    game.command("toggle_map")?;
    input.insert("fire".into(), true);
    for _ in 0..240 {
        let x = game.v_player.get("x").num();
        if x > 48.5 {
            break;
        }
        input.insert("jump".into(), x > 21.5 && x < 25.);
        game.tick(&input)?;
    }
    let world = game.f_world.clone().unwrap();
    let enemies = game.f_enemies.len();
    input.clear();
    input.insert("use".into(), true);
    game.tick(&input)?;
    assert_eq!(game.v_sector_id.string(), "jet_vault");
    game.validate()?;
    input.clear();
    game.tick(&input)?;
    input.insert("use".into(), true);
    game.tick(&input)?;
    assert_eq!(game.v_sector_id.string(), "station");
    assert!(std::rc::Rc::ptr_eq(&world, game.f_world.as_ref().unwrap()));
    assert_eq!(game.f_enemies.len(), enemies);
    assert_eq!(game.v_player.get("x").num(), 46.);
    game.validate()?;
    let saved = game.persistence_snapshot()?;
    let mut restored = State::default();
    restored.persistence_restore(&saved)?;
    restored.initialize()?;
    assert_eq!(restored.persistence_snapshot()?, saved);
    Ok(())
}
