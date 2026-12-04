p = 'di/src/registry.rs'
s = open(p, encoding='utf-8').read()

def swap(old, new, count=1):
    global s
    assert old in s, old
    s = s.replace(old, new, count)

swap('''    /// The type of the registered function, which identifies the mod.
    id: TypeId,
    run: Run<P>,
}''', '''    /// The type of the registered function, which identifies the mod.
    id: TypeId,
    /// JUDGE: the type of the value the mod seats (`()` for a patch): a key the app can name.
    value: TypeId,
    run: Run<P>,
}''')

# patch(): value type is ()
swap('''        let id = FnId::of(&patch);
        self.add::<P>(
            id,
            Box::new(move |registry, parent| {
                patch(registry, parent);
                None
            }),
        );''', '''        let id = FnId::of(&patch);
        self.add::<P>(
            id,
            TypeId::of::<()>(),
            Box::new(move |registry, parent| {
                patch(registry, parent);
                None
            }),
        );''')

swap('''        let id = FnId::of(&constructor);
        self.add::<P>(
            id,
            Box::new(move |registry, parent| {
                let value = constructor(registry, parent);
                // An erased slot admits `()` like any other type; a seat for it would be an
                // allocation that holds nothing.
                let nothing = TypeId::of::<C>() == TypeId::of::<()>();
                if nothing { None } else { Some(M::erase(Seat::boxed(value))) }
            }),
        );
    }
''', '''        let id = FnId::of(&constructor);
        self.add::<P>(id, TypeId::of::<C>(), Self::seat(constructor));
    }

    /// JUDGE: the erased form of a constructor (was inline in `attach`).
    fn seat<P, M, C>(constructor: impl Fn(&Registry, &mut P) -> C + 'static) -> Run<P>
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<C>,
        C: 'static,
    {
        Box::new(move |registry, parent| {
            let value = constructor(registry, parent);
            let nothing = TypeId::of::<C>() == TypeId::of::<()>();
            if nothing { None } else { Some(M::erase(Seat::boxed(value))) }
        })
    }

    /// JUDGE: removes the mods of `P` that seat a `C`. Returns how many there were.
    pub fn remove<P: Host, C: 'static>(&mut self) -> usize {
        let Some(recipe) = self.recipes.get_mut(&TypeId::of::<P>()) else { return 0 };
        let steps: &mut Vec<Step<P>> = recipe.downcast_mut().expect("a recipe is keyed by its parent type");
        let before = steps.len();
        steps.retain(|step| step.value != TypeId::of::<C>());
        before - steps.len()
    }

    /// JUDGE: puts another constructor in the place of the mod of `P` that seats a `C`. The new
    /// value may be of another type, as long as the parent's contract admits it.
    #[track_caller]
    pub fn replace<P, M, C, N>(&mut self, constructor: impl Fn(&Registry, &mut P) -> N + 'static)
    where
        P: Host<Mod = M>,
        M: ?Sized + Admits<N>,
        C: 'static,
        N: 'static,
    {
        let id = FnId::of(&constructor);
        let steps: Option<&mut Vec<Step<P>>> =
            self.recipes.get_mut(&TypeId::of::<P>()).and_then(|recipe| recipe.downcast_mut());
        let step = steps.and_then(|steps| steps.iter_mut().find(|step| step.value == TypeId::of::<C>()));
        let Some(step) = step else {
            panic!("di: no mod of `{}` seats a `{}`", type_name::<P>(), type_name::<C>());
        };
        *step = Step { id: id.type_id, value: TypeId::of::<N>(), run: Self::seat(constructor) };
    }
''')

swap('''    fn add<P: Host>(&mut self, id: FnId, run: Run<P>) {''', '''    fn add<P: Host>(&mut self, id: FnId, value: TypeId, run: Run<P>) {''')
swap('''        steps.push(Step { id: id.type_id, run });''', '''        steps.push(Step { id: id.type_id, value, run });''')
open(p, 'w', encoding='utf-8', newline='\n').write(s)
print('patched')
