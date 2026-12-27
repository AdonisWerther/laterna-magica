//! Offline Hybrid Analog Reference Look Match engine:
//! OKLab color science, blind single-image analysis, cached ProfileColorBank,
//! two-stage inverse Spektrafilm matching, and motif-safe pointwise `ReferenceGradeParams`.

pub mod analyze;
pub mod grade;
pub mod oklab;

pub use analyze::{
    ColorSignature, GrainSignature, HalationSignature, ReferenceSignature, SharpnessSignature,
    analyze_color_signature, analyze_reference_image, measure_sharpness_score,
};
pub use grade::{apply_reference_grade, eval_reference_grade_pixel};
