//! Edge geometry for the flow canvas. An edge floats: it leaves each circle along the line
//! between the two centres and bows a little, so links read as threads.

use rune::Path;

/// One edge, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub start: [f32; 2],
    pub end: [f32; 2],
    /// The unit vector the curve arrives along, for the arrowhead.
    pub arrival: [f32; 2],
    control: [f32; 2],
}

impl Route {
    /// The curve between two circles centred at `from` and `to`, with radii `from_radius` and
    /// `to_radius`. The start sits `gap` points off the first circle, and the end `gap` points
    /// off the second.
    pub fn between(
        from: [f32; 2],
        to: [f32; 2],
        from_radius: f32,
        to_radius: f32,
        gap: f32,
    ) -> Route {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let length = dx.hypot(dy).max(1.0);
        let (ux, uy) = (dx / length, dy / length);
        let (leave, arrive) = (from_radius + gap, to_radius + gap);
        let start = [from[0] + ux * leave, from[1] + uy * leave];
        let end = [to[0] - ux * arrive, to[1] - uy * arrive];
        let bow = 0.12;
        let control = [
            (start[0] + end[0]) / 2.0 - (end[1] - start[1]) * bow,
            (start[1] + end[1]) / 2.0 + (end[0] - start[0]) * bow,
        ];
        let (ax, ay) = (end[0] - control[0], end[1] - control[1]);
        let arrival_length = ax.hypot(ay).max(1.0);
        Route {
            start,
            end,
            arrival: [ax / arrival_length, ay / arrival_length],
            control,
        }
    }

    /// The curve as a path.
    pub fn path(&self) -> Path {
        Path::new()
            .move_to(self.start)
            .quad_to(self.control, self.end)
    }

    /// The arrowhead as a path: two short strokes that meet at the end of the curve.
    pub fn arrow(&self, size: f32) -> Path {
        let [ux, uy] = self.arrival;
        // Rotate the arrival direction by 150 degrees each way to lay the two barbs back.
        let (cos, sin) = (-0.866_f32, 0.5_f32);
        let barb = |sign: f32| {
            [
                self.end[0] + size * (ux * cos - sign * uy * sin),
                self.end[1] + size * (sign * ux * sin + uy * cos),
            ]
        };
        Path::new()
            .move_to(barb(1.0))
            .line_to(self.end)
            .line_to(barb(-1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_runs_between_the_circle_edges() {
        let route = Route::between([0.0, 0.0], [0.0, 200.0], 38.0, 30.0, 4.0);
        assert!((route.start[1] - 42.0).abs() < 1e-3);
        assert!((route.end[1] - 166.0).abs() < 1e-3);
        assert!(route.arrival[1] > 0.9);
    }

    #[test]
    fn two_nodes_on_one_spot_do_not_panic() {
        let _ = Route::between([5.0, 5.0], [5.0, 5.0], 30.0, 30.0, 4.0);
    }
}
