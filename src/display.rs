//! The display sleeps: backlight off after a while without playback, on
//! again when something plays or someone touches the kiosk (README,
//! "Display schlafen").
//!
//! The decision is plain logic with time passed in (`Sleep`), like the state
//! machine. Switching the light is one write to `brightness` in
//! `/sys/class/backlight/<name>/`, which Raspberry Pi OS makes writable for
//! the group `video`. 0 is dark; the touch screen keeps working.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use log::{info, warn};

/// When the display goes dark. `after` of zero: never.
#[derive(Debug)]
pub struct Sleep {
    after: Duration,
    last_active: Instant,
    asleep: bool,
}

impl Sleep {
    pub fn new(now: Instant, after: Duration) -> Self {
        Sleep {
            after,
            last_active: now,
            asleep: false,
        }
    }

    pub fn asleep(&self) -> bool {
        self.asleep
    }

    /// Looks at the time and at whether something plays. Returns the new
    /// state when it changes: `Some(true)` to go dark, `Some(false)` to wake.
    pub fn update(&mut self, now: Instant, playing: bool) -> Option<bool> {
        if playing {
            self.last_active = now;
            return self.set(false);
        }
        if !self.after.is_zero() && now.duration_since(self.last_active) >= self.after {
            return self.set(true);
        }
        None
    }

    /// A touch on the kiosk: wake, and count as activity.
    pub fn wake(&mut self, now: Instant) -> Option<bool> {
        self.last_active = now;
        self.set(false)
    }

    /// When the display will go dark if nothing happens.
    pub fn deadline(&self, playing: bool) -> Option<Instant> {
        (!playing && !self.asleep && !self.after.is_zero()).then(|| self.last_active + self.after)
    }

    fn set(&mut self, asleep: bool) -> Option<bool> {
        (self.asleep != asleep).then(|| {
            self.asleep = asleep;
            asleep
        })
    }
}

/// The backlight in sysfs.
#[derive(Debug, Clone)]
pub struct Backlight {
    dir: PathBuf,
    max: String,
}

impl Backlight {
    /// `name` from the configuration; "auto" takes the first one there is.
    /// `None` without a display (the VM) or when it cannot be written.
    pub fn find(name: &str) -> Option<Backlight> {
        let base = Path::new("/sys/class/backlight");
        let dir = if name == "auto" {
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(base)
                .ok()?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .collect();
            dirs.sort();
            dirs.into_iter().next()?
        } else {
            base.join(name)
        };
        let max = std::fs::read_to_string(dir.join("max_brightness")).ok()?;
        let backlight = Backlight {
            dir,
            max: max.trim().to_string(),
        };
        // On at start, also after a restart of the core while it was dark.
        match backlight.write(&backlight.max) {
            Ok(()) => {
                info!("display: backlight {}", backlight.dir.display());
                Some(backlight)
            }
            Err(e) => {
                warn!("display: {e}; the display will not sleep");
                None
            }
        }
    }

    pub fn set(&self, asleep: bool) {
        let value = if asleep { "0" } else { self.max.as_str() };
        match self.write(value) {
            Ok(()) => info!("display: {}", if asleep { "dark" } else { "on" }),
            Err(e) => warn!("display: {e}"),
        }
    }

    fn write(&self, value: &str) -> Result<(), String> {
        let path = self.dir.join("brightness");
        std::fs::write(&path, value).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    #[test]
    fn dark_after_the_time_without_playback() {
        let t0 = Instant::now();
        let mut s = Sleep::new(t0, 5 * MIN);
        assert_eq!(s.deadline(false), Some(t0 + 5 * MIN));
        assert_eq!(s.update(t0 + 4 * MIN, false), None);
        assert_eq!(s.update(t0 + 5 * MIN, false), Some(true));
        assert!(s.asleep());
        assert_eq!(s.update(t0 + 6 * MIN, false), None);
        assert_eq!(s.deadline(false), None);
    }

    #[test]
    fn playback_keeps_it_on_and_wakes_it() {
        let t0 = Instant::now();
        let mut s = Sleep::new(t0, 5 * MIN);
        // Playing for ten minutes: never dark, no deadline.
        assert_eq!(s.update(t0 + 10 * MIN, true), None);
        assert_eq!(s.deadline(true), None);
        // Stopped: the time counts from the end of playback.
        assert_eq!(s.update(t0 + 14 * MIN, false), None);
        assert_eq!(s.update(t0 + 15 * MIN, false), Some(true));
        assert_eq!(s.update(t0 + 16 * MIN, true), Some(false));
    }

    #[test]
    fn a_touch_wakes_and_counts_as_activity() {
        let t0 = Instant::now();
        let mut s = Sleep::new(t0, 5 * MIN);
        assert_eq!(s.update(t0 + 5 * MIN, false), Some(true));
        assert_eq!(s.wake(t0 + 6 * MIN), Some(false));
        assert_eq!(s.deadline(false), Some(t0 + 11 * MIN));
        // Touching while awake only moves the deadline.
        assert_eq!(s.wake(t0 + 8 * MIN), None);
        assert_eq!(s.update(t0 + 12 * MIN, false), None);
        assert_eq!(s.update(t0 + 13 * MIN, false), Some(true));
    }

    #[test]
    fn zero_means_never() {
        let t0 = Instant::now();
        let mut s = Sleep::new(t0, Duration::ZERO);
        assert_eq!(s.update(t0 + 600 * MIN, false), None);
        assert_eq!(s.deadline(false), None);
    }
}
