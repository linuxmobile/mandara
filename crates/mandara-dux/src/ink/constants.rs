//! Fixed numbers and shared data types of the ink engine.

use crate::color;
use crate::error::{DuxError, Result};
use crate::raster;

pub const INK_GRID_SIZE: usize = raster::INK_GRID_SIZE;
pub const INK_SAMPLES: usize = raster::INK_SAMPLE_COUNT;
pub const INK_ALPHA: f64 = 0.5;
pub const INK_FAINT: f64 = 0.15;

pub const OPTICAL_COVER: f64 = 0.5;
pub const OPTICAL_DENSITY: f64 = 0.25;
pub const OPTICAL_PULL: f64 = 0.5;
pub const OPTICAL_SHIFT: f64 = 0.04;
pub const OPTICAL_MARGIN: f64 = 4.0;
pub const OPTICAL_SPAN: f64 = 1.08;

pub const PLATE_ALPHA: f64 = 250.0 / 255.0;
pub const PLATE_RIM: f64 = 0.1;
pub const PLATE_LIGHT_NEAR: f64 = 26.0;
pub const PLATE_CHROMA_NEAR: f64 = 6.5;
pub const PLATE_STARTS: usize = 3;
pub const PLATE_FIT_STEPS: usize = 3;
pub const PLATE_MIN_FITTED: usize = 16;
pub const PLATE_MAX_COVER: f64 = 0.97;
pub const PLATE_SPAN: f64 = 0.6;
pub const PLATE_BAND_FILL: f64 = 0.72;
pub const PLATE_FILL: f64 = 0.7;
pub const PLATE_SOLID: f64 = 0.95;
pub const PLATE_BAND: i32 = 3;
pub const PLATE_MARK: f64 = 0.03;

pub const BLEED_OVER: f64 = 0.5;
pub const BLEED_RATIO: f64 = 1.16;
pub const BLEED_MARGIN: f64 = 1.0;
pub const BLEED_ID: &str = color::BLEED_ID;

pub const SMALL_ALIKE_SLACK: i32 = 3;
pub const SMALL_ALIKE_TONE: f64 = 0.08;

/// A guessed glyph is judged as drawn at [`LEGIBLE_DOCK`] pixels.
pub const LEGIBLE_DOCK: f64 = 48.0;
pub const LEGIBLE_MIN_GRID: usize = 8;
pub const LEGIBLE_SOLID: f64 = 0.8;
pub const LEGIBLE_MIN_SIDE: i32 = 12;
pub const LEGIBLE_MAX_BLUR: f64 = 0.72;
pub const LEGIBLE_BLOB_FILL: f64 = 0.6;
pub const LEGIBLE_MIN_HOLES: f64 = 0.05;

pub const OPTICAL_SCALE: [f64; 2] = [0.5, 2.0];
pub const PLATE_OUTER: [f64; 2] = [0.16, 0.32];
pub const PLATE_BAND_SHARE: [f64; 2] = [0.55, 0.6];
pub const PLATE_ART_COVER: [f64; 2] = [0.3, 0.15];
pub const PLATE_SQUARE_BAND: [f64; 2] = [0.8, 0.95];
pub const PLATE_ROUND_BAND: [f64; 2] = [0.8, 0.93];
pub const MARK_NEAR: [f64; 2] = [6.0, 2.0];
pub const FIT_STYLES: [&str; 2] = ["color", "tinted"];

/// A 2D coordinate in canvas units.
pub type Point = [f64; 2];

/// Go's `min`/`math.Min` for floats: NaN in either argument gives NaN.
pub(crate) fn min_f(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// Go's `max`/`math.Max` for floats: NaN in either argument gives NaN.
pub(crate) fn max_f(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// The inclusive column span and active cell count of a single grid row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub first: i32,
    pub last: i32,
    pub count: i32,
}

/// The JSON-ready representation of a detected backing [`Plate`](super::plate::Plate).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlateData {
    pub box_: [f64; 4],
    pub cover: f64,
    pub color: String,
    pub runs: String,
    pub marks: String,
    pub cells: String,
}

/// The JSON-ready representation of [`Ink`](super::ink::Ink) measurements, for caching.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InkData {
    pub box_: [f64; 4],
    pub cover: f64,
    pub center: Point,
    pub runs: String,
    pub reliable: Option<bool>,
    pub plate: Option<PlateData>,
}

fn number_json(value: f64) -> serde_json::Value {
    serde_json::Number::from_f64(value).map_or(serde_json::Value::Null, serde_json::Value::Number)
}

fn numbers_json<const N: usize>(values: &[f64; N]) -> serde_json::Value {
    serde_json::Value::Array(values.iter().map(|&value| number_json(value)).collect())
}

fn read_numbers<const N: usize>(value: &serde_json::Value) -> Option<[f64; N]> {
    let items = value.as_array()?;
    let mut out = [0.0; N];
    for (slot, item) in out.iter_mut().zip(items) {
        if item.is_null() {
            continue;
        }
        *slot = item.as_f64()?;
    }
    Some(out)
}

impl PlateData {
    /// This plate as a JSON object with the original field names.
    pub fn to_json(&self) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        map.insert("box".to_string(), numbers_json(&self.box_));
        map.insert("cover".to_string(), number_json(self.cover));
        map.insert("color".to_string(), serde_json::Value::String(self.color.clone()));
        map.insert("runs".to_string(), serde_json::Value::String(self.runs.clone()));
        map.insert("marks".to_string(), serde_json::Value::String(self.marks.clone()));
        map.insert("cells".to_string(), serde_json::Value::String(self.cells.clone()));
        serde_json::Value::Object(map)
    }

    /// Reads a plate from JSON, with Go's zero-value rules for absent or null fields.
    pub fn from_json(value: &serde_json::Value) -> Result<Self> {
        let obj = value.as_object().ok_or_else(|| DuxError::build("plate: expected a JSON object"))?;
        let mut data = Self::default();
        if let Some(v) = obj.get("box")
            && !v.is_null()
        {
            data.box_ = read_numbers(v).ok_or_else(|| DuxError::build("plate: invalid box"))?;
        }
        if let Some(v) = obj.get("cover")
            && !v.is_null()
        {
            data.cover = v.as_f64().ok_or_else(|| DuxError::build("plate: invalid cover"))?;
        }
        if let Some(v) = obj.get("color")
            && !v.is_null()
        {
            data.color = v.as_str().ok_or_else(|| DuxError::build("plate: invalid color"))?.to_string();
        }
        if let Some(v) = obj.get("runs")
            && !v.is_null()
        {
            data.runs = v.as_str().ok_or_else(|| DuxError::build("plate: invalid runs"))?.to_string();
        }
        if let Some(v) = obj.get("marks")
            && !v.is_null()
        {
            data.marks = v.as_str().ok_or_else(|| DuxError::build("plate: invalid marks"))?.to_string();
        }
        if let Some(v) = obj.get("cells")
            && !v.is_null()
        {
            data.cells = v.as_str().ok_or_else(|| DuxError::build("plate: invalid cells"))?.to_string();
        }
        Ok(data)
    }
}

impl InkData {
    /// This measurement as a JSON object with the original field names and
    /// `omitempty` behaviour.
    pub fn to_json(&self) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        map.insert("box".to_string(), numbers_json(&self.box_));
        map.insert("cover".to_string(), number_json(self.cover));
        map.insert("center".to_string(), numbers_json(&self.center));
        map.insert("runs".to_string(), serde_json::Value::String(self.runs.clone()));
        if let Some(reliable) = self.reliable {
            map.insert("reliable".to_string(), serde_json::Value::Bool(reliable));
        }
        if let Some(plate) = &self.plate {
            map.insert("plate".to_string(), plate.to_json());
        }
        serde_json::Value::Object(map)
    }

    /// Reads measurements from JSON, with Go's zero-value rules for absent or
    /// null fields.
    pub fn from_json(value: &serde_json::Value) -> Result<Self> {
        let obj = value.as_object().ok_or_else(|| DuxError::build("ink: expected a JSON object"))?;
        let mut data = Self::default();
        if let Some(v) = obj.get("box")
            && !v.is_null()
        {
            data.box_ = read_numbers(v).ok_or_else(|| DuxError::build("ink: invalid box"))?;
        }
        if let Some(v) = obj.get("center")
            && !v.is_null()
        {
            data.center = read_numbers(v).ok_or_else(|| DuxError::build("ink: invalid center"))?;
        }
        if let Some(v) = obj.get("cover")
            && !v.is_null()
        {
            data.cover = v.as_f64().ok_or_else(|| DuxError::build("ink: invalid cover"))?;
        }
        if let Some(v) = obj.get("runs")
            && !v.is_null()
        {
            data.runs = v.as_str().ok_or_else(|| DuxError::build("ink: invalid runs"))?.to_string();
        }
        if let Some(v) = obj.get("reliable") {
            data.reliable = match v {
                serde_json::Value::Null => None,
                serde_json::Value::Bool(flag) => Some(*flag),
                _ => return Err(DuxError::build("ink: invalid reliable")),
            };
        }
        if let Some(v) = obj.get("plate") {
            data.plate = match v {
                serde_json::Value::Null => None,
                _ => Some(PlateData::from_json(v)?),
            };
        }
        Ok(data)
    }

    /// This measurement as compact JSON text.
    pub fn to_json_string(&self) -> String {
        self.to_json().to_string()
    }

    /// Reads measurements from JSON text.
    pub fn from_json_str(text: &str) -> Result<Self> {
        let value = serde_json::from_str(text).map_err(|e| DuxError::build(format!("ink: {e}")))?;
        Self::from_json(&value)
    }
}
