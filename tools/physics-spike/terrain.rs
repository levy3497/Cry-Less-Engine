// Compare the existing CLE implementation directly; do not copy its algorithm.
#[path = "../../src/terrain.rs"]
mod legacy;

#[test]
fn same_thin_wall_and_ramp_geometry_with_explicit_unit_conversion() {
    let wall: Vec<legacy::Surface> = serde_json::from_value(serde_json::json!([
        {"min":[1000,-5000],"max":[1010,5000],"heights":[3000,3000]}
    ]))
    .unwrap();
    let (p, _) = legacy::slide(&wall, [0, 0], [600000, 0]);
    // A point stops at 0.999 m; the 0.35 m capsule stops at 0.65 m.
    assert!((p[0] as f32 / 60000. - 0.999).abs() < 1.0e-5);
    let ramp: Vec<legacy::Surface> = serde_json::from_value(serde_json::json!([
        {"min":[1000,-5000],"max":[3000,5000],"heights":[0,1000]}
    ]))
    .unwrap();
    let (_, height) = legacy::slide(&ramp, [0, 0], [120000, 0]);
    assert!((height as f32 / 60000. - 0.5).abs() < 1.0e-5);
}
