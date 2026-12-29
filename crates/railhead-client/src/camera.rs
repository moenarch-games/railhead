//! The elevated camera: it looks at a place on the ground from a distance, an angle and a bearing.
use glam::{DVec2, DVec3, Vec2};
use railhead_sim::terrain::{MAP_SIZE, Terrain};
use render_engine::scene::{Camera as SceneCamera, ShadowFilter, Tonemapping};

/// The vertical field of view in radians.
pub const FIELD: f32 = 0.66;
const NEAR: f32 = 2.0;
const DISTANCE: (f64, f64) = (70.0, 5_000.0);
const PITCH: (f64, f64) = (0.38, 1.5);

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// The place on the ground it looks at.
    pub focus: DVec2,
    pub distance: f64,
    /// The bearing it looks along, radians from north clockwise.
    pub yaw: f64,
    /// How far it looks down, radians from level.
    pub pitch: f64,
    /// Where it is going; the values above follow.
    pub wanted: (DVec2, f64),
    eye: DVec3,
    target: DVec3,
}

impl Camera {
    #[must_use]
    pub fn over(focus: DVec2, distance: f64) -> Self {
        Self {
            focus,
            distance,
            yaw: 0.45,
            pitch: 0.86,
            wanted: (focus, distance),
            eye: DVec3::Y,
            target: DVec3::ZERO,
        }
    }

    /// The ways that are right and up on the screen, on the ground.
    fn axes(&self) -> (DVec2, DVec2) {
        let ahead = DVec2::new(self.yaw.sin(), -self.yaw.cos());
        (DVec2::new(-ahead.y, ahead.x), ahead)
    }

    /// Moves over the ground by `by` (right, up) metres.
    pub fn pan(&mut self, by: DVec2) {
        let (right, ahead) = self.axes();
        let limit = DVec2::splat(MAP_SIZE / 2.0);
        self.wanted.0 = (self.wanted.0 + right * by.x + ahead * by.y).clamp(-limit, limit);
    }

    pub fn turn(&mut self, yaw: f64, pitch: f64) {
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(PITCH.0, PITCH.1);
    }

    /// Goes `factor` times as far away, towards `at` on the ground.
    pub fn zoom(&mut self, factor: f64, at: Option<DVec2>) {
        let before = self.wanted.1;
        self.wanted.1 = (before * factor).clamp(DISTANCE.0, DISTANCE.1);
        if let Some(at) = at {
            let share = self.wanted.1 / before;
            let limit = DVec2::splat(MAP_SIZE / 2.0);
            self.wanted.0 = (at + (self.wanted.0 - at) * share).clamp(-limit, limit);
        }
    }

    /// Follows its wishes for `seconds`, over `land`.
    pub fn settle(&mut self, land: &Terrain, seconds: f64) {
        let share = 1.0 - (-seconds * 14.0).exp();
        self.focus += (self.wanted.0 - self.focus) * share;
        self.distance += (self.wanted.1 - self.distance) * share;
        let ground = |at: DVec2| land.surface(at);
        self.target = DVec3::new(self.focus.x, ground(self.focus), self.focus.y);
        let ahead = self.axes().1 * self.pitch.cos();
        let back = DVec3::new(-ahead.x, self.pitch.sin(), -ahead.y);
        self.eye = self.target + back * self.distance;
        let floor = ground(DVec2::new(self.eye.x, self.eye.z)) + 25.0;
        self.eye.y = self.eye.y.max(floor);
    }

    /// Where it is.
    #[must_use]
    pub fn eye(&self) -> DVec3 {
        self.eye
    }

    /// The ways right, up and ahead in the picture.
    fn frame(&self) -> (DVec3, DVec3, DVec3) {
        let ahead = (self.target - self.eye).normalize_or(DVec3::NEG_Y);
        let right = ahead.cross(DVec3::Y).normalize();
        (right, right.cross(ahead), ahead)
    }

    /// The ray under `pixel` of a `size` frame.
    #[must_use]
    pub fn ray(&self, pixel: Vec2, size: Vec2) -> (DVec3, DVec3) {
        let half = (FIELD / 2.0).tan();
        let x = (2.0 * pixel.x / size.x - 1.0) * half * size.x / size.y;
        let y = (1.0 - 2.0 * pixel.y / size.y) * half;
        let (right, up, ahead) = self.frame();
        let ray = right * f64::from(x) + up * f64::from(y) + ahead;
        (self.eye, ray.normalize())
    }

    /// Where `point` shows in a `size` frame, if in front of the camera.
    #[must_use]
    pub fn project(&self, point: DVec3, size: Vec2) -> Option<Vec2> {
        let (right, up, ahead) = self.frame();
        let out = point - self.eye;
        let depth = out.dot(ahead) as f32;
        if depth < NEAR {
            return None;
        }
        let half = (FIELD / 2.0).tan();
        let x = out.dot(right) as f32 / depth / half * size.y / size.x;
        let y = out.dot(up) as f32 / depth / half;
        Some(Vec2::new(1.0 + x, 1.0 - y) / 2.0 * size)
    }

    #[must_use]
    pub fn scene(&self) -> SceneCamera {
        SceneCamera {
            eye: self.eye.as_vec3(),
            target: self.target.as_vec3(),
            up: glam::Vec3::Y,
            fov_y: FIELD,
            near: NEAR,
            ev100: 13.35,
            shadow_filter: ShadowFilter::Gaussian,
            // Keeps the kit's paint, which AgX would pale.
            tonemapping: Tonemapping::TonyMcMapface,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_on_screen_is_found_again_on_the_ground() {
        let land = Terrain::from_fn(-50.0, |at| at.x * 0.02);
        let mut camera = Camera::over(DVec2::new(100.0, -40.0), 500.0);
        camera.settle(&land, 10.0);
        let size = Vec2::new(1280.0, 720.0);
        let at = DVec2::new(160.0, 20.0);
        let point = DVec3::new(at.x, land.height(at), at.y);
        let pixel = camera.project(point, size).expect("in view");
        let (origin, ray) = camera.ray(pixel, size);
        let found = land.cast(origin, ray).expect("on the ground");
        assert!(found.distance(at) < 0.5, "{found} for {at}");
    }

    #[test]
    fn panning_right_moves_right_on_screen() {
        let land = Terrain::from_fn(-50.0, |_| 0.0);
        let mut camera = Camera::over(DVec2::ZERO, 500.0);
        camera.pan(DVec2::new(50.0, 0.0));
        let moved = camera.wanted.0;
        camera.wanted.0 = DVec2::ZERO;
        camera.settle(&land, 10.0);
        let size = Vec2::new(800.0, 600.0);
        let point = DVec3::new(moved.x, 0.0, moved.y);
        let pixel = camera.project(point, size).expect("in view");
        assert!(pixel.x > 420.0 && (pixel.y - 300.0).abs() < 2.0, "{pixel}");
    }
}
