use gazedesk_core::config::Config;
use gazedesk_core::engine::InteractionEngine;
use gazedesk_core::testkit::{
    FakeClock, FakeElementProvider, FakeInjector, FakeScreenInfo, FakeSwitchSource,
};
use gazedesk_core::types::LandmarkFrame;

pub fn run_frames(frames: &[LandmarkFrame]) -> usize {
    let clock = FakeClock::new(0.0);
    let mut engine = InteractionEngine::new(Config::default());
    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider::default();
    let screens = FakeScreenInfo::default();
    let mut injector = FakeInjector::new();

    for frame in frames {
        clock.set(frame.t_recv);
        let _ = engine.tick(
            frame.t_recv,
            Some(frame),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
    }
    frames.len()
}
