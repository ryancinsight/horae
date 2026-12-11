//! Public affine clock-time cancellation witnesses.

use aequitas::systems::si::quantities::Time;
use eunomia::Bf16;
use horae::integration::partitioned::StaggeredTimes;
use horae::time::{Instant, StepSize};

fn test_trace() -> tracing::subscriber::DefaultGuard {
    tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_test_writer()
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::FULL)
            .finish(),
    )
}

fn expect_third_boundary(epoch: f64, step: f64, exact: f64) {
    let _trace = test_trace();
    let (zero, step) = tracing::info_span!("arrange").in_scope(|| {
        (
            Instant::new(Time::from_base(epoch)).expect("finite signed epoch"),
            StepSize::new(Time::from_base(step)).expect("positive finite duration"),
        )
    });
    let (w1, w2) = tracing::info_span!("act").in_scope(|| {
        let w0 = StaggeredTimes::new(zero, step).expect("representable initial window");
        let w1 = w0.next_window().expect("second window");
        (w1, w1.next_window().expect("third window"))
    });
    let _assert = tracing::info_span!("assert").entered();
    let actual = w2.primal_after().into_time().into_base();
    assert_eq!(w2.primal_before(), w1.primal_after());
    assert_eq!(w2.dual_before(), w1.dual_after());
    assert_eq!(
        actual.to_bits(),
        exact.to_bits(),
        "actual={actual:.17e}; exact={exact:.17e}"
    );
}

#[test]
fn near_origin_exact_f64() {
    expect_third_boundary(-3.0, 1.0_f64.next_up(), 3.0 * f64::EPSILON);
}

#[test]
fn rescued_exact_f64() {
    let scale = 2.0_f64.powi(1020);
    // Each scale is a power of two. The unscaled exact third epoch is
    // 3 * (5.5 + 2^-50) - 13 = 3.5 + 3 * 2^-50, exactly representable.
    expect_third_boundary(
        -13.0 * scale,
        5.5_f64.next_up() * scale,
        (3.5 + 3.0 * 2.0_f64.powi(-50)) * scale,
    );
}

fn expect_next_bfloat(epoch: f32, step: f32, scale: f32, want: [f32; 4]) {
    let _trace = test_trace();
    let time = |value| Time::from_base(Bf16::from_f32(value));
    let (zero, step, expected) = tracing::info_span!("arrange").in_scope(|| {
        (
            Instant::new(time(epoch)).expect("finite reduced-precision epoch"),
            StepSize::new(time(step)).expect("positive reduced-precision duration"),
            want.map(|value| time(value * scale)),
        )
    });
    let (current, next) = tracing::info_span!("act").in_scope(|| {
        let mut current = StaggeredTimes::new(zero, step).expect("representable initial window");
        for idx in 0..127 {
            current = current
                .next_window()
                .unwrap_or_else(|err| panic!("unexpected before window 127: {idx} {err:?}"));
        }
        (current, current.next_window())
    });
    let _assert = tracing::info_span!("assert").entered();
    assert_eq!(current.dual_after().into_time(), expected[0]);
    assert_eq!(current.primal_after().into_time(), expected[1]);
    let next = next.expect("exactly representable distinct half/full absolute times");
    let actual = [
        next.dual_before(),
        next.primal_before(),
        next.dual_after(),
        next.primal_after(),
    ]
    .map(Instant::into_time);
    assert_eq!(actual, expected);
}

#[test]
fn absolute_bf16_window_does_not_collapse() {
    expect_next_bfloat(-120.0, 1.0, 1.0, [7.5, 8.0, 8.5, 9.0]);
}

#[test]
fn rescued_bf16_window_does_not_collapse() {
    let scale = 2.0_f32.powi(120);
    expect_next_bfloat(-240.0 * scale, 2.0 * scale, scale, [15.0, 16.0, 17.0, 18.0]);
}

#[test]
fn reduced_clock_disambiguates_both_sides_of_an_accumulator_midpoint() {
    let _trace = test_trace();
    let (epochs, step) = tracing::info_span!("arrange").in_scope(|| {
        (
            [-2.0_f32.powi(-40), 0.0, 2.0_f32.powi(-40)].map(|value| {
                Instant::new(Time::from_base(Bf16::from_f32(value))).expect("finite epoch")
            }),
            StepSize::new(Time::from_base(Bf16::from_f32(129.0 / 128.0))).expect("positive step"),
        )
    });
    let results = tracing::info_span!("act").in_scope(|| {
        epochs.map(|epoch| {
            StaggeredTimes::new(epoch, step)
                .expect("initial window")
                .next_window()
                .expect("distinct adjacent times")
                .dual_after()
                .into_time()
                .into_base()
                .to_f32()
        })
    });
    let _assert = tracing::info_span!("assert").entered();
    // 1.5h = 387/256 is exactly between 193/128 and 194/128.
    // The lower result is odd; exact zero epoch ties toward the upper.
    assert_eq!(
        results.map(f32::to_bits),
        [193.0 / 128.0, 194.0 / 128.0, 194.0 / 128.0].map(f32::to_bits),
    );
}

fn expect_overflow_midpoint<T: eunomia::FloatElement>(step: T, tiny: f32, finite_max: T) {
    let _trace = test_trace();
    let (epochs, step) = tracing::info_span!("arrange").in_scope(|| {
        (
            [-tiny, 0.0, tiny].map(|epoch| {
                Instant::new(Time::from_base(T::from_f32(epoch))).expect("finite epoch")
            }),
            StepSize::new(Time::from_base(step)).expect("positive step"),
        )
    });
    let results = tracing::info_span!("act").in_scope(|| {
        epochs.map(|epoch| {
            let mut window = StaggeredTimes::new(epoch, step).expect("initial window");
            for _ in 0..5 {
                window = window.next_window().expect("first six windows are finite");
            }
            (window, window.next_window())
        })
    });
    let _assert = tracing::info_span!("assert").entered();
    let [(previous, inward), (_, tie), (_, outward)] = results;
    let inward = inward.expect("just below overflow rounds to max");
    assert_eq!(inward.primal_before(), previous.primal_after());
    assert_eq!(inward.dual_before(), previous.dual_after());
    assert_eq!(inward.primal_after().into_time().into_base(), finite_max);
    assert_eq!(
        tie,
        Err(horae::integration::partitioned::CompositionError::InvalidSubstep)
    );
    assert_eq!(
        outward,
        Err(horae::integration::partitioned::CompositionError::InvalidSubstep)
    );
}

#[test]
fn bfloat_overflow_midpoint_retains_inward_rounded_endpoint() {
    let scale = 2.0_f32.powi(120);
    // 7 * 36.5 == 255.5 (the overflow midpoint); max finite is 255.
    expect_overflow_midpoint(
        Bf16::from_f32(36.5 * scale),
        1.0,
        Bf16::from_f32(255.0 * scale),
    );
}

#[test]
fn half_overflow_midpoint_retains_inward_rounded_endpoint() {
    use eunomia::F16;
    // 7 * 9360 == 65520 (the overflow midpoint); max finite is 65504.
    expect_overflow_midpoint(
        F16::from_f32(9360.0),
        2.0_f32.powi(-15),
        F16::from_f32(65504.0),
    );
}

fn finite_only_case(epoch: f32, step: f32, advance: bool, expected: Option<f32>) {
    use eunomia::F8;
    use horae::integration::partitioned::CompositionError;

    let _trace = test_trace();
    let time = |value| Time::from_base(F8::from_f32(value));
    let (epoch, step) = tracing::info_span!("arrange").in_scope(|| {
        (
            Instant::new(time(epoch)).expect("finite epoch"),
            StepSize::new(time(step)).expect("positive step"),
        )
    });
    let result = tracing::info_span!("act").in_scope(|| {
        let initial = StaggeredTimes::new(epoch, step);
        if advance {
            initial.and_then(StaggeredTimes::next_window)
        } else {
            initial
        }
    });
    let _assert = tracing::info_span!("assert").entered();
    if let Some(expected) = expected {
        let valid = result.expect("exact cap remains valid");
        let endpoint = if advance {
            valid.primal_after()
        } else {
            valid.dual_before()
        };
        assert_eq!(endpoint.into_time(), time(expected));
    } else {
        assert_eq!(result, Err(CompositionError::InvalidSubstep));
    }
}

#[test]
fn finite_only_clock_rejects_saturated_positive_endpoint() {
    finite_only_case(-16.0, 128.0, true, Some(240.0));
    finite_only_case(-18.0, 128.0, true, Some(240.0)); // 238 is inside the range.
    finite_only_case(-44.0, 144.0, true, None); // 244 exceeds the cap.
    // The exact next endpoint is 336, not the finite cap 240.
    finite_only_case(-112.0, 224.0, true, None);
}

#[test]
fn finite_only_clock_rejects_saturated_initial_negative_half() {
    finite_only_case(-176.0, 128.0, false, Some(-240.0));
    finite_only_case(-224.0, 28.0, false, Some(-240.0)); // Exact -238.
    finite_only_case(-224.0, 40.0, false, None); // Exact -244.
    // The exact initial dual is -256, not the finite cap -240.
    finite_only_case(-192.0, 128.0, false, None);
}
