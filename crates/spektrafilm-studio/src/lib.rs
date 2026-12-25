//! Shared Spektrafilm Studio engine: recipes, portable user store, ICC-aware I/O, and 3-mode rendering.

pub mod engine;
pub mod inspect;
pub mod io;
pub mod lut_bake;
pub mod mode3;
pub mod recipe;
pub mod store;

pub use engine::{RenderResult, RenderSummary, StudioEngine};
pub use inspect::{ImageInspection, inspect_image};
pub use io::{
    LoadedImage, SourceMetadata, encode_linear_rec2020_to_space, is_raw_extension, load_image,
    save_image,
};
pub use recipe::{
    ExportBackend, ExportFormat, ExportParams, LutPlacement, LutStageParams, PreConditioningParams,
    RECIPE_SCHEMA_VERSION, StudioRecipe, WorkingColorSpace, WorkflowMode,
};
pub use store::{LutEntry, PresetSummary, UserStore};
