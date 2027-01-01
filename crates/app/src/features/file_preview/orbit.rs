use super::state::OrbitPose;

/// Radians of rotation per pixel of drag.
const SENSITIVITY: f32 = 0.008;
/// Distance multiplier per scroll step; below 1 so scrolling up zooms in.
const ZOOM_STEP: f32 = 0.9;
/// Just short of straight up/down: the view basis goes degenerate against the
/// world up axis at exactly vertical.
const MIN_PITCH: f32 = -1.55;
const MAX_PITCH: f32 = 1.55;

/// Zoom limits as multiples of the model framing distance.
const MIN_DISTANCE: f32 = 0.2;
const MAX_DISTANCE: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Orbit {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl Orbit {
    pub(super) fn new() -> Self {
        Self::from_pose(OrbitPose::default())
    }

    pub(super) fn from_pose(pose: OrbitPose) -> Self {
        Self {
            yaw: pose.yaw,
            pitch: pose.pitch.clamp(MIN_PITCH, MAX_PITCH),
            distance: pose.distance.clamp(MIN_DISTANCE, MAX_DISTANCE),
        }
    }

    pub(super) const fn pose(self) -> OrbitPose {
        OrbitPose {
            yaw: self.yaw,
            pitch: self.pitch,
            distance: self.distance,
        }
    }

    pub(super) const fn yaw(self) -> f32 {
        self.yaw
    }

    pub(super) const fn pitch(self) -> f32 {
        self.pitch
    }

    pub(super) const fn distance(self) -> f32 {
        self.distance
    }

    pub(super) fn drag(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * SENSITIVITY;
        self.pitch = (self.pitch + dy * SENSITIVITY).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Applies `steps` of scroll wheel; positive zooms in.
    pub(super) fn zoom(&mut self, steps: f32) {
        self.distance = (self.distance * ZOOM_STEP.powf(steps)).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_stops_short_of_vertical_in_both_directions() {
        let mut orbit = Orbit::new();
        orbit.drag(0.0, 10_000.0);
        assert_eq!(orbit.pitch(), MAX_PITCH);
        orbit.drag(0.0, -20_000.0);
        assert_eq!(orbit.pitch(), MIN_PITCH);
    }

    #[test]
    fn zoom_saturates_rather_than_passing_through_the_subject() {
        let mut orbit = Orbit::new();
        orbit.zoom(1000.0);
        assert_eq!(orbit.distance(), MIN_DISTANCE);
        orbit.zoom(-1000.0);
        assert_eq!(orbit.distance(), MAX_DISTANCE);
    }

    #[test]
    fn a_restored_pose_is_clamped_on_the_way_in() {
        let orbit = Orbit::from_pose(OrbitPose {
            yaw: 0.0,
            pitch: 99.0,
            distance: 0.0,
        });

        assert_eq!(orbit.pitch(), MAX_PITCH);
        assert_eq!(orbit.distance(), MIN_DISTANCE);
    }
}
