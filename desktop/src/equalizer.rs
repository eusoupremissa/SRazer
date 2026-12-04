use serde_json::Value;

pub const PRESETS: [(&str, [i32; 10]); 5] = [
    ("Plano", [0; 10]),
    ("Jogo", [0, 0, -2, -2, -1, 1, 3, 4, 2, 0]),
    ("Filme", [4, 3, 2, 0, -1, 0, 2, 3, 2, 1]),
    ("Música", [3, 2, 0, -1, -2, 0, 1, 2, 3, 2]),
    ("Voz", [-4, -3, -2, 0, 1, 3, 4, 2, 0, -1]),
];

/// Uses verified Kraken Ultimate slider values only for that model's playback.
pub fn presets(kraken: bool, microphone: bool) -> [(&'static str, [i32; 10]); 5] {
    let mut presets = PRESETS;
    if kraken && !microphone {
        // StandardGame/Movie/Music.xml from the hash-verified Synapse package; see RESEARCH.md.
        presets[1].1 = [3, 4, 5, 0, 0, 0, 4, 3, 4, 2];
        presets[2].1 = [3, 3, 3, 1, 4, 3, 3, 1, 3, 3];
        presets[3].1 = [4, 4, 4, 0, 0, 1, 2, 3, 4, 0];
    }
    presets
}

#[derive(Default)]
pub struct Equalizer {
    curves: [[i32; 10]; 2],
    initialized: [bool; 2],
}

impl Equalizer {
    /// Returns one independent editing buffer for playback or microphone.
    pub fn curve(&self, microphone: bool) -> [i32; 10] { self.curves[usize::from(microphone)] }

    /// Keeps edits local until explicitly applied and prevents polling from erasing a draft.
    pub fn edit(&mut self, microphone: bool, curve: [i32; 10]) {
        self.curves[usize::from(microphone)] = curve.map(|gain| gain.clamp(-12, 12));
        self.initialized[usize::from(microphone)] = true;
    }

    /// Restores valid daemon curves once, preserving unsent edits and older daemon compatibility.
    pub fn restore(&mut self, status: &Value) {
        for (index, key) in ["playbackCurve", "microphoneCurve"].into_iter().enumerate() {
            if self.initialized[index] { continue; }
            let Some(values) = status[key].as_array().filter(|values| values.len() == 10) else { continue; };
            let gains: Option<Vec<i32>> = values.iter().map(|value| value.as_i64()
                .filter(|value| (-12..=12).contains(value)).map(|value| value as i32)).collect();
            if let Some(gains) = gains {
                self.curves[index].copy_from_slice(&gains);
                self.initialized[index] = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Tab switching must not copy a playback boost into the microphone.
    #[test]
    fn independent_curves_survive_polling() {
        let mut eq = Equalizer::default();
        eq.restore(&json!({"playbackCurve": [1, 1, 1, 1, 1, 1, 1, 1, 1, 1], "microphoneCurve": [-2, -2, -2, -2, -2, -2, -2, -2, -2, -2]}));
        assert_eq!(eq.curve(false), [1; 10]);
        assert_eq!(eq.curve(true), [-2; 10]);
        eq.edit(false, [6; 10]);
        eq.restore(&json!({"playbackCurve": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "microphoneCurve": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]}));
        assert_eq!(eq.curve(false), [6; 10]);
        assert_eq!(eq.curve(true), [-2; 10]);
        eq.edit(true, [-4; 10]);
        assert_eq!(eq.curve(false), [6; 10]);
        assert_eq!(eq.curve(true), [-4; 10]);
    }

    /// Ignores invalid snapshots and does not erase edits made before the first response.
    #[test]
    fn validates_snapshot_and_preserves_early_edits() {
        let mut eq = Equalizer::default();
        eq.restore(&json!({"playbackCurve": [13, 13, 13, 13, 13, 13, 13, 13, 13, 13], "microphoneCurve": [1, 2]}));
        assert_eq!(eq.curve(false), [0; 10]);
        eq.edit(true, [30; 10]);
        eq.restore(&json!({"playbackCurve": [-3, -3, -3, -3, -3, -3, -3, -3, -3, -3], "microphoneCurve": [-2, -2, -2, -2, -2, -2, -2, -2, -2, -2]}));
        assert_eq!(eq.curve(false), [-3; 10]);
        assert_eq!(eq.curve(true), [12; 10]);
    }

    /// Kraken tuning must not leak to other headsets or the microphone signal path.
    #[test]
    fn model_presets_are_scoped_to_playback() {
        assert_eq!(presets(true, false)[1].1, [3, 4, 5, 0, 0, 0, 4, 3, 4, 2]);
        assert_eq!(presets(true, false)[2].1, [3, 3, 3, 1, 4, 3, 3, 1, 3, 3]);
        assert_eq!(presets(true, false)[3].1, [4, 4, 4, 0, 0, 1, 2, 3, 4, 0]);
        assert_eq!(presets(false, false), PRESETS);
        assert_eq!(presets(true, true), PRESETS);
    }
}
