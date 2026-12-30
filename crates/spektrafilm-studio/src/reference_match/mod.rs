//! Offline Hybrid Analog Reference Look Match engine:
//! OKLab color science, blind single-image analysis, cached ProfileColorBank,
//! two-stage inverse Spektrafilm matching, and motif-safe pointwise `ReferenceGradeParams`.

pub mod analyze;
pub mod grade;
pub mod matcher;
pub mod oklab;
pub mod profile_bank;

pub use analyze::{
    ColorSignature, GrainSignature, HalationSignature, ReferenceSignature, SharpnessSignature,
    analyze_color_signature, analyze_reference_image, measure_sharpness_score,
};
pub use grade::{apply_reference_grade, apply_reference_grade_in_place, eval_reference_grade_pixel};
pub use matcher::{
    ReferenceMatchCandidate, ReferenceMatchOptions, ReferenceMatchReport,
    ReferenceTransferControls, compose_matched_recipe, match_reference_look,
};
pub use profile_bank::{ProfileColorBank, ProfileFingerprint, build_neutral_probe_chart};
