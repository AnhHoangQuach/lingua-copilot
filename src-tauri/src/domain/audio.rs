//! Audio sources the user can pick, and the PCM format shared by capture and STT.

use serde::Serialize;

/// 16 kHz mono signed 16-bit little-endian PCM.
pub const SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Debug, Serialize)]
pub struct SourceOption {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SourceList {
    pub them: Vec<SourceOption>,
    pub mic: Vec<SourceOption>,
    pub platform: &'static str,
}
