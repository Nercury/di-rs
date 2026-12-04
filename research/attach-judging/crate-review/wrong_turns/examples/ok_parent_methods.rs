//! Decision 2: nothing callable as `scope.method(..)` except what `Deref` gives. A parent type
//! that has a method for every name `di` uses: each call on the scope has to reach the parent.
//! Has to compile and run.
use di::{Builder, Scope};

#[derive(Debug, Default)]
struct Greedy {
    calls: Vec<&'static str>,
}

macro_rules! named {
    ($($name:ident),+) => {
        impl Greedy {
            $(fn $name(&mut self) -> &'static str {
                self.calls.push(stringify!($name));
                stringify!($name)
            })+
        }
    };
}

// Every name of `Scope`, `Children`, `Cx`, `Builder`, `Attached` and `Registry`, and the fields.
named!(
    child,
    child_mut,
    child_count,
    parts,
    into_parent,
    get,
    get_mut,
    len,
    is_empty,
    create,
    emit,
    emit_mut,
    depth,
    attach,
    on,
    on_mut,
    max_depth,
    build,
    cx,
    parent,
    children,
    new
);

fn main() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Greedy| 7u8);
    let registry = builder.build();
    let mut scope = registry.cx().create(Greedy::default());

    assert_eq!(scope.child(), "child");
    assert_eq!(scope.child_mut(), "child_mut");
    assert_eq!(scope.child_count(), "child_count");
    assert_eq!(scope.parts(), "parts");
    assert_eq!(scope.into_parent(), "into_parent");
    assert_eq!(scope.get(), "get");
    assert_eq!(scope.get_mut(), "get_mut");
    assert_eq!(scope.len(), "len");
    assert_eq!(scope.is_empty(), "is_empty");
    assert_eq!(scope.create(), "create");
    assert_eq!(scope.emit(), "emit");
    assert_eq!(scope.emit_mut(), "emit_mut");
    assert_eq!(scope.depth(), "depth");
    assert_eq!(scope.attach(), "attach");
    assert_eq!(scope.on(), "on");
    assert_eq!(scope.on_mut(), "on_mut");
    assert_eq!(scope.max_depth(), "max_depth");
    assert_eq!(scope.build(), "build");
    assert_eq!(scope.cx(), "cx");
    assert_eq!(scope.parent(), "parent");
    assert_eq!(scope.children(), "children");
    assert_eq!(scope.new(), "new");
    assert_eq!(scope.calls.len(), 22);

    // The scope's own operations are still there, as associated functions.
    assert_eq!(Scope::child::<u8>(&scope), Some(&7));
    assert_eq!(Scope::child_count(&scope), 1);

    // The same rule gives `clone`: a scope is not `Clone`, so the call reaches the parent and
    // returns a bare parent: a copy of the parent as the mods patched it, without children.
    let mut builder = Builder::new();
    builder.attach(|_, text: &mut String| {
        text.push('!');
        text.len()
    });
    let registry = builder.build();
    let text = registry.cx().create(String::from("four"));
    let copy: String = text.clone();
    assert_eq!((copy.as_str(), Scope::child_count(&text)), ("four!", 1));

    // What a scope does answer itself: the traits it implements, as `Rc` and `Box` do.
    // `Debug` is not transparent: it prints the scope, not the parent.
    let shown = format!("{scope:?}");
    assert!(shown.starts_with("Scope { parent: Greedy {"), "{shown}");
    println!("ok: {shown}");
}
