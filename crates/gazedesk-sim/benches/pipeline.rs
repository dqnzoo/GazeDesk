use criterion::{black_box, criterion_group, criterion_main, Criterion};
use gazedesk_core::config::Config;
use gazedesk_core::engine::InteractionEngine;
use gazedesk_core::testkit::{FakeElementProvider, FakeInjector, FakeScreenInfo, FakeSwitchSource};
use gazedesk_sim::generator::synthetic_neutral_frame;

fn bench_core_tick(c: &mut Criterion) {
    let mut engine = InteractionEngine::new(Config::default());
    let frame = synthetic_neutral_frame(1.0);
    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider::default();
    let screens = FakeScreenInfo::default();
    let mut injector = FakeInjector::new();

    c.bench_function("core_tick_stub", |b| {
        let mut t = 1.0;
        b.iter(|| {
            t += 1.0 / 60.0;
            let out = engine.tick(
                black_box(t),
                Some(&frame),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
            black_box(out);
        });
    });
}

criterion_group!(benches, bench_core_tick);
criterion_main!(benches);
