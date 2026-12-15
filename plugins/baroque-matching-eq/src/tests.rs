use super::dsp::*;

#[test]
fn rejects_short_or_silent_audio() {
    let mut a = Analyzer::new(44100.);
    assert!(a.profile().is_err());
    for _ in 0..N {
        a.push(0., 0.)
    }
    assert!(a.profile().is_err());
}

#[test]
fn delayed_mix_preserves_channel_and_block_alignment() {
    let mut e = Engine::new(48000.);
    for wet in [0., 0.5, 1.] {
        e.reset();
        e.set_filter(Some(&Profile {
            rate: 48000.,
            bands: [vec![2.; N / 2 + 1], vec![0.5; N / 2 + 1]],
        }));
        for i in 0..5 * N {
            let l = if [N - 1, N, 2 * N + 4].contains(&i) {
                1.
            } else {
                0.
            };
            let [a, b] = e.tick(l, 0., wet);
            let impulse = if [N - 1, N, 2 * N + 4].contains(&i.wrapping_sub(LATENCY)) {
                1.
            } else {
                0.
            };
            assert!((a - impulse * (1. + wet * 0.25)).abs() < 1e-5);
            assert!((b - impulse * wet * 0.75).abs() < 1e-5);
        }
    }
}

#[test]
fn match_reduces_spectral_error() {
    let mut seed = 42u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as i32 as f32 / i32::MAX as f32
    };
    let mut target = Analyzer::new(48000.);
    let mut reference = Analyzer::new(48000.);
    let mut input = Vec::new();
    let mut prev = 0.;
    for _ in 0..N * 16 {
        let x = noise();
        input.push(x);
        target.push(x, x);
        let y = x + 0.6 * prev;
        reference.push(y, y);
        prev = x;
    }
    let a = reference.profile().unwrap();
    let b = target.profile().unwrap();
    let curve = match_eq(&a, &b);
    assert!(curve.bands[1].iter().all(|x| *x == 1.));
    let mut e = Engine::new(48000.);
    e.set_filter(Some(&curve));
    let mut output = Analyzer::new(48000.);
    for (i, x) in input
        .into_iter()
        .chain(std::iter::repeat_n(0., LATENCY))
        .enumerate()
    {
        let [l, r] = e.tick(x, x, 1.);
        if i >= LATENCY {
            output.push(l, r)
        }
    }
    let error = |p: &Profile| {
        a.bands[0]
            .iter()
            .zip(&p.bands[0])
            .skip(1)
            .map(|(x, y)| (x - y).abs())
            .sum::<f32>()
    };
    assert!(error(&output.profile().unwrap()) < error(&b) * 0.1);
}

#[test]
fn different_sample_rates_match_in_hz() {
    let profile = |rate: f32| Profile {
        rate,
        bands: [
            (0..=N / 2)
                .map(|i| {
                    let hz = i as f32 * rate / N as f32;
                    if (1000.0..2000.).contains(&hz) {
                        2.
                    } else {
                        1.
                    }
                })
                .collect(),
            vec![],
        ],
    };
    let curve = match_eq(&profile(48000.), &profile(96000.));
    let gain = &curve.bands[0];
    assert!((gain[125] - gain[250]).abs() < 1e-3);
}

#[test]
fn wav_and_captured_profiles_survive_session_reload() {
    let mut wav = b"RIFF".to_vec();
    let bytes = (N * 2) as u32;
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(48000u32.to_le_bytes());
    wav.extend(96000u32.to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.extend(16384i16.to_le_bytes());
    wav.resize(44 + bytes as usize, 0);
    let path = std::env::temp_dir().join(format!("baroque-eq-{}.wav", std::process::id()));
    std::fs::write(&path, wav).unwrap();
    let reference = super::file::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let mut live = Analyzer::new(44100.);
    let mut impulse = vec![0.; N];
    impulse[0] = 0.5;
    live.capture(48000., &impulse, &impulse);
    let mut state = super::State {
        reference: Some(reference),
        target: Some(live.profile().unwrap()),
        ..Default::default()
    };
    state.update();
    let restored: super::State =
        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
    assert_ne!(restored.revision, state.revision);
    let curve = restored.curve.unwrap();
    assert_eq!(curve.rate, 48000.);
    assert!(curve.bands[0][1..].iter().all(|x| (x - 1.).abs() < 1e-5));
}
