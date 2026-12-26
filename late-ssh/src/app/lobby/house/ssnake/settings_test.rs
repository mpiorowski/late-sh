use crate::app::lobby::house::ssnake::settings::*;

#[test]
fn speed_scales_level_tick() {
    assert_eq!(SsnakeSpeed::Relaxed.scale_tick(180), 240);
    assert_eq!(SsnakeSpeed::Classic.scale_tick(180), 180);
    assert_eq!(SsnakeSpeed::Swift.scale_tick(180), 135);
}
