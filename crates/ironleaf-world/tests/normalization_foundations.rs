//! Public boundary between the supplied record plan and scalar deviation.
use ironleaf_world::{amplitude_plan::AmplitudePlan, normal_deviation::DeviationEstimate};

#[test]
fn sparse_supplied_plan_feeds_ordered_deviation_without_losing_source_slots() -> Result<(), String>
{
    let modifiers = [1.0, 0.0, 8.0, 24.0];
    let plan = AmplitudePlan::from_unadjusted(1.0, 1.0, -3, 4, &modifiers)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(plan.original_count(), 4);
    assert_eq!(plan.record_count(), 3);
    let records = [
        plan.record(0).ok_or("missing first retained record")?,
        plan.record(1).ok_or("missing second retained record")?,
        plan.record(2).ok_or("missing third retained record")?,
    ];
    assert_eq!(records.map(|record| record.source_index()), [0, 2, 3]);
    assert_eq!(records.map(|record| record.octave_index()), [-3, -1, 0]);
    assert_eq!(
        records.map(|record| record.coefficients().0),
        [1.0, 4.0, 8.0]
    );
    let amplitudes = records.map(|record| record.coefficients().1);
    assert_eq!(amplitudes, [1.0, 2.0, 3.0]);
    let estimate =
        DeviationEstimate::from_amplitudes(&amplitudes).map_err(|error| format!("{error:?}"))?;
    assert_eq!(estimate.amplitude_count(), 3);
    // Independent exact-rational synthetic receipt eed755e9, vector[1,2,3].
    // These expected bits are not recomputed with the implementation formula.
    assert_eq!(
        estimate.squared_layer_sum().to_bits(),
        0x3ff0_5b57_50de_c95d
    );
    assert_eq!(estimate.deviation().to_bits(), 0x3ff0_2d6b_318c_f493);
    assert_eq!(modifiers, [1.0, 0.0, 8.0, 24.0]);
    Ok(())
}
