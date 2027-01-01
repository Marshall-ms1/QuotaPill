use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::models::{HistorySample, ProviderSnapshot};
use crate::providers::credentials::write_private;

const MAX_AGE_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const MAX_SAMPLES_PER_METER: usize = 2500;
const MIN_SAMPLE_GAP_MS: i64 = 60 * 1000;

pub struct HistoryStore {
    path: PathBuf,
    data: HashMap<String, Vec<HistorySample>>,
    dirty: bool,
}

impl HistoryStore {
    pub fn load(path: PathBuf) -> Self {
        let data = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<HashMap<String, Vec<HistorySample>>>(&text).ok())
            .unwrap_or_default();
        Self {
            path,
            data,
            dirty: false,
        }
    }

    pub fn data(&self) -> &HashMap<String, Vec<HistorySample>> {
        &self.data
    }

    /// Drops samples for a removed provider/account (keys are `id:meter`).
    pub fn remove_provider(&mut self, provider_id: &str) {
        let prefix = format!("{provider_id}:");
        let before = self.data.len();
        self.data.retain(|key, _| !key.starts_with(&prefix));
        if self.data.len() != before {
            self.dirty = true;
        }
        self.save();
    }

    pub fn record(&mut self, providers: &[ProviderSnapshot], now_ms: i64) {
        for provider in providers.iter().filter(|provider| provider.is_ok()) {
            for meter in &provider.meters {
                let value = if meter.kind == "balance" {
                    meter.balance
                } else {
                    meter.used_percent
                };
                let Some(value) = value.filter(|value| value.is_finite()) else {
                    continue;
                };
                let key = format!("{}:{}", provider.id, meter.id);
                let samples = self.data.entry(key).or_default();
                if let Some(last) = samples.last() {
                    if now_ms - last.t < MIN_SAMPLE_GAP_MS {
                        continue;
                    }
                }
                samples.push(HistorySample {
                    t: now_ms,
                    v: value,
                });
                let cutoff = now_ms - MAX_AGE_MS;
                samples.retain(|sample| sample.t >= cutoff);
                if samples.len() > MAX_SAMPLES_PER_METER {
                    let remove = samples.len() - MAX_SAMPLES_PER_METER;
                    samples.drain(0..remove);
                }
                self.dirty = true;
            }
        }
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        if let Ok(text) = serde_json::to_string(&self.data) {
            if write_private(&self.path, &text).is_ok() {
                self.dirty = false;
            }
        }
    }
}
