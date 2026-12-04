//! Wrong turn: the mod's sink is an `Rc<RefCell<..>>`, captured by the registered constructor.
//! What does the compiler say, and does it lead to the fix (Arc + lock, or plain data)?
use std::cell::RefCell;
use std::rc::Rc;

use di::Builder;
use wrong_turns::Window;

struct Recorder {
    sink: Rc<RefCell<Vec<String>>>,
}

fn main() {
    let sink = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut builder = Builder::new();
    let for_mod = Rc::clone(&sink);
    builder.attach(move |_, _: &mut Window| Recorder {
        sink: Rc::clone(&for_mod),
    });
    let _registry = builder.build();
}
