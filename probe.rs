//! Paired adaptive controller qualification for Horae issue 174.
use aequitas::systems::si::quantities::Time;
use horae::{adaptive::AdaptiveController, time::StepSize};
use std::{hint::black_box, time::Instant};
fn main() {
    if std::env::args().len() == 1 {
        let h = StepSize::new(Time::from_base(0.01_f64)).unwrap();
        for m in [1., 0.95, 0.9, 0.2] {
            let c = AdaptiveController::new(1e-8, 1e-5, 0.9, m, 5.);
            println!("min {m}: {:?}", c.and_then(|c| c.assess::<4>(h, 1e-3, 1.)));
        }
        let c = AdaptiveController::new(1_f32, 0., 1., 0.25, 2.).unwrap();
        println!(
            "large order {:?}",
            c.assess::<4294967294>(StepSize::new(Time::from_base(0.5)).unwrap(), 4., 1.)
        );
        println!(
            "tiny {:?}",
            c.assess::<1>(
                StepSize::new(Time::from_base(f32::from_bits(1))).unwrap(),
                2.,
                1.
            )
        );
        return;
    }
    macro_rules! measure {
        ($t:ty) => {{
            let c = black_box(AdaptiveController::<$t>::new(1., 0., 0.9, 0.2, 5.).unwrap());
            let h = black_box(StepSize::new(Time::from_base(0.01)).unwrap());
            for e in [0.5, 4.] {
                for n in [20000, 1000000] {
                    let start = Instant::now();
                    for _ in 0..n {
                        let _ = black_box(
                            c.assess::<4>(black_box(h), black_box(e), black_box(1.))
                                .unwrap(),
                        );
                    }
                    let elapsed = start.elapsed().as_nanos();
                    if n > 20000 {
                        println!("{} {e} {elapsed}", stringify!($t));
                    }
                }
            }
        }};
    }
    measure!(f32);
    measure!(f64);
}
