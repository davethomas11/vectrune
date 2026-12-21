//! Sparse voxel storage and swept player movement shared by native hosts.
//!
//! Guppie's compiler exposes a restricted subset of this component.

use std::collections::BTreeMap;

const MAX_AXIS: usize = 4096;
const MAX_DEPTH: usize = 256;
const MAX_CELLS: u64 = 2_147_483_647;
const MAX_CHUNKS: usize = 16_384;

fn integer(value: f64, min: usize, max: usize, label: &str) -> Result<usize, String> {
    if !value.is_finite() || value.fract() != 0.0 || value < min as f64 || value > max as f64 {
        return Err(format!("{label} must be an integer from {min} to {max}"));
    }
    Ok(value as usize)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoxelPlayer {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub angle: f64,
    pub pitch: f64,
    pub vz: f64,
}

impl Default for VoxelPlayer {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            z: 1.0,
            angle: 0.0,
            pitch: 0.0,
            vz: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VoxelMovement {
    pub jump_speed: f64,
    pub gravity: f64,
    pub auto_step: bool,
}

impl Default for VoxelMovement {
    fn default() -> Self {
        Self {
            jump_speed: 0.28,
            gravity: 0.035,
            auto_step: true,
        }
    }
}

#[derive(Debug)]
struct Chunk {
    cells: [u16; 64],
    population: usize,
}

/// Dimensions and materials are immutable; shared owners can hold this in
/// `Rc<RefCell<_>>` so fills are visible through all aliases.
#[derive(Debug)]
pub struct VoxelWorld {
    dimensions: [usize; 3],
    chunk_dimensions: [usize; 3],
    materials: Vec<String>,
    chunks: BTreeMap<usize, Chunk>,
}

impl VoxelWorld {
    pub fn new(
        width: f64,
        height: f64,
        depth: f64,
        materials: Vec<String>,
    ) -> Result<Self, String> {
        let dimensions = [
            integer(width, 1, MAX_AXIS, "Voxel width")?,
            integer(height, 1, MAX_AXIS, "Voxel height")?,
            integer(depth, 1, MAX_DEPTH, "Voxel depth")?,
        ];
        if dimensions.iter().map(|&axis| axis as u64).product::<u64>() > MAX_CELLS {
            return Err("Chunked world exceeds logical cell limit".into());
        }
        if materials.is_empty() || materials.len() > 256 || materials.iter().any(String::is_empty) {
            return Err(
                "Voxel world needs material names and an exactly sized array of valid block IDs"
                    .into(),
            );
        }
        Ok(Self {
            dimensions,
            chunk_dimensions: dimensions.map(|axis| axis.div_ceil(4)),
            materials,
            chunks: BTreeMap::new(),
        })
    }

    pub fn dimensions(&self) -> [usize; 3] {
        self.dimensions
    }
    pub fn materials(&self) -> &[String] {
        &self.materials
    }
    pub fn resident_chunks(&self) -> usize {
        self.chunks.len()
    }

    /// Import Rune-Web's x-fastest, 64-cell chunks after validating every cell.
    pub fn from_chunks(
        width: f64,
        height: f64,
        depth: f64,
        materials: Vec<String>,
        chunks: BTreeMap<usize, [u16; 64]>,
    ) -> Result<Self, String> {
        let mut world = Self::new(width, height, depth, materials)?;
        if chunks.len() > MAX_CHUNKS {
            return Err("Chunked world exceeds resident chunk budget".into());
        }
        let [cw, ch, cd] = world.chunk_dimensions;
        for (id, cells) in chunks {
            if id >= cw * ch * cd {
                return Err("Invalid voxel chunk index".into());
            }
            let base = [(id % cw) * 4, ((id / cw) % ch) * 4, (id / (cw * ch)) * 4];
            let mut population = 0;
            for (index, &block) in cells.iter().enumerate() {
                if block as usize > world.materials.len() {
                    return Err("Invalid voxel block ID".into());
                }
                if block != 0 {
                    let position = [
                        base[0] + index % 4,
                        base[1] + (index / 4) % 4,
                        base[2] + index / 16,
                    ];
                    if (0..3).any(|axis| position[axis] >= world.dimensions[axis]) {
                        return Err("Solid chunk cell outside world".into());
                    }
                    population += 1;
                }
            }
            if population != 0 {
                world.chunks.insert(id, Chunk { cells, population });
            }
        }
        Ok(world)
    }

    pub fn from_snapshot(value: &serde_json::Value) -> Result<Self, String> {
        let number = |name: &str| {
            value
                .get(name)
                .and_then(serde_json::Value::as_f64)
                .ok_or_else(|| format!("Voxel snapshot needs numeric {name}"))
        };
        let materials = value
            .get("materials")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| "Voxel snapshot needs material names".to_owned())?
            .iter()
            .map(|material| {
                material
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "Voxel material names must be strings".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(chunks) = value.get("chunks").and_then(serde_json::Value::as_object) {
            let mut parsed = BTreeMap::new();
            for (id, cells) in chunks {
                let id = id
                    .parse::<usize>()
                    .map_err(|_| "Invalid voxel chunk index".to_owned())?;
                let cells = cells
                    .as_array()
                    .filter(|cells| cells.len() == 64)
                    .ok_or_else(|| "Voxel chunks must contain 64 cells".to_owned())?;
                let mut parsed_cells = [0; 64];
                for (target, value) in parsed_cells.iter_mut().zip(cells) {
                    let value = value
                        .as_u64()
                        .filter(|value| *value <= u64::from(u16::MAX))
                        .ok_or_else(|| "Invalid voxel block ID".to_owned())?;
                    *target = value as u16;
                }
                parsed.insert(id, parsed_cells);
            }
            return Self::from_chunks(
                number("width")?,
                number("height")?,
                number("depth")?,
                materials,
                parsed,
            );
        }
        let mut world = Self::new(
            number("width")?,
            number("height")?,
            number("depth")?,
            materials,
        )?;
        let cells = value
            .get("cells")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| "Voxel snapshot needs cells or chunks".to_owned())?;
        let volume = world.dimensions.iter().product::<usize>();
        if cells.len() != volume {
            return Err("Voxel snapshot cell count does not match its dimensions".into());
        }
        let [width, height, _] = world.dimensions;
        let [cw, ch, _] = world.chunk_dimensions;
        for (index, cell) in cells.iter().enumerate() {
            let block = cell
                .as_u64()
                .filter(|block| *block <= world.materials.len() as u64)
                .ok_or_else(|| "Invalid voxel block ID".to_owned())? as u16;
            if block == 0 {
                continue;
            }
            let x = index % width;
            let y = (index / width) % height;
            let z = index / (width * height);
            let chunk_id = ((z / 4) * ch + y / 4) * cw + x / 4;
            let local = ((z % 4) * 4 + y % 4) * 4 + x % 4;
            let chunk = world.chunks.entry(chunk_id).or_insert_with(|| Chunk {
                cells: [0; 64],
                population: 0,
            });
            chunk.cells[local] = block;
            chunk.population += 1;
        }
        Ok(world)
    }

    pub fn chunks(&self) -> impl Iterator<Item = (usize, &[u16; 64])> {
        self.chunks.iter().map(|(&id, chunk)| (id, &chunk.cells))
    }

    /// Pack sparse chunks and their material texture IDs into vec4u records
    /// consumed by the native terrain shader.
    pub fn render_buffer(
        &self,
        texture_ids: &BTreeMap<String, u32>,
    ) -> Result<Vec<[u32; 4]>, String> {
        let chunk_count = self.chunks.len();
        let mut records = Vec::with_capacity(2 + chunk_count * 9 + self.materials.len());
        records.push([
            self.dimensions[0] as u32,
            self.dimensions[1] as u32,
            self.dimensions[2] as u32,
            chunk_count as u32,
        ]);
        records.push([self.materials.len() as u32, 0, 0, 0]);
        for (&id, chunk) in &self.chunks {
            records.push([id as u32, 0, 0, 0]);
            for group in 0..8 {
                let first = group * 8;
                let mut packed = [0; 4];
                for (lane, value) in packed.iter_mut().enumerate() {
                    let low = u32::from(chunk.cells[first + lane * 2]);
                    let high = u32::from(chunk.cells[first + lane * 2 + 1]);
                    *value = low | (high << 16);
                }
                records.push(packed);
            }
        }
        for material in &self.materials {
            let texture = texture_ids
                .get(material)
                .copied()
                .ok_or_else(|| format!("Unknown voxel material texture: {material}"))?;
            records.push([texture, 0, 0, 0]);
        }
        Ok(records)
    }

    fn location(&self, x: usize, y: usize, z: usize) -> (usize, usize) {
        let [cw, ch, _] = self.chunk_dimensions;
        (
            ((z / 4) * ch + y / 4) * cw + x / 4,
            ((z % 4) * 4 + y % 4) * 4 + x % 4,
        )
    }

    fn read_unchecked(&self, x: usize, y: usize, z: usize) -> u16 {
        let (chunk, cell) = self.location(x, y, z);
        self.chunks.get(&chunk).map_or(0, |chunk| chunk.cells[cell])
    }

    pub fn get(&self, x: f64, y: f64, z: f64) -> Result<u16, String> {
        let [width, height, depth] = self.dimensions;
        Ok(self.read_unchecked(
            integer(x, 0, width - 1, "Voxel x")?,
            integer(y, 0, height - 1, "Voxel y")?,
            integer(z, 0, depth - 1, "Voxel z")?,
        ))
    }

    /// Validate the complete box and resident budget before modifying any cells.
    pub fn fill(&mut self, from: [f64; 3], size: [f64; 3], block: f64) -> Result<(), String> {
        let mut start = [0; 3];
        let mut end = [0; 3];
        for axis in 0..3 {
            start[axis] = integer(
                from[axis],
                0,
                self.dimensions[axis] - 1,
                "Voxel fill origin",
            )?;
            let span = integer(
                size[axis],
                1,
                self.dimensions[axis] - start[axis],
                "Voxel fill size",
            )?;
            end[axis] = start[axis] + span;
        }
        let block = integer(block, 0, self.materials.len(), "Voxel fill block")? as u16;
        let lo = start.map(|value| value / 4);
        let hi = end.map(|value| (value - 1) / 4);
        let [cw, ch, _] = self.chunk_dimensions;
        let ids = if block == 0 {
            self.chunks.keys().copied().collect::<Vec<_>>()
        } else {
            let count = (hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1) * (hi[2] - lo[2] + 1);
            if count > MAX_CHUNKS {
                return Err("Chunked world exceeds resident chunk budget".into());
            }
            let mut ids = Vec::with_capacity(count);
            let mut total = self.chunks.len();
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        let id = (z * ch + y) * cw + x;
                        if !self.chunks.contains_key(&id) {
                            total += 1;
                        }
                        if total > MAX_CHUNKS {
                            return Err("Chunked world exceeds resident chunk budget".into());
                        }
                        ids.push(id);
                    }
                }
            }
            ids
        };
        for id in ids {
            let base = [(id % cw) * 4, ((id / cw) % ch) * 4, (id / (cw * ch)) * 4];
            let a = std::array::from_fn::<_, 3, _>(|i| start[i].max(base[i]));
            let b = std::array::from_fn::<_, 3, _>(|i| end[i].min(base[i] + 4));
            if (0..3).any(|i| a[i] >= b[i]) {
                continue;
            }
            let chunk = self.chunks.entry(id).or_insert_with(|| Chunk {
                cells: [0; 64],
                population: 0,
            });
            for z in a[2]..b[2] {
                for y in a[1]..b[1] {
                    for x in a[0]..b[0] {
                        let cell = ((z % 4) * 4 + y % 4) * 4 + x % 4;
                        let old = chunk.cells[cell];
                        if old == 0 && block != 0 {
                            chunk.population += 1;
                        }
                        if old != 0 && block == 0 {
                            chunk.population -= 1;
                        }
                        chunk.cells[cell] = block;
                    }
                }
            }
            if chunk.population == 0 {
                self.chunks.remove(&id);
            }
        }
        Ok(())
    }

    fn clear_body(&self, x: f64, y: f64, z: f64) -> bool {
        let [width, height, depth] = self.dimensions.map(|v| v as f64);
        if x < 0.25
            || y < 0.25
            || x > width - 0.25
            || y > height - 0.25
            || z < 1.0
            || z + 1.6 > depth
        {
            return false;
        }
        for dx in [-0.24, 0.24] {
            for dy in [-0.24, 0.24] {
                for bz in ((z + 0.001).floor() as usize)..=((z + 1.599).floor() as usize) {
                    if self.read_unchecked((x + dx).floor() as usize, (y + dy).floor() as usize, bz)
                        != 0
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    pub fn move_player(
        &self,
        mut player: VoxelPlayer,
        dx: f64,
        dy: f64,
        jump: bool,
        options: VoxelMovement,
    ) -> Result<VoxelPlayer, String> {
        let [width, height, depth] = self.dimensions.map(|v| v as f64);
        if ![
            player.x,
            player.y,
            player.z,
            player.angle,
            player.pitch,
            player.vz,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            return Err("Voxel player needs finite x, y, z, angle, pitch and vz".into());
        }
        if player.x < 0.25
            || player.y < 0.25
            || player.x > width - 0.25
            || player.y > height - 0.25
            || player.z < 1.0
            || player.z + 1.6 > depth
            || player.vz.abs() > 1.0
            || player.pitch.abs() > 90.0
        {
            return Err("Voxel player must be inside movement bounds, with pitch within 90 degrees and vz within 1".into());
        }
        if !options.jump_speed.is_finite()
            || options.jump_speed <= 0.0
            || options.jump_speed > 1.0
            || !options.gravity.is_finite()
            || options.gravity <= 0.0
            || options.gravity > 0.3
        {
            return Err("Voxel movement needs jumpSpeed in (0, 1], gravity in (0, 0.3] and boolean autoStep".into());
        }
        if !dx.is_finite() || !dy.is_finite() || dx.hypot(dy) > 1.0 {
            return Err(
                "Voxel movement needs finite deltas of at most one tile and a boolean jump".into(),
            );
        }
        let grounded = !self.clear_body(player.x, player.y, player.z - 0.05);
        if jump && grounded {
            player.vz = options.jump_speed;
        }
        player.vz = (player.vz - options.gravity).max(-0.3);
        let steps = (dx.abs().max(dy.abs()).max(player.vz.abs()) / 0.05)
            .ceil()
            .max(1.0) as usize;
        for _ in 0..steps {
            for (horizontal_x, delta) in [(true, dx / steps as f64), (false, dy / steps as f64)] {
                let x = player.x + if horizontal_x { delta } else { 0.0 };
                let y = player.y + if horizontal_x { 0.0 } else { delta };
                if self.clear_body(x, y, player.z) {
                    if horizontal_x {
                        player.x += delta;
                    } else {
                        player.y += delta;
                    }
                } else if options.auto_step
                    && grounded
                    && delta != 0.0
                    && self.clear_body(x, y, player.z.floor() + 1.0)
                {
                    player.z = player.z.floor() + 1.0;
                    if horizontal_x {
                        player.x += delta;
                    } else {
                        player.y += delta;
                    }
                    player.vz = 0.0;
                }
            }
            if self.clear_body(player.x, player.y, player.z + player.vz / steps as f64) {
                player.z += player.vz / steps as f64;
            } else {
                if player.vz < 0.0 {
                    player.z = (player.z + 0.5).floor();
                }
                player.vz = 0.0;
            }
        }
        Ok(player)
    }
}
