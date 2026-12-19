//! The camera over the flow canvas: where the world sits on screen, and how zoom and fit move it.
//! Pure math. A world point `p` shows at `offset + zoom * p` in the viewport's own points.

/// The smallest zoom the camera allows.
pub const MIN_ZOOM: f32 = 0.3;
/// The largest zoom the camera allows.
pub const MAX_ZOOM: f32 = 2.0;

/// A rectangle in world points: the centre and the size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn left(&self) -> f32 {
        self.x - self.w / 2.0
    }
    pub fn right(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn top(&self) -> f32 {
        self.y - self.h / 2.0
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h / 2.0
    }
}

/// Where the world sits in the viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Camera {
    pub const HOME: Camera = Camera {
        x: 0.0,
        y: 0.0,
        zoom: 1.0,
    };

    /// A world point as a viewport point.
    #[cfg(test)]
    pub fn to_screen(self, world: [f32; 2]) -> [f32; 2] {
        [self.x + self.zoom * world[0], self.y + self.zoom * world[1]]
    }

    /// A viewport point as a world point.
    pub fn to_world(self, screen: [f32; 2]) -> [f32; 2] {
        [
            (screen[0] - self.x) / self.zoom,
            (screen[1] - self.y) / self.zoom,
        ]
    }

    /// Zooms by `factor`, keeping the world point under `anchor` (a viewport point) still.
    pub fn zoom_about(&self, factor: f32, anchor: [f32; 2]) -> Camera {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let ratio = zoom / self.zoom;
        Camera {
            x: anchor[0] - (anchor[0] - self.x) * ratio,
            y: anchor[1] - (anchor[1] - self.y) * ratio,
            zoom,
        }
    }

    /// Moves the camera so the world point `centre` shows in the middle of a viewport `size`.
    pub fn centred_on(&self, centre: [f32; 2], size: [f32; 2]) -> Camera {
        Camera {
            x: size[0] / 2.0 - centre[0] * self.zoom,
            y: size[1] / 2.0 - centre[1] * self.zoom,
            zoom: self.zoom,
        }
    }

    /// The part of the world that shows in a viewport `size`, as a rectangle.
    pub fn visible(&self, size: [f32; 2]) -> Rect {
        let [left, top] = self.to_world([0.0, 0.0]);
        let [right, bottom] = self.to_world(size);
        Rect {
            x: (left + right) / 2.0,
            y: (top + bottom) / 2.0,
            w: right - left,
            h: bottom - top,
        }
    }
}

/// The smallest rectangle that holds all of `rects`, or `None` when there are none.
pub fn bounds(rects: &[Rect]) -> Option<Rect> {
    let first = rects.first()?;
    let (mut left, mut top, mut right, mut bottom) =
        (first.left(), first.top(), first.right(), first.bottom());
    for r in rects {
        left = left.min(r.left());
        top = top.min(r.top());
        right = right.max(r.right());
        bottom = bottom.max(r.bottom());
    }
    Some(Rect {
        x: (left + right) / 2.0,
        y: (top + bottom) / 2.0,
        w: right - left,
        h: bottom - top,
    })
}

/// A camera that shows all of `rects` in a viewport `size`, with `pad` points to spare. It never
/// zooms in past 1.0, so one lone node stays at its natural size.
pub fn fit(rects: &[Rect], size: [f32; 2], pad: f32) -> Camera {
    let Some(all) = bounds(rects) else {
        return Camera::HOME.centred_on([0.0, 0.0], size);
    };
    let room = [
        (size[0] - 2.0 * pad).max(1.0),
        (size[1] - 2.0 * pad).max(1.0),
    ];
    let zoom = (room[0] / all.w.max(1.0))
        .min(room[1] / all.h.max(1.0))
        .clamp(MIN_ZOOM, 1.0);
    Camera {
        x: 0.0,
        y: 0.0,
        zoom,
    }
    .centred_on([all.x, all.y], size)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32) -> Rect {
        Rect {
            x,
            y,
            w: 100.0,
            h: 50.0,
        }
    }

    #[test]
    fn screen_and_world_round_trip() {
        let camera = Camera {
            x: 30.0,
            y: -20.0,
            zoom: 1.5,
        };
        let back = camera.to_world(camera.to_screen([12.0, 34.0]));
        assert!((back[0] - 12.0).abs() < 1e-3 && (back[1] - 34.0).abs() < 1e-3);
    }

    #[test]
    fn zoom_keeps_the_anchor_still() {
        let camera = Camera {
            x: 40.0,
            y: 10.0,
            zoom: 1.0,
        };
        let anchor = [200.0, 150.0];
        let before = camera.to_world(anchor);
        let after = camera.zoom_about(1.6, anchor).to_world(anchor);
        assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3);
    }

    #[test]
    fn zoom_stays_in_range() {
        let camera = Camera::HOME;
        assert_eq!(camera.zoom_about(100.0, [0.0, 0.0]).zoom, MAX_ZOOM);
        assert_eq!(camera.zoom_about(0.001, [0.0, 0.0]).zoom, MIN_ZOOM);
    }

    #[test]
    fn fit_shows_every_rect_inside_the_viewport() {
        let rects = [rect(-400.0, -200.0), rect(500.0, 300.0), rect(0.0, 0.0)];
        let size = [800.0, 600.0];
        let camera = fit(&rects, size, 40.0);
        for r in rects {
            let [left, top] = camera.to_screen([r.left(), r.top()]);
            let [right, bottom] = camera.to_screen([r.right(), r.bottom()]);
            assert!(left >= 0.0 && top >= 0.0, "{r:?} {camera:?}");
            assert!(right <= size[0] && bottom <= size[1], "{r:?} {camera:?}");
        }
    }

    #[test]
    fn fit_does_not_zoom_in_on_one_node() {
        assert_eq!(fit(&[rect(10.0, 10.0)], [800.0, 600.0], 40.0).zoom, 1.0);
    }

    #[test]
    fn fit_with_nothing_centres_the_origin() {
        let camera = fit(&[], [800.0, 600.0], 40.0);
        assert_eq!(camera.to_screen([0.0, 0.0]), [400.0, 300.0]);
    }

    #[test]
    fn visible_matches_the_viewport() {
        let camera = Camera {
            x: 100.0,
            y: 50.0,
            zoom: 2.0,
        };
        let seen = camera.visible([800.0, 600.0]);
        assert_eq!((seen.w, seen.h), (400.0, 300.0));
        assert_eq!(seen.left(), -50.0);
    }
}
