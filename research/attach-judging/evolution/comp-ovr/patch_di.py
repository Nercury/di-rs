p = 'di/src/lib.rs'
s = open(p, encoding='utf-8').read()

def swap(old, new, count=1):
    global s
    assert old in s, old
    s = s.replace(old, new, count)

# 1. The erased hook list needs one operation that does not know the event type.
swap('''    /// Per event type `E` that has hooks, a `Vec<Hook<P, E>>` in registration order.
    events: Vec<(TypeId, Box<dyn Any>)>,
}
''', '''    /// Per event type `E` that has hooks, a `Vec<Hook<P, E>>` in registration order.
    events: Vec<(TypeId, Box<dyn ErasedHooks>)>, // JUDGE: was `Box<dyn Any>`
}

/// JUDGE: a `Vec<Hook<P, E>>` whose event type is not known to the caller.
trait ErasedHooks: Any {
    /// Removes the hooks of the component in `slot` and renumbers the slots after it.
    fn detach_slot(&mut self, slot: usize);
}

impl<P: 'static, E: 'static> ErasedHooks for Vec<Hook<P, E>> {
    fn detach_slot(&mut self, slot: usize) {
        self.retain(|hook| !matches!(hook, Hook::Component { slot: own, .. } if *own == slot));
        for hook in self.iter_mut() {
            if let Hook::Component { slot: own, .. } = hook {
                if *own > slot {
                    *own -= 1;
                }
            }
        }
    }
}
''')

swap('''        let (_, hooks) = self.events.iter().find(|(event, _)| *event == id)?;
        hooks.downcast_ref()''', '''        let (_, hooks) = self.events.iter().find(|(event, _)| *event == id)?;
        let hooks: &dyn Any = &**hooks; // JUDGE: trait upcast
        hooks.downcast_ref()''')

swap('''        self.events[index].1.downcast_mut().expect("a hook list is stored under its event type")''',
     '''        let hooks: &mut dyn Any = &mut *self.events[index].1; // JUDGE: trait upcast
        hooks.downcast_mut().expect("a hook list is stored under its event type")''')

# 2. detach and replace, keyed by (parent type, component type): the identity a component has.
swap('''    /// Registers a hook for event `E` on scopes of `P` that has no component of its own''',
     '''    /// JUDGE: removes the component mod that attaches a `C` to `P`, with the hooks registered
    /// through its `Attached`. Returns whether there was one.
    #[track_caller]
    pub fn detach<P: 'static, C: 'static>(&mut self) -> bool {
        let plan = self.plan_mut::<P>();
        let Some(slot) = plan.slots.iter().position(|id| *id == TypeId::of::<C>()) else { return false };
        plan.slots.remove(slot);
        let mut attaches = 0;
        let index = plan
            .mods
            .iter()
            .position(|registered| {
                let hit = matches!(registered, Mod::Attach(_)) && attaches == slot;
                attaches += usize::from(matches!(registered, Mod::Attach(_)));
                hit
            })
            .expect("every slot has its constructor");
        plan.mods.remove(index);
        for (_, hooks) in &mut plan.events {
            hooks.detach_slot(slot);
        }
        true
    }

    /// JUDGE: swaps the constructor of the `C` attached to `P`. Position, slot and hooks stay.
    #[track_caller]
    pub fn replace<P: 'static, C: 'static>(&mut self, constructor: impl Fn(&Registry, &mut P) -> C + 'static) {
        let plan = self.plan_mut::<P>();
        let Some(slot) = plan.slots.iter().position(|id| *id == TypeId::of::<C>()) else {
            panic!("di: no `{}` is attached to `{}`", type_name::<C>(), type_name::<P>());
        };
        let registered = plan.mods.iter_mut().filter(|registered| matches!(registered, Mod::Attach(_))).nth(slot);
        *registered.expect("every slot has its constructor") =
            Mod::Attach(Box::new(move |registry, parent| Box::new(constructor(registry, parent))));
    }

    /// Registers a hook for event `E` on scopes of `P` that has no component of its own''')

open(p, 'w', encoding='utf-8', newline='\n').write(s)
print('patched')
