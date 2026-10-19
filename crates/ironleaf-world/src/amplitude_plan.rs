//! Original supplied-frequency, unadjusted double amplitude-record plan.
//! This does not construct samplers or derive a normalization factor.

/// Original fixed resource cap on visited slots, including omitted modifiers.
pub const MAX_AMPLITUDE_SLOTS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmplitudePlanError {
    InvalidInitialFrequency,
    InvalidInitialAmplitude,
    OriginalCountLimit,
    ModifierLength,
    OctaveIndexOverflow,
    InvalidModifier { source_index: usize },
    NonFiniteModifiedAmplitude { source_index: usize },
    NonFiniteFrequencyAdvance { source_index: usize },
}

/// Metadata only; the original slot is distinct from the retained position.
#[derive(Debug, Clone, Copy)]
pub struct AmplitudeRecord {
    source_index: usize,
    octave_index: i32,
    frequency: f64,
    amplitude: f64,
}

impl AmplitudeRecord {
    pub fn source_index(&self) -> usize {
        self.source_index
    }

    pub fn octave_index(&self) -> i32 {
        self.octave_index
    }

    pub fn coefficients(&self) -> (f64, f64) {
        (self.frequency, self.amplitude)
    }
}

/// Fixed storage; construction publishes only a completed immutable plan.
#[derive(Debug, Clone)]
pub struct AmplitudePlan {
    records: [Option<AmplitudeRecord>; MAX_AMPLITUDE_SLOTS],
    original_count: usize,
    retained_count: usize,
}

impl AmplitudePlan {
    /// Initial frequency is supplied independently of base_index. No power,
    /// initial amplitude adjustment, sampler or factor recipe is inferred.
    pub fn from_unadjusted(
        initial_frequency: f64,
        initial_amplitude: f64,
        base_index: i32,
        original_count: usize,
        modifiers: &[f64],
    ) -> Result<Self, AmplitudePlanError> {
        if !initial_frequency.is_finite() {
            return Err(AmplitudePlanError::InvalidInitialFrequency);
        }
        if !initial_amplitude.is_finite() {
            return Err(AmplitudePlanError::InvalidInitialAmplitude);
        }
        if original_count > MAX_AMPLITUDE_SLOTS {
            return Err(AmplitudePlanError::OriginalCountLimit);
        }
        if !modifiers.is_empty() && modifiers.len() != original_count {
            return Err(AmplitudePlanError::ModifierLength);
        }
        if original_count > 0
            && base_index
                .checked_add((original_count - 1) as i32)
                .is_none()
        {
            return Err(AmplitudePlanError::OctaveIndexOverflow);
        }

        let mut records = [None; MAX_AMPLITUDE_SLOTS];
        let mut retained_count = 0;
        let mut frequency = initial_frequency;
        let mut amplitude = initial_amplitude;
        for source_index in 0..original_count {
            let modifier = if modifiers.is_empty() {
                1.0
            } else {
                modifiers[source_index]
            };
            if !modifier.is_finite() {
                return Err(AmplitudePlanError::InvalidModifier { source_index });
            }
            if modifier != 0.0 {
                let modified_amplitude = amplitude * modifier;
                if !modified_amplitude.is_finite() {
                    return Err(AmplitudePlanError::NonFiniteModifiedAmplitude { source_index });
                }
                // The count cap and checked last index prove this addition fits.
                records[retained_count] = Some(AmplitudeRecord {
                    source_index,
                    octave_index: base_index + source_index as i32,
                    frequency,
                    amplitude: modified_amplitude,
                });
                retained_count += 1;
            }

            let next_frequency = frequency * 2.0;
            let next_amplitude = amplitude * 0.5;
            // A final unused overflow does not invalidate completed records.
            // A subsequent original slot requires a finite current frequency,
            // including when its modifier would omit the record.
            if source_index + 1 < original_count && !next_frequency.is_finite() {
                return Err(AmplitudePlanError::NonFiniteFrequencyAdvance { source_index });
            }
            frequency = next_frequency;
            amplitude = next_amplitude;
        }
        Ok(Self {
            records,
            original_count,
            retained_count,
        })
    }

    pub fn original_count(&self) -> usize {
        self.original_count
    }

    pub fn record_count(&self) -> usize {
        self.retained_count
    }

    pub fn record(&self, retained_index: usize) -> Option<AmplitudeRecord> {
        if retained_index >= self.retained_count {
            return None;
        }
        self.records[retained_index]
    }
}
