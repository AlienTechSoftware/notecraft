//! Where the main window was, and how big, when it was closed: it opens there again (issue
//! #887). eframe can keep this itself, but only with its `persistence` feature and a storage of
//! its own; NoteCraft keeps it in its settings file with the rest.

use notecraft_store::Settings;

const MAXIMIZED_KEY: &str = "window_maximized";
const SIZE_KEY: &str = "window_size";
const POSITION_KEY: &str = "window_position";

/// The smallest window the app is laid out for; a remembered size below it is raised to it.
pub const MIN_SIZE: [f32; 2] = [820.0, 520.0];
/// No screen is this big; a remembered size or place past it is not the window's.
const LIMIT: f32 = 32_000.0;

/// The main window's place, in points, as it was left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub maximized: bool,
    pub size: Option<[f32; 2]>,
    pub position: Option<[f32; 2]>,
}

impl Place {
    /// The window as egui sees it now. A maximized window keeps the size and place it had before,
    /// so it comes back to them when it is restored.
    pub fn of(info: &egui::ViewportInfo, before: Place) -> Place {
        let maximized = info.maximized.unwrap_or(false) || info.fullscreen.unwrap_or(false);
        if maximized {
            return Place { maximized, ..before };
        }
        Place {
            maximized,
            size: info.inner_rect.map(|r| [r.width(), r.height()]).or(before.size),
            position: info.outer_rect.map(|r| [r.min.x, r.min.y]).or(before.position),
        }
    }

    /// What the settings remember, with anything out of reason left out.
    pub fn read(settings: &Settings) -> Place {
        let pair = |key: &str| {
            let text = settings.get(key)?;
            let (a, b) = text.split_once(',')?;
            let (a, b) = (a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?);
            (a.is_finite() && b.is_finite() && a.abs() < LIMIT && b.abs() < LIMIT).then_some([a, b])
        };
        Place {
            maximized: settings.get(MAXIMIZED_KEY).as_deref() == Some("true"),
            size: pair(SIZE_KEY).filter(|[w, h]| *w > 0.0 && *h > 0.0).map(|[w, h]| [w.max(MIN_SIZE[0]), h.max(MIN_SIZE[1])]),
            position: pair(POSITION_KEY),
        }
    }

    pub fn write(&self, settings: &Settings) {
        let _ = settings.set(MAXIMIZED_KEY, if self.maximized { "true" } else { "false" });
        if let Some([w, h]) = self.size {
            let _ = settings.set(SIZE_KEY, &format!("{w:.0},{h:.0}"));
        }
        if let Some([x, y]) = self.position {
            let _ = settings.set(POSITION_KEY, &format!("{x:.0},{y:.0}"));
        }
    }

    /// The window to open: `viewport` at this size and place, maximized if it was. A desktop
    /// that does not let a window choose its place (Wayland) leaves the place to itself.
    pub fn apply(&self, mut viewport: egui::ViewportBuilder) -> egui::ViewportBuilder {
        if let Some(size) = self.size {
            viewport = viewport.with_inner_size(size);
        }
        if let Some(position) = self.position {
            viewport = viewport.with_position(position);
        }
        viewport.with_maximized(self.maximized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;

    fn info(maximized: bool, outer: egui::Rect, inner: egui::Rect) -> egui::ViewportInfo {
        egui::ViewportInfo { maximized: Some(maximized), outer_rect: Some(outer), inner_rect: Some(inner), ..Default::default() }
    }

    #[test]
    fn the_window_is_remembered_and_comes_back_where_it_was() {
        let t = TempDir::new("window-place");
        let settings = Settings::at(t.path().join("settings.toml"));
        assert_eq!(Place::read(&settings), Place::default(), "nothing remembered: the usual window");
        let outer = egui::Rect::from_min_size(egui::pos2(140.0, 90.0), egui::vec2(1300.0, 900.0));
        let inner = egui::Rect::from_min_size(egui::pos2(140.0, 120.0), egui::vec2(1300.0, 870.0));
        let left = Place::of(&info(false, outer, inner), Place::default());
        left.write(&settings);
        assert_eq!(Place::read(&settings), Place { maximized: false, size: Some([1300.0, 870.0]), position: Some([140.0, 90.0]) });

        // Maximized, it keeps the size and place it is restored to.
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(2560.0, 1400.0));
        let maxed = Place::of(&info(true, screen, screen), Place::read(&settings));
        maxed.write(&settings);
        let back = Place::read(&settings);
        assert!(back.maximized, "issue #887: a maximized window opens maximized");
        assert_eq!((back.size, back.position), (Some([1300.0, 870.0]), Some([140.0, 90.0])));
    }

    #[test]
    fn a_remembered_size_out_of_reason_is_not_used() {
        let t = TempDir::new("window-place-odd");
        let settings = Settings::at(t.path().join("settings.toml"));
        settings.set(SIZE_KEY, "100,50").expect("size");
        settings.set(POSITION_KEY, "nonsense").expect("place");
        assert_eq!(Place::read(&settings).size, Some(MIN_SIZE), "too small is raised to the smallest");
        assert_eq!(Place::read(&settings).position, None);
        settings.set(SIZE_KEY, "90000,800").expect("size");
        settings.set(POSITION_KEY, "-40000,10").expect("place");
        assert_eq!((Place::read(&settings).size, Place::read(&settings).position), (None, None));
        settings.set(SIZE_KEY, "NaN,800").expect("size");
        assert_eq!(Place::read(&settings).size, None);
    }
}
