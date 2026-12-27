//! Offline Hybrid Analog Reference Look Match engine:
//! OKLab color science, blind single-image analysis, cached ProfileColorBank,
//! two-stage inverse Spektrafilm matching, and motif-safe pointwise `ReferenceGradeParams`.

pub mod grade;
pub mod oklab;

pub use grade::{apply_reference_grade, eval_reference_grade_pixel};
