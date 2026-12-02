/// Zoom, rotation and position of an image in the full-size viewer. Pure state, the viewer
/// component only turns pointer and key events into calls on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageView {
    /// Scale factor, 1.0 fits the image into the window
    pub zoom: f64,
    /// Clockwise rotation in degrees: 0, 90, 180 or 270
    pub rotation: u16,
    /// Horizontal shift of the image in pixels
    pub offset_x: f64,
    /// Vertical shift of the image in pixels
    pub offset_y: f64,
}

impl Default for ImageView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            rotation: 0,
            offset_x: 0.0,
            offset_y: 0.0,
        }
    }
}

impl ImageView {
    /// Smallest scale factor
    pub const MIN_ZOOM: f64 = 0.1;
    /// Largest scale factor
    pub const MAX_ZOOM: f64 = 16.0;
    /// Factor of one step of the zoom buttons and keys
    pub const BUTTON_STEP: f64 = 1.25;
    /// Factor of one notch of the mouse wheel
    pub const WHEEL_STEP: f64 = 1.1;

    /// The view zoomed by `factor` around the centre of the window, within the zoom limits. The
    /// shift scales with the zoom so the same part of the image stays in the middle.
    ///
    /// # Arguments
    /// * `factor` - Multiplier of the current scale, above 1 zooms in
    pub fn zoomed(self, factor: f64) -> Self {
        let zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        let ratio = zoom / self.zoom;
        Self {
            zoom,
            offset_x: self.offset_x * ratio,
            offset_y: self.offset_y * ratio,
            ..self
        }
    }

    /// The view turned a quarter clockwise.
    pub fn rotated(self) -> Self {
        Self {
            rotation: (self.rotation + 90) % 360,
            ..self
        }
    }

    /// The view moved by a drag.
    ///
    /// # Arguments
    /// * `delta_x` - Horizontal movement of the pointer in pixels
    /// * `delta_y` - Vertical movement of the pointer in pixels
    pub fn panned(self, delta_x: f64, delta_y: f64) -> Self {
        Self {
            offset_x: self.offset_x + delta_x,
            offset_y: self.offset_y + delta_y,
            ..self
        }
    }

    /// Value of the CSS `transform` property: shift first, so a drag follows the pointer whatever
    /// the rotation, then rotate and scale around the image centre.
    pub fn transform(&self) -> String {
        format!(
            "translate({}px, {}px) rotate({}deg) scale({})",
            self.offset_x, self.offset_y, self.rotation, self.zoom
        )
    }

    /// Percent shown next to the zoom buttons.
    pub fn percent(&self) -> u32 {
        (self.zoom * 100.0).round() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zooming stays inside the limits and scales the shift with it.
    #[test]
    fn zoom_is_limited_and_keeps_the_centre() {
        let view = ImageView::default().panned(10.0, -20.0).zoomed(2.0);
        assert_eq!(view.zoom, 2.0);
        assert_eq!((view.offset_x, view.offset_y), (20.0, -40.0));
        assert_eq!(
            ImageView::default().zoomed(1000.0).zoom,
            ImageView::MAX_ZOOM
        );
        assert_eq!(
            ImageView::default().zoomed(0.0001).zoom,
            ImageView::MIN_ZOOM
        );
    }

    /// Four quarter turns are a full turn.
    #[test]
    fn rotation_wraps() {
        let mut view = ImageView::default();
        for expected in [90, 180, 270, 0] {
            view = view.rotated();
            assert_eq!(view.rotation, expected);
        }
    }

    /// Panning adds up; the default view is the reset state.
    #[test]
    fn panning_adds_up() {
        let view = ImageView::default().panned(1.0, 2.0).panned(3.0, 4.0);
        assert_eq!((view.offset_x, view.offset_y), (4.0, 6.0));
        assert_eq!(ImageView::default().percent(), 100);
        assert_eq!(
            ImageView::default().transform(),
            "translate(0px, 0px) rotate(0deg) scale(1)"
        );
    }
}
