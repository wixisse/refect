//! The processing chain snapshot that can be stored inside a preset.

use crate::bass::Bass;
use crate::dynamics::Dynamics;
use crate::output::Output;
use crate::spatial::Spatial;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessingChain {
    pub spatial: Spatial,
    pub dynamics: Dynamics,
    pub bass: Bass,
    pub output: Output,
}

impl Default for ProcessingChain {
    fn default() -> Self {
        ProcessingChain { spatial: Spatial::default(), dynamics: Dynamics::default(), bass: Bass::default(), output: Output::default() }
    }
}

impl ProcessingChain {
    pub fn sanitize(&mut self) {
        self.spatial.sanitize();
        self.dynamics.sanitize();
        self.bass.sanitize();
        self.output.sanitize();
    }
}
