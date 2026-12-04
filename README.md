# di

Mods that ride along with a parent value and die with it.

`di` is for programs that are put together from crates the way an application is put together
from plugins:

- A **base crate** defines a type, say `Window`, as plain data. It does not know its mods and
  holds nothing of them.
- A **mod crate** exports a plugin, a type of its own, that registers a constructor for
  `Window`. Whenever a window is created through the registry, the constructor runs. It may
  patch the window. What it returns, the child, rides along with the window, takes part in the
  window's events and is dropped right before the window. A constructor may also fail, or be
  async; the registry, the builder and the context look the same either way.
- The **main crate** adds the plugin of every mod and then locks: the `Builder` checks what the
  plugins declared and turns into a `Registry`, which has no method that registers. One
  registry serves every thread of the program, each with windows of its own. For that, the
  closures a mod registers are `Send + Sync`: they cannot capture an `Rc`. Windows and children
  can be anything but a `Result` or a future, which a constructor that fails or is async
  returns, and which does not compile as a child.

The crate has no dependencies and no `unsafe`. Its declared minimum is Rust 1.100, the version
it is tested with.

## Example

```rust
use di::{Builder, Cx, Event, EventMut, Plugin, Scope};

// The base crate: plain data, two events, and the behaviour that emits them.
struct Window { title: String, size: (u32, u32), dark: bool }

struct Resized;
impl EventMut for Resized {
    type Parent = Window;
    type Args<'a> = (u32, u32);
}

struct Render;
impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

fn resize(window: &mut Scope<Window>, cx: Cx<'_>, width: u32, height: u32) {
    window.size = (width, height);
    cx.emit_mut::<Resized>(window, &mut (width, height));
}

fn render(window: &Scope<Window>, cx: Cx<'_>) -> String {
    let mut out = format!("{} {}x{}", window.title, window.size.0, window.size.1);
    cx.emit::<Render>(window, &mut &mut out);
    out
}

// A mod crate: a plugin that registers a patch, and a child with two hooks. Its state is a
// plain field.
struct Logger { resizes: u32 }

pub struct LoggerPlugin;

impl Plugin for LoggerPlugin {
    fn register(self, builder: &mut Builder) {
        builder.attach(|_, window: &mut Window| window.dark = true);
        builder
            .attach(|_, _: &mut Window| Logger { resizes: 0 })
            .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
            .on::<Render>(|_, _, logger, out| out.push_str(&format!(" resizes={}", logger.resizes)));
    }
}

// The main crate: add the plugins, lock, create.
let mut builder = Builder::new();
builder.add(LoggerPlugin);
let registry = builder.build();
let cx = registry.cx();

let mut window = cx.create(Window { title: "main".to_string(), size: (800, 600), dark: false });
assert!(window.dark);
resize(&mut window, cx, 640, 480);
assert_eq!(render(&window, cx), "main 640x480 resizes=1");
assert_eq!(Scope::child::<Logger>(&window).map(|logger| logger.resizes), Some(1));
// Dropping the window's scope drops the logger, then the window.
```

A plugin without fields, like this one, registers once however often it is added, so a crate
that builds on it adds it itself. A plugin with fields is configuration: a crate that needs it
declares that with `builder.require::<P>()`, and `build()` reports every missing, disabled or
misdeclared plugin in one list. The app can `disable` a plugin or `replace` it with another.

A constructor that can fail is registered with `try_attach` and its parent created with
`cx.try_create`, which returns a `di::Error` that names the parent, the mod, where it was
registered and by which plugin; `attach_async` and `cx.create_async` do the same for async
constructors. `cx.create` of a type with such a mod panics before any mod runs, naming the
create to use.

[`examples/editor.rs`](examples/editor.rs) is the same at full size, with every crate as a
module of one file: a base crate, a mod that patches, a mod with state, a mod whose child is a
parent itself, a mod of that child, and the main crate. `cargo run --example editor` prints the
window rendered before and after two resizes, and then what is dropped, in order:

```text
main 800x600 dark resizes=0 status[clock]
main 640x480 dark resizes=2 status[clock]
clock dropped
statusbar dropped
logger: closed after 2 resizes
window dropped
```

The crate documentation (`cargo doc --open`) lists what is guaranteed, what is not checked, what
each of the three kinds of crate has to know, and what everything costs.

## Status

The crate is being rebuilt, one problem at a time; [`plans/di-core.md`](plans/di-core.md) has
the plan. Version 0.3 replaces 0.2 entirely. It holds a mod attached to one parent, registered
through plugin types, with constructors that may be synchronous or async and may fail. The
steps after it (a mod with several parents, dependencies other than the parent, and others) are
not built, and the API will change as they arrive.

## License

Licensed under either of

 * Apache License, Version 2.0, ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
