//! `hoard_proc.bin` (HPRC v1): an i8 text layer over hashed name tokens feeding a
//! small tree ensemble, calibrated to a game probability with two cut-offs. Same
//! 12-byte node layout as the saves model.

use crate::ai_triage::model::{FlatEnsemble, FlatNode};

use super::features::{
    classify_path_zone, extract_tabular_features, extract_text_features, is_installer_basename,
    is_interpreter_basename, ProcessInput, PROC_HASH_BUCKETS, PROC_SCHEMA_VERSION,
    TABULAR_FEATURE_COUNT, ZONE_OS_SYSTEM, ZONE_STEAM_TOOL, ZONE_WINE_BUILTIN,
};

const MAGIC: &[u8; 4] = b"HPRC";
const FORMAT_VERSION: u32 = 1;
/// `<4sIIIHH I ffffff II>`: magic, format, schema, build, feature count, reserved,
/// buckets, six floats, tree and node counts.
const HEADER_LEN: usize = 4 + 4 * 3 + 2 * 2 + 4 + 4 * 6 + 4 * 2;
const NODE_LEN: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Game,
    NonGame,
    Uncertain,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Game => "GAME",
            Verdict::NonGame => "NON_GAME",
            Verdict::Uncertain => "UNCERTAIN",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcDecision {
    pub verdict: Verdict,
    pub p_text: f64,
    pub p_game: f64,
    pub guard: Option<&'static str>,
}

#[derive(Debug, Clone)]
pub struct ProcModel {
    pub schema_version: u32,
    pub build_id: u32,
    text_weights: Vec<i8>,
    text_scale: f32,
    text_bias: f32,
    platt_a: f32,
    platt_b: f32,
    pub tau_non_game: f32,
    pub tau_game: f32,
    ensemble: FlatEnsemble,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn sigmoid(x: f64) -> f64 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let z = x.exp();
        z / (1.0 + z)
    }
}

impl ProcModel {
    pub fn from_bytes(raw: &[u8]) -> Result<Self, String> {
        if raw.len() < HEADER_LEN {
            return Err("hoard_proc.bin is shorter than its header".into());
        }
        if &raw[0..4] != MAGIC {
            return Err("invalid hoard_proc.bin magic header".into());
        }
        let format = u32_at(raw, 4);
        let schema_version = u32_at(raw, 8);
        let build_id = u32_at(raw, 12);
        let feature_count = u16_at(raw, 16) as usize;
        let buckets = u32_at(raw, 20) as usize;
        if format != FORMAT_VERSION {
            return Err(format!("unsupported hoard_proc.bin format {format}"));
        }
        if schema_version != PROC_SCHEMA_VERSION {
            return Err(format!(
                "incompatible process schema {schema_version} (binary supports {PROC_SCHEMA_VERSION})"
            ));
        }
        if feature_count != TABULAR_FEATURE_COUNT || buckets != PROC_HASH_BUCKETS {
            return Err("feature or hash bucket count mismatch".into());
        }
        let text_scale = f32_at(raw, 24);
        let text_bias = f32_at(raw, 28);
        let platt_a = f32_at(raw, 32);
        let platt_b = f32_at(raw, 36);
        let tau_non_game = f32_at(raw, 40);
        let tau_game = f32_at(raw, 44);
        let num_trees = u32_at(raw, 48) as usize;
        let num_nodes = u32_at(raw, 52) as usize;

        let mut off = HEADER_LEN;
        let need = off + buckets + num_trees * 4 + num_nodes * NODE_LEN;
        if raw.len() < need {
            return Err("hoard_proc.bin is truncated".into());
        }
        let text_weights: Vec<i8> = raw[off..off + buckets].iter().map(|&b| b as i8).collect();
        off += buckets;
        let mut tree_offsets = Vec::with_capacity(num_trees);
        for _ in 0..num_trees {
            tree_offsets.push(u32_at(raw, off));
            off += 4;
        }
        let mut nodes = Vec::with_capacity(num_nodes);
        for _ in 0..num_nodes {
            nodes.push(FlatNode {
                feature: raw[off],
                flags: raw[off + 1],
                left: u16_at(raw, off + 2),
                right: u16_at(raw, off + 4),
                _pad: 0,
                value: f32_at(raw, off + 8),
            });
            off += NODE_LEN;
        }
        // Every walk must stay inside its tree and name a real feature.
        for (t, &base) in tree_offsets.iter().enumerate() {
            let base = base as usize;
            let end = tree_offsets
                .get(t + 1)
                .map(|&n| n as usize)
                .unwrap_or(nodes.len());
            if base >= end || end > nodes.len() {
                return Err(format!("tree {t} has bad bounds"));
            }
            for n in &nodes[base..end] {
                if n.feature == 255 {
                    continue;
                }
                if n.feature as usize >= TABULAR_FEATURE_COUNT
                    || base + n.left as usize >= end
                    || base + n.right as usize >= end
                {
                    return Err(format!("tree {t} points outside itself"));
                }
            }
        }
        Ok(Self {
            schema_version,
            build_id,
            text_weights,
            text_scale,
            text_bias,
            platt_a,
            platt_b,
            tau_non_game,
            tau_game,
            ensemble: FlatEnsemble {
                tree_offsets,
                nodes,
            },
        })
    }

    /// The trees on f64 features, comparing against the f32 threshold widened, as
    /// the Python reference does.
    fn trees(&self, features: &[f64; TABULAR_FEATURE_COUNT]) -> f64 {
        let nodes = &self.ensemble.nodes;
        let mut acc = 0.0f64;
        for &base in &self.ensemble.tree_offsets {
            let base = base as usize;
            let mut idx = 0usize;
            loop {
                let n = &nodes[base + idx];
                if n.feature == 255 {
                    acc += n.value as f64;
                    break;
                }
                let x = features[n.feature as usize];
                idx = if x.is_nan() {
                    if n.flags & 1 != 0 {
                        n.left as usize
                    } else {
                        n.right as usize
                    }
                } else if x <= n.value as f64 {
                    n.left as usize
                } else {
                    n.right as usize
                };
            }
        }
        acc
    }

    pub fn predict(&self, inp: &ProcessInput) -> (f64, f64) {
        let sparse = extract_text_features(inp);
        let mut dot = 0.0f64;
        for (idx, val) in sparse {
            if let Some(&w) = self.text_weights.get(idx) {
                dot += val * ((w as f32) * self.text_scale) as f64;
            }
        }
        let p_text = sigmoid(dot + self.text_bias as f64);
        let tab = extract_tabular_features(inp, p_text);
        let raw = self.trees(&tab);
        let p_game = sigmoid(self.platt_a as f64 * raw + self.platt_b as f64);
        (p_text, p_game)
    }

    pub fn classify(&self, inp: &ProcessInput) -> ProcDecision {
        let (p_text, p_game) = self.predict(inp);
        let decide = |verdict, guard| ProcDecision {
            verdict,
            p_text,
            p_game,
            guard,
        };
        if inp.is_thread {
            return decide(Verdict::NonGame, Some("kernel_or_user_thread"));
        }
        let Some(exe) = inp.exe_path.as_deref().filter(|p| !p.is_empty()) else {
            return decide(Verdict::NonGame, Some("missing_exe_path"));
        };
        let (zone, _) = classify_path_zone(Some(exe));
        if zone == ZONE_WINE_BUILTIN {
            return decide(Verdict::NonGame, Some("wine_builtin"));
        }
        if zone == ZONE_STEAM_TOOL {
            return decide(Verdict::NonGame, Some("steam_runtime_tool"));
        }
        let norm = exe.replace('\\', "/");
        let base = norm.rsplit('/').next().unwrap_or("");
        if is_installer_basename(base) || is_installer_basename(&inp.proc_name) {
            return decide(Verdict::NonGame, Some("installer_or_uninstaller"));
        }
        if zone == ZONE_OS_SYSTEM {
            // A busy system interpreter may be a script or Java game: never a
            // verdict of its own, the save-side signals settle it.
            if is_interpreter_basename(base) && inp.cpu_pct >= 5.0 {
                return ProcDecision {
                    verdict: Verdict::Uncertain,
                    p_text,
                    p_game: p_game.min(0.45),
                    guard: Some("system_interpreter_wait_save"),
                };
            }
            return decide(Verdict::NonGame, Some("os_system_binary"));
        }
        if p_game >= self.tau_game as f64 {
            return decide(Verdict::Game, None);
        }
        if p_game <= self.tau_non_game as f64 {
            return decide(Verdict::NonGame, None);
        }
        decide(Verdict::Uncertain, None)
    }
}
