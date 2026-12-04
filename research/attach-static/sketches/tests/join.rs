//! Several parents ("a join"), for the one case the static design can express as it is: both
//! parents ride along with the same owner. The join is then a mod of that owner that is registered
//! after both and sees the children attached before it. Its child sits in front of both in the
//! owner's list of children, so it is dropped before either, and nothing is counted or locked.
//!
//! The change this needs in `di` is sketched on a bare mod list: `attach` also receives the
//! earlier children, and a mod bounds that list by the siblings it needs.
//!
//! Left open, and the hard part: two parents that are created and dropped independently, owned by
//! unrelated code, have no common owner to hold the join's child. That needs a table of live
//! instances and a `Drop` that updates it, which is run-time state the static design does not
//! have; composing statically only decides at compile time which parent types take part.

use std::cell::RefCell;
use std::rc::Rc;

use di::Find;

type Log = Rc<RefCell<Vec<String>>>;

/// A mod that sees the children attached before it.
trait ModWithSiblings<P, Earlier, I> {
    type Child;
    fn attach(&self, parent: &mut P, earlier: &Earlier) -> Self::Child;
}

trait ModsWithSiblings<P, I> {
    type Children;
    fn attach(&self, parent: &mut P) -> Self::Children;
}

impl<P> ModsWithSiblings<P, ()> for () {
    type Children = ();

    fn attach(&self, _parent: &mut P) {}
}

impl<P, M, Earlier, IM, IE> ModsWithSiblings<P, (IM, IE)> for (M, Earlier)
where
    Earlier: ModsWithSiblings<P, IE>,
    M: ModWithSiblings<P, Earlier::Children, IM>,
{
    type Children = (M::Child, Earlier::Children);

    fn attach(&self, parent: &mut P) -> Self::Children {
        let earlier = self.1.attach(parent);
        let child = self.0.attach(parent, &earlier);
        (child, earlier)
    }
}

struct Room;

/// The two "parents" of the join: both ride along with a room.
struct Player {
    volume: u32,
    log: Log,
}

struct Screen {
    width: u32,
    log: Log,
}

/// The join's child: exists while the room has both a player and a screen.
struct Subtitles {
    summary: String,
    log: Log,
}

macro_rules! log_drop {
    ($type:ty, $label:literal) => {
        impl Drop for $type {
            fn drop(&mut self) {
                self.log.borrow_mut().push($label.to_string());
            }
        }
    };
}
log_drop!(Player, "player");
log_drop!(Screen, "screen");
log_drop!(Subtitles, "subtitles");

struct AddPlayer(Log);
struct AddScreen(Log);
struct JoinPlayerAndScreen(Log);

impl<Earlier> ModWithSiblings<Room, Earlier, ()> for AddPlayer {
    type Child = Player;

    fn attach(&self, _room: &mut Room, _earlier: &Earlier) -> Player {
        Player { volume: 7, log: self.0.clone() }
    }
}

impl<Earlier> ModWithSiblings<Room, Earlier, ()> for AddScreen {
    type Child = Screen;

    fn attach(&self, _room: &mut Room, _earlier: &Earlier) -> Screen {
        Screen { width: 1920, log: self.0.clone() }
    }
}

/// Requires a `Player` and a `Screen` among the earlier children; `I` and `J` are the indexes of
/// the two lookups.
impl<Earlier, I, J> ModWithSiblings<Room, Earlier, (I, J)> for JoinPlayerAndScreen
where
    Earlier: Find<Player, I> + Find<Screen, J>,
{
    type Child = Subtitles;

    fn attach(&self, _room: &mut Room, earlier: &Earlier) -> Subtitles {
        let player: &Player = earlier.find();
        let screen: &Screen = earlier.find();
        Subtitles { summary: format!("volume {} on {} px", player.volume, screen.width), log: self.0.clone() }
    }
}

#[test]
fn a_join_of_two_siblings_is_a_mod_of_their_owner() {
    let log = Log::default();
    // Registration order: player, screen, join.
    let mods = (JoinPlayerAndScreen(log.clone()), (AddScreen(log.clone()), (AddPlayer(log.clone()), ())));

    let children = mods.attach(&mut Room);
    assert_eq!(children.0.summary, "volume 7 on 1920 px");
    drop(children);
    assert_eq!(*log.borrow(), ["subtitles", "screen", "player"]);
}
