mod align;
mod canvas;
mod correlate;
mod features;
mod frame;
mod mask;
mod output;
mod refine;
mod sample;
mod seam;

pub use align::{Alignment, Placement, align};
pub use canvas::{Canvas, Mode};
pub use frame::{Frame, StitchError};
pub use output::Region;
