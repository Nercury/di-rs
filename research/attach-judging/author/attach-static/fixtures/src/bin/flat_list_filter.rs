//! Why mods are grouped into their parent's slot when they register, instead of kept in one flat
//! list that is filtered per parent.
//!
//! Rejected: "apply every mod of `Window` in this flat list". Each element is either taken (it
//! must be a mod of the parent) or skipped (always allowed), with the choice inferred. Without
//! negative reasoning nothing forces `Take` over `Skip`, so several selections satisfy the bound.
//! Control: the selection is written out, which shows that the encoding itself works.

struct Window {
    dark: bool,
}
struct StatusBar;

trait ModOf<P> {
    fn patch(&self, parent: &mut P);
}

struct Theme;
struct Clock;

impl ModOf<Window> for Theme {
    fn patch(&self, window: &mut Window) {
        window.dark = true;
    }
}

impl ModOf<StatusBar> for Clock {
    fn patch(&self, _bar: &mut StatusBar) {}
}

struct Take;
struct Skip;

/// A flat list of mods of any parents: applies the ones selected by `W` to a `P`.
trait EveryModOf<P, W> {
    fn patch_all(&self, parent: &mut P);
}

impl<P> EveryModOf<P, ()> for () {
    fn patch_all(&self, _parent: &mut P) {}
}

impl<P, M: ModOf<P>, Rest: EveryModOf<P, W>, W> EveryModOf<P, (Take, W)> for (M, Rest) {
    fn patch_all(&self, parent: &mut P) {
        self.1.patch_all(parent);
        self.0.patch(parent);
    }
}

impl<P, M, Rest: EveryModOf<P, W>, W> EveryModOf<P, (Skip, W)> for (M, Rest) {
    fn patch_all(&self, parent: &mut P) {
        self.1.patch_all(parent);
    }
}

fn main() {
    let mods = (Theme, (Clock, ()));
    let mut window = Window { dark: false };

    #[cfg(not(feature = "control"))]
    mods.patch_all(&mut window);
    #[cfg(feature = "control")]
    EveryModOf::<Window, (Take, (Skip, ()))>::patch_all(&mods, &mut window);

    assert!(window.dark);
    let _ = StatusBar;
}
