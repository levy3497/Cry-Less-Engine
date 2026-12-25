//! The sky of `Sky::atmosphere`, made as a panorama: sunlight scattered once by the
//! air. Everything that takes a panorama takes it: the background, the light from
//! around, mirrors and probes.

use crate::model::Image;
use glam::Vec3;

const SIZE: [u32; 2] = [256, 128];
/// Radius of the ground and of the top of the air, in metres.
const GROUND: f32 = 6_360_000.0;
const TOP: f32 = 6_420_000.0;
/// What the air takes from red, green and blue in each metre at sea level, by its
/// molecules and by its haze, and the height at which each gets thin.
const MOLECULES: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
const HAZE: f32 = 21e-6;
const HEIGHT: [f32; 2] = [8000.0, 1200.0];
/// What the ozone high up takes; it keeps the top of the sky blue at sunset.
const OZONE: Vec3 = Vec3::new(0.65e-6, 1.881e-6, 0.085e-6);
/// The little light of a night sky, so that night is not a black screen.
const NIGHT: Vec3 = Vec3::new(0.008, 0.012, 0.025);

/// What the image is made of: the direction of the sun and the strength, both
/// rounded, so that a sun that moves a little does not make it again.
pub(super) type Key = [i32; 4];

pub(super) fn wanted(sky: &crate::Sky) -> Option<Key> {
    let strength = (sky.atmosphere.clamp(0.0, 8.0) * 100.0).round() as i32;
    let sun = Vec3::from(sky.sun).normalize_or(Vec3::Y);
    let [x, y, z] = sun.to_array().map(|v| (v * 100.0).round() as i32);
    (strength > 0).then_some([x, y, z, strength])
}

/// How far from `from` the ray leaves the air.
fn leaves(from: Vec3, to: Vec3) -> f32 {
    let along = from.dot(to);
    -along
        + (along * along - from.length_squared() + TOP * TOP)
            .max(0.0)
            .sqrt()
}

/// How much of molecules, haze and ozone there is at a height.
fn there(height: f32) -> [f32; 3] {
    let [molecules, haze] = HEIGHT.map(|h| (-height.max(0.0) / h).exp());
    // Ozone is a layer around 25 km.
    [
        molecules,
        haze,
        (1.0 - (height - 25_000.0).abs() / 15_000.0).max(0.0),
    ]
}

/// Molecules, haze and ozone between two points, `length` apart along `to`.
fn crossed(from: Vec3, to: Vec3, length: f32, steps: u32) -> [f32; 3] {
    let step = length / steps as f32;
    (0..steps).fold([0.0; 3], |sum, i| {
        let thick = there((from + to * ((i as f32 + 0.5) * step)).length() - GROUND);
        [0, 1, 2].map(|k| sum[k] + thick[k] * step)
    })
}

fn taken([molecules, haze, ozone]: [f32; 3]) -> Vec3 {
    (-(MOLECULES * molecules + Vec3::splat(HAZE * 1.1 * haze) + OZONE * ozone)).exp()
}

/// The light that comes from the direction `to`, above the horizon.
fn scattered(to: Vec3, sun: Vec3) -> Vec3 {
    let eye = Vec3::new(0.0, GROUND + 500.0, 0.0);
    let (steps, length) = (16, leaves(eye, to));
    let step = length / steps as f32;
    let mut here = [0.0; 3];
    let mut sum = [Vec3::ZERO; 2];
    for i in 0..steps {
        let at = eye + to * ((i as f32 + 0.5) * step);
        let thick = there(at.length() - GROUND).map(|v| v * step);
        here = [0, 1, 2].map(|k| here[k] + thick[k]);
        // In the shade of the planet.
        let toward = at.dot(sun);
        if toward < 0.0 && at.length_squared() - toward * toward < GROUND * GROUND {
            continue;
        }
        let from_sun = crossed(at, sun, leaves(at, sun), 8);
        let left = taken([0, 1, 2].map(|k| here[k] + from_sun[k]));
        sum = [0, 1].map(|k| sum[k] + left * thick[k]);
    }
    let same = to.dot(sun);
    let molecules = 0.059_68 * (1.0 + same * same);
    let g = 0.76f32;
    let haze = 0.119_37 * (1.0 - g * g) * (1.0 + same * same)
        / ((2.0 + g * g) * (1.0 + g * g - 2.0 * g * same).powf(1.5));
    (MOLECULES * sum[0] * molecules + Vec3::splat(HAZE) * sum[1] * haze) * 20.0
}

/// The sun itself, a little larger than it is so that it covers some pixels.
fn disk(to: Vec3, sun: Vec3) -> Vec3 {
    let eye = Vec3::new(0.0, GROUND + 500.0, 0.0);
    let inside = ((to.dot(sun) - 0.9995) / 0.0003).clamp(0.0, 1.0);
    if inside == 0.0 || to.y < 0.0 {
        return Vec3::ZERO;
    }
    taken(crossed(eye, sun, leaves(eye, sun), 16)) * inside * 20.0
}

pub(super) fn image([x, y, z, strength]: Key) -> Image {
    let sun = Vec3::new(x as f32, y as f32, z as f32).normalize_or(Vec3::Y);
    let [width, height] = SIZE;
    let strength = strength as f32 / 100.0;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let polar = (row as f32 + 0.5) / height as f32 * std::f32::consts::PI;
        for column in 0..width {
            let turn = (0.5 - (column as f32 + 0.5) / width as f32) * std::f32::consts::TAU;
            let (up, out) = (polar.cos(), polar.sin());
            let to = Vec3::new(turn.sin() * out, up, turn.cos() * out);
            // The horizon is taken a little above: with light scattered only once it
            // would be browner than a real one. Below it, a dim gray ground.
            let level = Vec3::new(to.x, to.y.max(0.035), to.z).normalize();
            let mut light = scattered(level, sun) + disk(to, sun) + NIGHT;
            if up < 0.0 {
                let gray = Vec3::splat(light.dot(Vec3::new(0.2126, 0.7152, 0.0722)));
                light = light.lerp(gray.lerp(light, 0.3) * 0.2, (-up * 12.0).min(1.0));
            }
            let light = light * strength;
            let shown = (Vec3::ONE - (-light).exp()).to_array();
            rgba.extend(shown.map(|v| (v.powf(1.0 / 2.2) * 255.0).round() as u8));
            rgba.push(255);
        }
    }
    Image {
        width,
        height,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_is_blue_the_sunset_is_red_and_the_night_is_dark() {
        let zenith = |sun: [f32; 3], toward: Vec3| {
            let light = scattered(toward.normalize(), Vec3::from(sun).normalize());
            light.to_array()
        };
        let [r, g, b] = zenith([0.0, 1.0, 0.5], Vec3::Y);
        assert!(b > g && g > r);
        let [r, _, b] = zenith([0.0, 0.02, 1.0], Vec3::new(0.0, 0.03, 1.0));
        assert!(r > b * 2.0);
        assert!(zenith([0.0, -0.5, 1.0], Vec3::Y).iter().all(|v| *v < 0.01));
        let sky = crate::Sky {
            atmosphere: 1.0,
            ..crate::Sky::day()
        };
        assert_eq!(wanted(&sky), wanted(&sky));
        assert_eq!(wanted(&crate::Sky::day()), None);
    }
}
