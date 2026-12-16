/// Critically-damped / snappy spring animator for smooth desktop micro-interactions.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn snappy(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness: 360.0,
            damping: 29.0,
        }
    }

    pub fn drawer(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness: 270.0,
            damping: 27.0,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Advance spring physics by `dt` seconds. Returns `true` while still settling.
    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.001, 0.05);
        let disp = self.value - self.target;
        if disp.abs() < 0.002 && self.velocity.abs() < 0.005 {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        // Semi-implicit Euler integration (2 substeps for crisp stability)
        let sub_dt = dt * 0.5;
        for _ in 0..2 {
            let force = -self.stiffness * (self.value - self.target) - self.damping * self.velocity;
            self.velocity += force * sub_dt;
            self.value += self.velocity * sub_dt;
        }
        true
    }
}

#[cfg(test)]
pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_and_rests_at_target() {
        let mut s = Spring::snappy(0.0);
        s.set_target(1.0);
        let mut active = true;
        for _ in 0..80 {
            active = s.step(1.0 / 60.0);
            if !active {
                break;
            }
        }
        assert!(!active, "spring should settle cleanly within 80 frames");
        assert!((s.value - 1.0).abs() < 1e-3);
    }

    #[test]
    fn ease_out_cubic_bounds() {
        assert_eq!(ease_out_cubic(-1.0), 0.0);
        assert_eq!(ease_out_cubic(2.0), 1.0);
        assert!(ease_out_cubic(0.5) > 0.5);
    }
}
