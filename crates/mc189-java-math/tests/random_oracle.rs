//! Vectors captured from a dev-only Java oracle
//! (`new java.util.Random(seed)`), 2026-12-13 on this machine.
//! The shipped Rust game has no Java dependency; these numbers are facts
//! about the documented Java Random algorithm, used as test data.

use mc189_java_math::JavaRandom;

fn seq(seed: i64) -> JavaRandom {
    JavaRandom::new(seed)
}

#[test]
fn seed_scramble_matches_java() {
    // (0 ^ 0x5DEECE66D) & (2^48-1) == 0x5DEECE66D
    assert_eq!(seq(0).raw_seed(), 0x5_DEECE66D);
    assert_eq!(
        seq(42).raw_seed(),
        (42u64 ^ 0x5_DEECE66D) & ((1u64 << 48) - 1)
    );
}

#[test]
fn next_int_oracle() {
    let mut r = seq(0);
    assert_eq!(
        (0..5).map(|_| r.next_int()).collect::<Vec<_>>(),
        [
            -1155484576,
            -723955400,
            1033096058,
            -1690734402,
            -1557280266
        ]
    );
    let mut r = seq(42);
    assert_eq!(
        (0..5).map(|_| r.next_int()).collect::<Vec<_>>(),
        [-1170105035, 234785527, -1360544799, 205897768, 1325939940]
    );
    let mut r = seq(-1);
    assert_eq!(
        (0..5).map(|_| r.next_int()).collect::<Vec<_>>(),
        [1155099827, 1887904451, 52699159, -1941176418, -1451336087]
    );
    let mut r = seq(12345);
    assert_eq!(
        (0..5).map(|_| r.next_int()).collect::<Vec<_>>(),
        [1553932502, -2090749135, -287790814, -355989640, -716867186]
    );
}

#[test]
fn next_int_bound_oracle() {
    // Non-power-of-two bound exercises the rejection loop.
    let mut r = seq(0);
    assert_eq!(
        (0..5).map(|_| r.next_int_bound(100)).collect::<Vec<_>>(),
        [60, 48, 29, 47, 15]
    );
    let mut r = seq(42);
    assert_eq!(
        (0..5).map(|_| r.next_int_bound(100)).collect::<Vec<_>>(),
        [30, 63, 48, 84, 70]
    );
    // Power-of-two fast path.
    let mut r = seq(0);
    assert_eq!(
        (0..5).map(|_| r.next_int_bound(16)).collect::<Vec<_>>(),
        [11, 13, 3, 9, 10]
    );
    let mut r = seq(-1);
    assert_eq!(
        (0..5).map(|_| r.next_int_bound(16)).collect::<Vec<_>>(),
        [4, 7, 0, 8, 10]
    );
}

#[test]
fn next_long_oracle() {
    let mut r = seq(0);
    assert_eq!(
        (0..3).map(|_| r.next_long()).collect::<Vec<_>>(),
        [
            -4962768465676381896,
            4437113781045784766,
            -6688467811848818630
        ]
    );
    let mut r = seq(42);
    assert_eq!(
        (0..3).map(|_| r.next_long()).collect::<Vec<_>>(),
        [
            -5025562857975149833,
            -5843495416241995736,
            5694868678511409995
        ]
    );
}

#[test]
fn next_double_and_float_oracle() {
    let mut r = seq(0);
    assert_eq!(r.next_double(), 0.730967787376657f64);
    assert_eq!(r.next_double(), 0.24053641567148587f64);
    let mut r = seq(42);
    assert_eq!(r.next_double(), 0.7275636800328681f64);
    let mut r = seq(0);
    assert_eq!(r.next_float(), 0.73096776f32);
}

#[test]
fn next_boolean_and_bytes_oracle() {
    let mut r = seq(0);
    assert_eq!(
        (0..5).map(|_| r.next_boolean()).collect::<Vec<_>>(),
        [true, true, false, true, true]
    );
    let mut r = seq(0);
    let mut b = [0u8; 9];
    r.next_bytes(&mut b);
    assert_eq!(b, [96, 180, 32, 187, 56, 81, 217, 212, 122]);
    let mut r = seq(42);
    let mut b = [0u8; 9];
    r.next_bytes(&mut b);
    assert_eq!(b, [53, 157, 65, 186, 247, 138, 254, 13, 225]);
}

#[test]
fn next_gaussian_matches_oracle_within_libm_tolerance() {
    // Java Math.log/sqrt intrinsics may differ from Rust's libm by ~1 ulp;
    // the RNG *consumption pattern* (spare caching) must be exact, which the
    // 2nd/3rd values pin down. Stream use in 1.8.9 generation will be
    // differentially verified per-seed later (see KNOWN_DIFFERENCES).
    let mut r = seq(0);
    let g: Vec<f64> = (0..3).map(|_| r.next_gaussian()).collect();
    let expected = [0.8025330637390305, -0.9015460884175122, 2.080920790428163];
    for (a, e) in g.iter().zip(expected.iter()) {
        assert!((a - e).abs() < 1e-12, "gaussian {a} vs oracle {e}");
    }
}

#[test]
fn reseed_restarts_stream_and_clears_gaussian_spare() {
    let mut r = seq(0);
    let _ = r.next_gaussian();
    r.set_seed(0);
    assert_eq!(r.next_int(), -1155484576);
    let _ = r.next_gaussian();
    r.set_seed(42);
    assert_eq!(r.next_int(), -1170105035);
}

#[test]
#[should_panic]
fn bound_zero_panics() {
    let mut r = seq(1);
    let _ = r.next_int_bound(0);
}
