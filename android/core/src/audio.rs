use std::collections::HashMap;

use serde_json::json;

pub const MAX_DISTANCE: f32 = 50.0;
pub const REFRENCE_DISTANCE: f32 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrowserAudioSettings {
    pub max_distance: f32,
    pub reference_distance: f32,
}

impl Default for BrowserAudioSettings {
    fn default() -> Self {
        BrowserAudioSettings {
            max_distance: MAX_DISTANCE,
            reference_distance: REFRENCE_DISTANCE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Listener {
    pub position: [f32; 3],
    pub front: [f32; 3],
    pub up: [f32; 3],
    pub velocity: [f32; 3],
}

pub struct ObjectSource {
    pub object_id: i32,
    pub position: Option<[f32; 3]>,
}

pub struct Audio {
    listener: Option<Listener>,
    gain: f32,
    paused: bool,
    sent_master: Option<(u32, bool)>,
    sent_spatial: HashMap<u32, String>,
}

impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}

impl Audio {
    pub fn new() -> Audio {
        Audio {
            listener: None,
            gain: 1.0,
            paused: false,
            sent_master: None,
            sent_spatial: HashMap::new(),
        }
    }

    pub fn set_listener(&mut self, listener: Listener) {
        self.listener = Some(listener);
    }

    pub fn listener(&self) -> Option<Listener> {
        self.listener
    }

    pub fn set_gain(&mut self, gain: f32) {
        self.gain = if gain.is_finite() { gain.max(0.0) } else { 1.0 };
        self.flush_master();
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.flush_master();
    }

    fn flush_master(&mut self) {
        let state = (self.gain.to_bits(), self.paused);

        if self.sent_master != Some(state) && crate::java::set_master_audio(self.gain, self.paused) {
            self.sent_master = Some(state);
        }
    }

    pub fn reset(&mut self) {
        self.sent_master = None;
        self.sent_spatial.clear();
        self.flush_master();
    }

    pub fn remove_browser(&mut self, browser: u32) {
        self.sent_spatial.remove(&browser);
    }

    pub fn update_browser(
        &mut self, browser: u32, settings: BrowserAudioSettings, sources: &[ObjectSource],
    ) {
        if sources.is_empty() {
            self.send_spatial(browser, "{\"o\":[]}".to_owned());
            return;
        }

        let Some(listener) = self.listener else {
            return;
        };

        let objects: Vec<_> = sources
            .iter()
            .map(|source| match source.position {
                Some(position) => {
                    let distance = crate::utils::distance(&listener.position, &position);
                    let in_range = distance <= settings.max_distance;
                    let gain = if in_range {
                        distance_gain(distance, settings)
                    } else {
                        0.0
                    };

                    json!([
                        source.object_id,
                        position[0],
                        position[1],
                        position[2],
                        u8::from(in_range),
                        gain
                    ])
                }

                None => json!([source.object_id, 0.0, 0.0, 0.0, 0, 0.0]),
            })
            .collect();

        let payload = json!({
            "l": [
                listener.position[0], listener.position[1], listener.position[2],
                listener.front[0], listener.front[1], listener.front[2],
                listener.up[0], listener.up[1], listener.up[2],
            ],
            "r": settings.reference_distance.max(0.0),
            "m": settings.max_distance.max(settings.reference_distance.max(0.0) + f32::EPSILON),
            "o": objects,
        })
        .to_string();

        self.send_spatial(browser, payload);
    }

    fn send_spatial(&mut self, browser: u32, payload: String) {
        if self.sent_spatial.get(&browser) == Some(&payload) {
            return;
        }

        if crate::java::set_spatial_audio(browser, &payload) {
            self.sent_spatial.insert(browser, payload);
        }
    }
}

pub fn distance_gain(distance: f32, settings: BrowserAudioSettings) -> f32 {
    let reference = settings.reference_distance.max(0.0);
    let maximum = settings.max_distance.max(reference + f32::EPSILON);

    if distance <= reference {
        1.0
    } else if distance >= maximum {
        0.0
    } else {
        (maximum - distance) / (maximum - reference)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attenuation_respects_reference_and_max_distance() {
        let settings = BrowserAudioSettings {
            reference_distance: 10.0,
            max_distance: 30.0,
        };

        assert_eq!(distance_gain(5.0, settings), 1.0);
        assert_eq!(distance_gain(30.0, settings), 0.0);
        assert!((distance_gain(20.0, settings) - 0.5).abs() < 1e-6);
    }
}
