//! Logical pixel geometry, normalized client transforms, and hit-test targets
//! for proportional overlays.

/// Logical point in overlay coordinates (top-left of the panel = `(0, 0)`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Logical rectangle in overlay coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn right(self) -> f32 {
        self.x + self.w
    }

    pub const fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, p: Point) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && p.x >= self.x
            && p.x < self.right()
            && p.y >= self.y
            && p.y < self.bottom()
    }

    pub fn inset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - 2.0 * dx).max(0.0),
            h: (self.h - 2.0 * dy).max(0.0),
        }
    }
}

/// Interactive element hit by the mouse pointer inside F10 [`SettingsView`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// Tab header button (`0..tabs.len()`).
    Tab(usize),
    /// Row inside the active tab's rendered item list (`0..entries.len()`).
    Row(usize),
    /// Stepper decrement (`<`) button on row `usize`.
    Previous(usize),
    /// Stepper increment (`>`) button on row `usize`.
    Next(usize),
    /// Pill toggle switch on row `usize`.
    Switch(usize),
    /// Keybind or action button on row `usize`.
    Press(usize),
    /// Slider track (`fraction` in `0.0..=1.0`) on row `usize`.
    Slider(usize, f32),
    /// Vertical scrollbar track (`scroll` target).
    Scrollbar(f32),
    /// "Reset to default" button inside the inspector card.
    Reset,
    /// Header close button (`X`).
    Close,
}

/// Mapping between normalized client-area coordinates (`0.0..=1.0`) and
/// the currently displayed F10 settings overlay's logical pixel space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingsTransform {
    /// Back-buffer pixel size `[width, height]`.
    pub output: [u32; 2],
    /// Destination pixel bounds `[left, top, right, bottom]` inside the back buffer.
    pub rect: [i32; 4],
    /// Logical-to-physical scale factor applied when rasterizing the bitmap.
    pub scale: f32,
}

impl SettingsTransform {
    /// Maps normalized client coordinates `[nx, ny]` (`0.0..=1.0`) to logical
    /// overlay coordinates, whether inside or dragged past the panel edges.
    pub fn point(self, [nx, ny]: [f32; 2]) -> Point {
        let px = nx * self.output[0] as f32;
        let py = ny * self.output[1] as f32;
        let s = self.scale.max(0.01);
        Point::new((px - self.rect[0] as f32) / s, (py - self.rect[1] as f32) / s)
    }
}
