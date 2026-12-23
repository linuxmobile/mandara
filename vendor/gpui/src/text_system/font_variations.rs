// Mandara patch: variable-font axes (see MANDARA-PATCHES.md).

use std::borrow::Cow;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};

use schemars::{JsonSchema, json_schema};

/// The variable-font axis settings text is drawn at, as `(axis tag, value)`
/// pairs: `wdth`, `opsz`, `GRAD`, `ROND`, `slnt`… Weight and style keep
/// their own properties.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FontVariations(pub Arc<Vec<(String, f32)>>);

impl Eq for FontVariations {}

impl Default for FontVariations {
    fn default() -> Self {
        static EMPTY: LazyLock<Arc<Vec<(String, f32)>>> = LazyLock::new(|| Arc::new(Vec::new()));
        Self(EMPTY.clone())
    }
}

impl std::fmt::Debug for FontVariations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("FontVariations").field(&self.0).finish()
    }
}

impl Hash for FontVariations {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for (tag, value) in self.0.iter() {
            tag.hash(state);
            value.to_bits().hash(state);
        }
    }
}

impl JsonSchema for FontVariations {
    fn schema_name() -> Cow<'static, str> {
        "FontVariations".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        json_schema!({
            "type": "object",
            "patternProperties": {
                "[0-9a-zA-Z]{4}$": {
                    "type": "number"
                }
            },
            "additionalProperties": false
        })
    }
}

impl FontVariations {
    /// The axis settings, as `(tag, value)` pairs.
    pub fn new(variations: Vec<(String, f32)>) -> Self {
        Self(Arc::new(variations))
    }

    /// Whether no axis is set.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Stable identity for caches that can't hold floats (FNV-1a over the
    /// tags and value bits; 0 for no variations).
    pub fn id(&self) -> u64 {
        if self.0.is_empty() {
            return 0;
        }
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for (tag, value) in self.0.iter() {
            for byte in tag.as_bytes().iter().chain(value.to_bits().to_le_bytes().iter()) {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        hash
    }
}
