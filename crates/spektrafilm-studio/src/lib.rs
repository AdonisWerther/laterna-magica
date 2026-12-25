//! Shared Spektrafilm Studio engine: recipes, portable user store, ICC-aware I/O, and 3-mode rendering.

pub mod recipe;
pub mod store;

pub use recipe::{
    ExportBackend, ExportFormat, ExportParams, LutPlacement, LutStageParams, PreConditioningParams,
    RECIPE_SCHEMA_VERSION, StudioRecipe, WorkingColorSpace, WorkflowMode,
};
pub use store::{LutEntry, PresetSummary, UserStore};
