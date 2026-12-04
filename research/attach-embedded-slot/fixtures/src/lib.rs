//! What must not compile in the embedded-slot build, each case next to a control that does.
//!
//! Every module makes one claim. Without features the crate compiles: that is the control. With
//! the feature named after a module, that module holds the rejected code instead, and
//! `cargo +stable check -p fixtures --lib --features <module>` fails with the error the runner
//! (`src/main.rs`) expects and prints.

#![forbid(unsafe_code)]

/// A value whose type does not implement the parent's contract cannot be attached to it.
pub mod not_a_mod {
    use di::Registry;
    use editor_core::Window;

    pub struct Gadget;

    #[cfg(not(feature = "not_a_mod"))]
    impl editor_core::WindowMod for Gadget {}

    pub fn register(registry: &mut Registry) {
        registry.attach(|_, _: &mut Window| Gadget);
    }
}

/// A trait is a contract only once `di::contract!` has said so next to it.
pub mod undeclared_contract {
    use std::any::Any;

    use di::{Host, Registry, Slot};

    pub trait Plugin: Any {}

    #[cfg(not(feature = "undeclared_contract"))]
    di::contract!(Plugin);

    pub struct Parent {
        mods: Slot<dyn Plugin>,
    }

    impl Host for Parent {
        type Mod = dyn Plugin;

        fn slot(&mut self) -> &mut Slot<dyn Plugin> {
            &mut self.mods
        }
    }

    pub struct Gadget;

    impl Plugin for Gadget {}

    pub fn register(registry: &mut Registry) {
        registry.attach(|_, _: &mut Parent| Gadget);
    }
}

/// A parent's method cannot hand the whole parent to a mod while it iterates its own slot: the
/// parent is either split into the slot and the fields beside it, or lent with `Slot::lend`.
pub mod whole_parent {
    use std::any::Any;

    use di::{Host, Slot};

    pub trait Poke: Any {
        fn poke(&mut self, parent: &mut Parent);
    }

    di::contract!(Poke);

    pub struct Parent {
        mods: Slot<dyn Poke>,
        pub pokes: u32,
    }

    impl Host for Parent {
        type Mod = dyn Poke;

        fn slot(&mut self) -> &mut Slot<dyn Poke> {
            &mut self.mods
        }
    }

    impl Parent {
        #[cfg(feature = "whole_parent")]
        pub fn poke_all(&mut self) {
            for m in self.mods.iter_mut() {
                m.poke(self);
            }
        }

        #[cfg(not(feature = "whole_parent"))]
        pub fn poke_all(&mut self) {
            Slot::lend(self, |m, parent| m.poke(parent));
        }
    }
}

/// A slot cannot be made outside the registry, so a parent cannot exist without having been
/// built by one.
pub mod forged_slot {
    use di::{Host, Registry, Slot};

    pub struct Parent {
        mods: Slot,
    }

    impl Host for Parent {
        type Mod = dyn std::any::Any;

        fn slot(&mut self) -> &mut Slot {
            &mut self.mods
        }
    }

    #[cfg(feature = "forged_slot")]
    pub fn make(_registry: &Registry) -> Parent {
        Parent { mods: Slot::new() }
    }

    #[cfg(not(feature = "forged_slot"))]
    pub fn make(registry: &Registry) -> Parent {
        registry.build(|mods| Parent { mods })
    }
}

/// A mod cannot be registered for a type that has no slot; `Hosted` gives it one.
pub mod slotless_parent {
    use di::Registry;

    #[cfg(feature = "slotless_parent")]
    pub fn register(registry: &mut Registry) {
        registry.patch(|_, text: &mut String| text.push('!'));
    }

    #[cfg(not(feature = "slotless_parent"))]
    pub fn register(registry: &mut Registry) {
        registry.patch(|_, text: &mut di::Hosted<String>| text.push('!'));
    }
}

/// A parent can go to another thread only if its contract says that its mods can.
pub mod not_send {
    use std::any::Any;

    use di::Slot;

    /// A contract that requires `Send`.
    pub trait Job: Any + Send {}

    /// A contract that does not.
    pub trait Chore: Any {}

    pub struct Worker {
        pub mods: Slot<dyn Job>,
    }

    pub struct Homebody {
        pub mods: Slot<dyn Chore>,
    }

    fn assert_send<T: Send>() {}

    #[cfg(feature = "not_send")]
    pub fn check() {
        assert_send::<Homebody>();
    }

    #[cfg(not(feature = "not_send"))]
    pub fn check() {
        assert_send::<Worker>();
    }
}
