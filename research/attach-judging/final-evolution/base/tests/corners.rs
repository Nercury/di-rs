//! Properties of the UNCHANGED di of research/attach that later steps run into.

use std::cell::RefCell;
use std::rc::Rc;

use di::{Builder, Cx, Event, EventMut, Scope};

/// K1. A scope's own methods hide the parent's methods of the same name, and the parent is any
/// `'static` type. Where the signatures agree nothing tells: `child_count()` of a tree node
/// answers for the mods. Every method a later step adds to `Scope` (the patched copies here add
/// `emit_async`; a join would add more) can do this to code that compiled and worked before.
#[test]
fn k1_a_scope_method_answers_instead_of_the_parents() {
    struct TreeNode {
        children: Vec<u32>,
    }
    impl TreeNode {
        fn child_count(&self) -> usize {
            self.children.len()
        }
    }

    let registry = Builder::new().build();
    let node: Scope<TreeNode> = registry.cx().create(TreeNode { children: vec![1, 2, 3] });
    let through_the_scope = node.child_count();
    let of_the_parent = (*node).child_count();
    println!("K1 attach: scope.child_count() = {through_the_scope}, the tree node's own = {of_the_parent}");
    assert_eq!((through_the_scope, of_the_parent), (0, 3));
}

/// K2. Nothing can be emitted when a scope is dropped: an emit needs a `Cx`, and neither the
/// scope nor a child holds one (a child is `'static`, a `Cx` borrows the registry). A mod learns
/// that its parent dies through its own child's `Drop`, which sees the child alone. Teardown
/// that needs the parent or other mods is an event the holder emits before dropping.
#[test]
fn k2_teardown_that_needs_the_parent_is_an_explicit_event() {
    struct Session {
        user: &'static str,
    }
    enum Closing {}
    impl EventMut for Closing {
        type Parent = Session;
        type Args<'a> = ();
    }
    struct Audit(Rc<RefCell<Vec<String>>>);
    impl Drop for Audit {
        fn drop(&mut self) {
            // No parent here: the line cannot say whose session ended.
            self.0.borrow_mut().push("audit dropped".to_string());
        }
    }

    let trail = Rc::new(RefCell::new(Vec::new()));
    let mut builder = Builder::new();
    let for_mod = trail.clone();
    builder.attach(move |_, _: &mut Session| Audit(for_mod.clone())).on_mut::<Closing>(|_, session, audit, ()| {
        audit.0.borrow_mut().push(format!("{} logged out", session.user));
    });
    let registry = builder.build();
    let cx = registry.cx();

    drop(cx.create(Session { user: "ann" }));
    assert_eq!(*trail.borrow(), ["audit dropped"], "dropped without the event: the hook never ran");
    trail.borrow_mut().clear();

    let mut session = cx.create(Session { user: "bob" });
    session.emit_mut::<Closing>(cx, &mut ());
    drop(session);
    assert_eq!(*trail.borrow(), ["bob logged out", "audit dropped"]);
}

/// K3. A constructor gets the parent and nothing else of the scope: it cannot see the children
/// attached before it, and a hook is lent its own child only. A mod that needs another mod's
/// value reaches it through the parent's data or through event arguments. (The copy in ../deps
/// adds both: siblings lent to a constructor, and values the registry owns lent through `Cx`.)
#[test]
fn k3_a_mod_reaches_another_mods_value_only_through_the_parent_or_the_arguments() {
    struct Editor {
        /// What the first mod publishes for the others, in the parent.
        font_size: Option<u32>,
    }
    struct Fonts {
        size: u32,
    }
    struct Ruler {
        tick: u32,
    }
    /// An event whose arguments carry one mod's value to the hooks after it.
    enum Layout {}
    impl Event for Layout {
        type Parent = Editor;
        type Args<'a> = LayoutArgs;
    }
    #[derive(Default)]
    struct LayoutArgs {
        font_size: Option<u32>,
        lines: Vec<String>,
    }

    let mut builder = Builder::new();
    builder
        .attach(|_, editor: &mut Editor| {
            editor.font_size = Some(12);
            Fonts { size: 12 }
        })
        .on::<Layout>(|_, _, fonts, layout| layout.font_size = Some(fonts.size));
    builder
        .attach(|_, editor: &mut Editor| Ruler { tick: editor.font_size.expect("mod-fonts registers first") * 2 })
        .on::<Layout>(|_, _, ruler, layout| {
        layout.lines.push(format!("tick {} at font {:?}", ruler.tick, layout.font_size));
    });
    let registry = builder.build();
    let cx = registry.cx();
    let editor = cx.create(Editor { font_size: None });
    let mut layout = LayoutArgs::default();
    editor.emit::<Layout>(cx, &mut layout);
    assert_eq!(layout.lines, ["tick 24 at font Some(12)"]);
}

/// K4. With a leaked registry the context is `Cx<'static>`: `Copy` and `'static`, so it can be
/// captured by anything that is created after the lock, a callback for example. It cannot be
/// captured by a registered constructor or hook, which exist before the registry does; those
/// get a `Cx` whose lifetime they cannot name (fixture `islands_worker_from_cx`).
#[test]
fn k4_a_static_context_can_be_kept_by_what_is_made_after_the_lock() {
    struct Button {
        clicks: u32,
    }
    enum Clicked {}
    impl EventMut for Clicked {
        type Parent = Button;
        type Args<'a> = ();
    }
    let mut builder = Builder::new();
    builder.on_mut::<Clicked>(|_, button, ()| button.clicks += 1);
    let registry: &'static di::Registry = Box::leak(Box::new(builder.build()));
    let cx: Cx<'static> = registry.cx();

    let button = Rc::new(RefCell::new(cx.create(Button { clicks: 0 })));
    let on_click: Box<dyn Fn()> = {
        let button = button.clone();
        Box::new(move || button.borrow_mut().emit_mut::<Clicked>(cx, &mut ()))
    };
    on_click();
    on_click();
    assert_eq!(button.borrow().clicks, 2);
}
