use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub window: Window,
    pub buffers: Vec<Buffer>,
    #[serde(default)]
    pub targets: Vec<String>,
    pub shaders: Vec<Shader>,
    pub pipelines: Vec<Pipeline>,
    pub frame: Vec<Step>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Window {
    pub title: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Buffer {
    pub name: String,
    pub count: u32,
    pub stride: u32,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shader {
    pub name: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pipeline {
    pub name: String,
    pub shader: usize,
    pub compute: Option<String>,
    pub vertex: String,
    pub fragment: String,
    pub blend: String,
    #[serde(default)]
    pub depth: bool,
    #[serde(default)]
    pub depth_equal: bool,
    #[serde(default)]
    pub target: Option<usize>,
    #[serde(default)]
    pub texture: Option<usize>,
    pub vertices: u32,
    pub instances: u32,
    pub bindings: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Step {
    Dispatch { pipeline: usize, groups: u32 },
    Draw { pipeline: usize },
}
