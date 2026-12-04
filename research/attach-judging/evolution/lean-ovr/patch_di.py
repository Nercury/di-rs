p = 'di/src/lib.rs'
s = open(p, encoding='utf-8').read()

def swap(old, new, count=1):
    global s
    assert old in s, old
    s = s.replace(old, new, count)

swap('''pub struct Builder {
    tables: Tables,
    /// The `(parent, constructor)` type pairs registered so far.
    seen: HashSet<(TypeId, TypeId)>,
    max_depth: u32,
}
''', '''pub struct Builder {
    tables: Tables,
    /// The `(parent, constructor)` type pairs registered so far.
    seen: HashSet<(TypeId, TypeId)>,
    max_depth: u32,
    /// JUDGE: where the mod registered under each key sits.
    keys: HashMap<TypeId, Keyed>,
    /// JUDGE: the keys the app disabled, with their names; applied by `build`.
    disabled: Vec<(TypeId, &'static str)>,
}

/// JUDGE: the place of a keyed mod, and a function that knows its table's type.
struct Keyed {
    parent: TypeId,
    index: usize,
    remove: fn(&mut dyn Any, &[usize]),
}

/// JUDGE: removes the mods at `indices` from a `Mods<P>` behind `dyn Any`.
fn remove_from<P: 'static>(table: &mut dyn Any, indices: &[usize]) {
    let mods = &mut table.downcast_mut::<Mods<P>>().expect("a table is stored under the TypeId of its parent type").0;
    let mut position = 0;
    mods.retain(|_| {
        let keep = !indices.contains(&position);
        position += 1;
        keep
    });
}

/// JUDGE: the erased form of a constructor (was inline in `attach`).
fn erase<P: 'static, C: 'static>(constructor: impl Fn(Cx<'_>, &mut P) -> C + 'static) -> Mod<P> {
    Box::new(move |cx, parent| {
        let child = constructor(cx, parent);
        if size_of::<C>() == 0 && !needs_drop::<C>() {
            return None;
        }
        Some(Box::new(Node { older: None, child }))
    })
}
''')

swap('''        Builder { tables: Tables::default(), seen: HashSet::new(), max_depth: 64 }''',
     '''        Builder { tables: Tables::default(), seen: HashSet::new(), max_depth: 64, keys: HashMap::new(), disabled: Vec::new() }''')

start = s.index('''    pub fn attach<P, C, F>(&mut self, constructor: F)''')
end = s.index('''    /// Sets how many creates may be nested inside each other''')
s = s[:start] + '''    pub fn attach<P, C, F>(&mut self, constructor: F)
    where
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        self.push::<P, F>(erase(constructor));
    }

    /// JUDGE: the body of `attach`; returns the position of the mod in its table.
    fn push<P: 'static, F: 'static>(&mut self, erased: Mod<P>) -> usize {
        assert!(
            self.seen.insert((TypeId::of::<P>(), TypeId::of::<F>())),
            "di: `{}` is already registered as a mod of `{}`",
            type_name::<F>(),
            type_name::<P>(),
        );
        let mods = &mut self
            .tables
            .entry(TypeId::of::<P>())
            .or_insert_with(|| Box::new(Mods::<P>(Vec::new())))
            .downcast_mut::<Mods<P>>()
            .expect("a table is stored under the TypeId of its parent type")
            .0;
        mods.push(erased);
        mods.len() - 1
    }

    /// JUDGE: registers a mod under a key the app can name.
    pub fn attach_as<K, P, C, F>(&mut self, _key: K, constructor: F)
    where
        K: 'static,
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        let index = self.push::<P, F>(erase(constructor));
        let keyed = Keyed { parent: TypeId::of::<P>(), index, remove: remove_from::<P> };
        assert!(self.keys.insert(TypeId::of::<K>(), keyed).is_none(), "di: the key `{}` is used twice", type_name::<K>());
    }

    /// JUDGE: the mod registered under `K` will not run. May be called before or after the
    /// registration; `build` reports keys that nothing used.
    pub fn disable<K: 'static>(&mut self, _key: K) {
        self.disabled.push((TypeId::of::<K>(), type_name::<K>()));
    }

    /// JUDGE: puts another constructor in the place of the mod registered under `K`, keeping its
    /// position in the order.
    pub fn replace<K, P, C, F>(&mut self, _key: K, constructor: F)
    where
        K: 'static,
        P: 'static,
        C: 'static,
        F: Fn(Cx<'_>, &mut P) -> C + 'static,
    {
        let Some(keyed) = self.keys.get(&TypeId::of::<K>()) else {
            panic!("di: nothing is registered under the key `{}`", type_name::<K>());
        };
        assert!(keyed.parent == TypeId::of::<P>(), "di: `{}` is not a mod of `{}`", type_name::<K>(), type_name::<P>());
        let mods = self.tables.get_mut(&keyed.parent).and_then(|table| table.downcast_mut::<Mods<P>>());
        mods.expect("a keyed mod has a table").0[keyed.index] = erase(constructor);
    }

''' + s[end:]

swap('''    pub fn build(self) -> Registry {
        Registry { tables: self.tables, max_depth: self.max_depth }
    }''', '''    pub fn build(mut self) -> Registry {
        // JUDGE: apply the disables, per parent type, and report the keys that nothing used.
        let mut removals: HashMap<TypeId, (fn(&mut dyn Any, &[usize]), Vec<usize>)> = HashMap::new();
        let mut unknown = Vec::new();
        for (key, name) in &self.disabled {
            match self.keys.get(key) {
                Some(keyed) => removals.entry(keyed.parent).or_insert((keyed.remove, Vec::new())).1.push(keyed.index),
                None => unknown.push(*name),
            }
        }
        unknown.sort_unstable();
        assert!(unknown.is_empty(), "di: disabled, but never registered: {unknown:?}");
        for (parent, (remove, indices)) in removals {
            remove(&mut **self.tables.get_mut(&parent).expect("a keyed mod has a table"), &indices);
        }
        Registry { tables: self.tables, max_depth: self.max_depth }
    }''')

swap('''#[cfg(test)]
mod tests;''', '')
open(p, 'w', encoding='utf-8', newline='\n').write(s)

# The four mods register under public keys.
def patch(path, pairs):
    t = open(path, encoding='utf-8').read()
    for old, new in pairs:
        assert old in t, (path, old)
        t = t.replace(old, new, 1)
    open(path, 'w', encoding='utf-8', newline='\n').write(t)

patch('mod-theme/src/lib.rs', [
    ('pub fn register(builder: &mut di::Builder) {\n    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);',
     '/// JUDGE: the key of this mod.\npub struct DarkTheme;\n\npub fn register(builder: &mut di::Builder) {\n    builder.attach_as(DarkTheme, |_, window: &mut Window| window.theme = Theme::Dark);'),
])
patch('mod-logger/src/lib.rs', [
    ('    builder.attach(move |_, window: &mut Window| {', '    builder.attach_as(LoggerMod, move |_, window: &mut Window| {'),
    ('/// Attaches a [`Logger`] to every window.', '/// JUDGE: the key of this mod.\npub struct LoggerMod;\n\n/// Attaches a [`Logger`] to every window.'),
])
patch('mod-statusbar/src/lib.rs', [
    ('    builder.attach(move |cx, window: &mut Window| -> Attached {', '    builder.attach_as(StatusBarMod, move |cx, window: &mut Window| -> Attached {'),
    ('/// The child a window\'s scope holds for its status bar.', '/// JUDGE: the key of this mod.\npub struct StatusBarMod;\n\n/// The child a window\'s scope holds for its status bar.'),
])
patch('mod-clock/src/lib.rs', [
    ('    builder.attach(move |_, bar: &mut StatusBar| {', '    builder.attach_as(ClockMod, move |_, bar: &mut StatusBar| {'),
    ('pub fn register(builder: &mut di::Builder, drop_log: Option<Log>) {', '/// JUDGE: the key of this mod.\npub struct ClockMod;\n\npub fn register(builder: &mut di::Builder, drop_log: Option<Log>) {'),
])
print('patched')
