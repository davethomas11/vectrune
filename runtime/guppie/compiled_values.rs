// Values for native actions with variable-shaped records. The compiler emits
// Rust control flow and field accesses. No action source is parsed at runtime.
use super::{shared_record::SharedRecord, voxel};
use serde_json::Value as Json;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub type World = Rc<RefCell<voxel::VoxelWorld>>;
pub type Fallible<T> = Result<T, String>;

#[derive(Clone, Default)]
pub enum V {
    #[default]
    Nil,
    N(f64),
    B(bool),
    S(Rc<str>),
    Object(Rc<RefCell<BTreeMap<String, V>>>),
    Array(Rc<RefCell<Vec<V>>>),
    World(World),
    Cells(World),
}

impl V {
    pub fn text(s: &str) -> Self {
        Self::S(s.into())
    }
    pub fn array(items: Vec<Self>) -> Self {
        Self::Array(Rc::new(RefCell::new(items)))
    }
    pub fn object(items: impl IntoIterator<Item = (&'static str, Self)>) -> Self {
        Self::record(
            items
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }
    fn record(fields: BTreeMap<String, Self>) -> Self {
        Self::Object(Rc::new(RefCell::new(fields)))
    }
    pub fn from_json(value: Json) -> Self {
        match value {
            Json::Null => Self::Nil,
            Json::Bool(b) => Self::B(b),
            Json::Number(n) => Self::N(n.as_f64().unwrap()),
            Json::String(s) => Self::S(s.into()),
            Json::Array(a) => Self::array(a.into_iter().map(Self::from_json).collect()),
            Json::Object(o) => Self::record(
                o.into_iter()
                    .map(|(k, v)| (k, Self::from_json(v)))
                    .collect(),
            ),
        }
    }
    pub fn input(keys: &BTreeMap<String, bool>) -> Self {
        Self::record(keys.iter().map(|(k, v)| (k.clone(), Self::B(*v))).collect())
    }
    pub fn truth(&self) -> bool {
        match self {
            Self::Nil => false,
            Self::B(v) => *v,
            Self::N(n) => *n != 0. && !n.is_nan(),
            Self::S(s) => !s.is_empty(),
            _ => true,
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Self::N(n) => *n,
            Self::B(b) => u8::from(*b) as f64,
            Self::S(s) => s.parse().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }
    pub fn copy_text(&self, out: &mut String) -> Fallible<()> {
        let Self::S(text) = self else {
            return Err("expected string for display".into());
        };
        if out.as_str() != text.as_ref() {
            out.clear();
            out.push_str(text);
        }
        Ok(())
    }
    pub fn string(&self) -> String {
        match self {
            Self::N(n) => ryu_js::Buffer::new().format(*n).to_owned(),
            Self::B(b) => b.to_string(),
            Self::S(s) => s.to_string(),
            Self::Nil => "null".into(),
            _ => "[object Object]".into(),
        }
    }
    pub fn same(&self, b: &Self) -> bool {
        match (self, b) {
            (Self::N(x), Self::N(y)) => x == y,
            (Self::S(x), Self::S(y)) => x == y,
            (Self::B(x), Self::B(y)) => x == y,
            (Self::Nil, Self::Nil) => true,
            (Self::Object(x), Self::Object(y)) => Rc::ptr_eq(x, y),
            (Self::Array(x), Self::Array(y)) => Rc::ptr_eq(x, y),
            (Self::World(x), Self::World(y)) => Rc::ptr_eq(x, y),
            _ => false,
        }
    }
    pub fn plus(self, b: Self) -> Self {
        if matches!(self, Self::S(_)) || matches!(b, Self::S(_)) {
            Self::S((self.string() + &b.string()).into())
        } else {
            Self::N(self.num() + b.num())
        }
    }
    pub fn get(&self, key: &str) -> Self {
        match self {
            Self::Object(o) => o.borrow().get(key).cloned().unwrap_or_default(),
            Self::Array(a) if key == "length" => Self::N(a.borrow().len() as f64),
            Self::World(w) => match key {
                "storage" => Self::text("chunked"),
                "cells" => Self::Cells(w.clone()),
                "width" | "height" | "depth" => Self::N(
                    w.borrow().dimensions()[match key {
                        "width" => 0,
                        "height" => 1,
                        _ => 2,
                    }] as f64,
                ),
                _ => Self::Nil,
            },
            _ => Self::Nil,
        }
    }
    pub fn at(&self, i: Self) -> Self {
        let n = i.num();
        if let Self::Object(_) = self {
            return self.get(&i.string());
        }
        if !n.is_finite() || n < 0. || n.fract() != 0. {
            return Self::Nil;
        }
        let idx = n as usize;
        match self {
            Self::Array(a) => a.borrow().get(idx).cloned().unwrap_or_default(),
            Self::Cells(w) => {
                let w = w.borrow();
                let [x, y, _] = w.dimensions();
                Self::N(
                    w.get((idx % x) as f64, (idx / x % y) as f64, (idx / x / y) as f64)
                        .unwrap_or(0) as f64,
                )
            }
            _ => Self::Nil,
        }
    }
    pub fn set(&self, key: &str, value: Self) -> Fallible<()> {
        let Self::Object(o) = self else {
            return Err(format!("expected record for {key}"));
        };
        let mut fields = o.borrow_mut();
        if let Some(old) = fields.get_mut(key) {
            *old = value;
        } else {
            fields.insert(key.into(), value);
        }
        Ok(())
    }
    pub fn push(&self, value: Self) -> Fallible<()> {
        let Self::Array(a) = self else {
            return Err("push requires an array".into());
        };
        let mut items = a.borrow_mut();
        if items.len() >= 1024 {
            return Err("collection exceeds 1024 items".into());
        }
        items.push(value);
        Ok(())
    }
    pub fn items(&self) -> Fallible<Vec<Self>> {
        match self {
            Self::Array(a) => Ok(a.borrow().clone()),
            _ => Err("expected an array".into()),
        }
    }
    pub fn slice(&self, start: Self) -> Fallible<Self> {
        let mut items = self.items()?;
        let index = start.num() as isize;
        let start = if index < 0 {
            items.len().saturating_sub(index.unsigned_abs())
        } else {
            (index as usize).min(items.len())
        };
        Ok(Self::array(items.split_off(start)))
    }
    pub fn nearby(&self, point: Self, radius: Self) -> Fallible<Self> {
        let mut items = self.items()?;
        let r = radius.num();
        let axes = if matches!(point.get("z"), Self::Nil) {
            2
        } else {
            3
        };
        items.retain(|item| {
            ["x", "y", "z"][..axes]
                .iter()
                .map(|key| (item.get(key).num() - point.get(key).num()).powi(2))
                .sum::<f64>()
                <= r * r
        });
        Ok(Self::array(items))
    }
    pub fn range(start: Self, end: Self, step: Self) -> Fallible<Self> {
        let (mut i, end, step) = (start.num(), end.num(), step.num());
        if step == 0. || !step.is_finite() {
            return Err("invalid range step".into());
        }
        let mut items = Vec::new();
        while if step > 0. { i < end } else { i > end } {
            if items.len() >= 4096 {
                return Err("range exceeds 4096".into());
            }
            items.push(Self::N(i));
            i += step;
        }
        Ok(Self::array(items))
    }
    pub fn world(&self) -> Fallible<World> {
        if let Self::World(w) = self {
            Ok(w.clone())
        } else {
            Err("expected a voxel world".into())
        }
    }
    fn player(p: voxel::VoxelPlayer) -> Self {
        Self::object([
            ("x", Self::N(p.x)),
            ("y", Self::N(p.y)),
            ("z", Self::N(p.z)),
            ("angle", Self::N(p.angle)),
            ("pitch", Self::N(p.pitch)),
            ("vz", Self::N(p.vz)),
        ])
    }
    fn number(&self, k: &str, default: f64) -> f64 {
        match self.get(k) {
            Self::Nil => default,
            v => v.num(),
        }
    }
    pub fn level(fg: Self, bg: Self, options: Self) -> Fallible<Self> {
        let level = super::guppie_side_level(
            fg.string(),
            Some(bg.string()),
            super::guppie_sidemap::SideLevelOptions {
                margin_z: match options.get("margin_z") {
                    Self::N(n) => Some(n),
                    _ => None,
                },
                ..Default::default()
            },
        )?;
        let list = |a: Vec<Json>| Self::array(a.into_iter().map(Self::from_json).collect());
        Ok(Self::object([
            ("world", Self::World(Rc::new(RefCell::new(level.world)))),
            ("width", Self::N(level.width as f64)),
            ("height", Self::N(level.height as f64)),
            ("spawn", Self::player(level.spawn)),
            ("entities", list(level.entities)),
            ("scenery", list(level.scenery)),
            ("barriers", list(level.barriers)),
            ("hazards", list(level.hazards)),
            ("ladders", list(level.ladders)),
            ("boss_doors", list(level.boss_doors)),
            ("checkpoints", list(level.checkpoints)),
            ("pickups", list(level.pickups)),
            ("boss", Self::from_json(serde_json::json!(level.boss))),
        ]))
    }
    pub fn make_world(x: Self, y: Self, z: Self, materials: Self) -> Fallible<Self> {
        let materials = materials.items()?.iter().map(Self::string).collect();
        Ok(Self::World(Rc::new(RefCell::new(voxel::VoxelWorld::new(
            x.num(),
            y.num(),
            z.num(),
            materials,
        )?))))
    }
    pub fn fill(self, from: Self, size: Self, block: Self) -> Fallible<Self> {
        let xyz = |v: Self| std::array::from_fn(|i| v.at(Self::N(i as f64)).num());
        self.world()?
            .borrow_mut()
            .fill(xyz(from), xyz(size), block.num())?;
        Ok(self)
    }
    pub fn movement(&self, p: Self, dx: Self, dy: Self, jump: Self, opt: Self) -> Fallible<Self> {
        let player = voxel::VoxelPlayer {
            x: p.get("x").num(),
            y: p.get("y").num(),
            z: p.get("z").num(),
            angle: p.number("angle", 0.),
            pitch: p.number("pitch", 0.),
            vz: p.number("vz", 0.),
        };
        let movement = voxel::VoxelMovement {
            jump_speed: opt.number("jumpSpeed", 0.28),
            gravity: opt.number("gravity", 0.035),
            auto_step: !matches!(opt.get("autoStep"), Self::B(false)),
        };
        Ok(Self::player(self.world()?.borrow().move_player(
            player,
            dx.num(),
            dy.num(),
            jump.truth(),
            movement,
        )?))
    }
    pub fn model(&self) -> Fallible<Option<SharedRecord>> {
        if matches!(self, Self::Nil) {
            return Ok(None);
        }
        let mut fields = serde_json::Map::new();
        for key in [
            "x", "y", "z", "angle", "pitch", "model", "scale", "visible", "dissolve",
        ] {
            let value = match self.get(key) {
                Self::N(n) if n.is_finite() => Json::from(n),
                Self::B(b) => Json::Bool(b),
                Self::S(s) => Json::String(s.to_string()),
                Self::Nil => continue,
                _ => return Err(format!("invalid model field {key}")),
            };
            fields.insert(key.into(), value);
        }
        SharedRecord::from_json(Json::Object(fields)).map(Some)
    }
    pub fn project(&self, out: &mut Vec<Instance>) -> Fallible<()> {
        let Self::Array(items) = self else {
            return Err("expected model collection".into());
        };
        let items = items.borrow();
        if items.len() > 1024 {
            return Err("model collection exceeds 1024".into());
        }
        out.resize_with(items.len(), Instance::default);
        for (v, item) in items.iter().zip(out) {
            let Self::S(model) = v.get("model") else {
                return Err("missing model".into());
            };
            item.f_model.clear();
            item.f_model.push_str(&model);
            item.f_x = v.get("x").num();
            item.f_y = v.get("y").num();
            item.f_z = v.number("z", 0.);
            item.f_angle = v.number("angle", 0.);
            item.f_pitch = v.number("pitch", 0.);
            item.f_scale = v.number("scale", 1.);
            item.f_visible = !matches!(v.get("visible"), Self::B(false));
            item.f_dissolve = v.number("dissolve", 0.);
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Instance {
    pub f_model: String,
    pub f_x: f64,
    pub f_y: f64,
    pub f_z: f64,
    pub f_angle: f64,
    pub f_pitch: f64,
    pub f_scale: f64,
    pub f_visible: bool,
    pub f_dissolve: f64,
}
