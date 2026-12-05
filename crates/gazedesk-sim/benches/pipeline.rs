use criterion::{black_box, criterion_group, criterion_main, Criterion};
use gazedesk_core::config::Config;
use gazedesk_core::engine::InteractionEngine;
use gazedesk_core::features::FeatureExtractor;
use gazedesk_core::frame_codec::{decode_frame, encode_frame};
use gazedesk_core::testkit::{FakeElementProvider, FakeInjector, FakeSwitchSource};
use gazedesk_core::types::RectI32;
use gazedesk_sim::generator::{synthesize_landmark_frame, FramePoseParams, SyntheticGenerator};
use gazedesk_sim::runner::{calibrate_engine, default_desktop_targets, screen_info_for_rect};

fn bench_core_pipeline(c: &mut Criterion) {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let screens = screen_info_for_rect(bounds);
    let mut engine = InteractionEngine::new(Config::default());
    let mut gen = SyntheticGenerator::new(42, bounds);
    let (cal_res, mut t) = calibrate_engine(&mut engine, &mut gen, &screens, 0.0);
    assert!(cal_res.passed);

    let frame = synthesize_landmark_frame(FramePoseParams {
        t_recv: t + 0.016,
        iris_dx: 0.04,
        iris_dy: -0.02,
        yaw_deg: 2.0,
        pitch_deg: -1.0,
        roll_deg: 0.5,
        ..FramePoseParams::default()
    });
    let wire_bytes = encode_frame(&frame).expect("encode benchmark frame");

    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider {
        targets: default_desktop_targets(),
        browser_a11y_empty: false,
    };
    let mut injector = FakeInjector::new();

    c.bench_function("interaction_engine_tick", |b| {
        b.iter(|| {
            t += 1.0 / 60.0;
            let mut f = frame.clone();
            f.t_recv = t;
            let out = engine.tick(
                black_box(t),
                Some(black_box(&f)),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
            black_box(out);
        });
    });

    let extractor = FeatureExtractor::new();
    c.bench_function("decode_frame_and_extract_features", |b| {
        let mut ts = 1.0;
        b.iter(|| {
            ts += 1.0 / 30.0;
            let decoded = decode_frame(black_box(&wire_bytes), ts).expect("decode");
            let obs = extractor.extract(black_box(&decoded), Some([0.30, 0.30]));
            black_box(obs);
        });
    });

    c.bench_function("full_decode_and_engine_tick", |b| {
        b.iter(|| {
            t += 1.0 / 60.0;
            let decoded = decode_frame(black_box(&wire_bytes), t).expect("decode");
            let out = engine.tick(
                black_box(t),
                Some(black_box(&decoded)),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
            black_box(out);
        });
    });
}

criterion_group!(benches, bench_core_pipeline);
criterion_main!(benches);
