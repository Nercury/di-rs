// The calls whose machine code is compared, written once and compiled against the `di` crate
// (`code-crate`) and against the research build (`code-research`). Included by both; each
// passes the call forms of its build.
//
// Every call sits behind a function that is not inlined, so that the assembly of each crate
// holds one function per call, and next to it the instances of the generic library functions
// those calls use (`run_mods`, `run_shared`, `run_exclusive`, the closures that wrap a
// constructor or a hook).
//
// What the move changed in the library source on these paths: `emit` and `emit_mut` moved from
// the scope to the context (the same four values in another order), the functions of a scope
// take `this` instead of `self` (the same value), and what the registry stores is
// `dyn .. + Send + Sync` (the same vtables).

/// The mods and events: a parent with three children, hooks of both kinds on each, a patch, and
/// a hook without a child. The expressions are the call forms of the build.
macro_rules! paths {
    (|$cx:ident, $scope:ident, $args:ident| emit: $emit:expr, emit_mut: $emit_mut:expr, unheard: $unheard:expr,
     child: $child:expr, child_mut: $child_mut:expr, count: $count:expr, into: $into:expr $(,)?) => {
        use di::{Builder, Cx, Event, EventMut, Registry, Scope};

        pub struct Probe {
            pub seed: u64,
        }

        pub enum Sum {}
        impl Event for Sum {
            type Parent = Probe;
            type Args<'a> = u64;
        }

        pub enum SumMut {}
        impl EventMut for SumMut {
            type Parent = Probe;
            type Args<'a> = u64;
        }

        /// An event nobody hooks.
        pub enum Unheard {}
        impl Event for Unheard {
            type Parent = Probe;
            type Args<'a> = u64;
        }

        pub struct Part<const N: usize>(pub u64);

        /// A type nobody mods.
        pub struct Plain(pub u64);

        fn part<const N: usize>(builder: &mut Builder) {
            builder
                .attach(|_, probe: &mut Probe| Part::<N>(probe.seed + N as u64))
                .on::<Sum>(|_, probe, part, sum| *sum += probe.seed + part.0)
                .on_mut::<SumMut>(|_, probe, part, sum| *sum += probe.seed + part.0);
        }

        #[inline(never)]
        pub fn registry() -> Registry {
            let mut builder = Builder::new();
            builder.attach(|_, probe: &mut Probe| probe.seed += 1);
            part::<1>(&mut builder);
            part::<2>(&mut builder);
            part::<3>(&mut builder);
            builder.on::<Sum>(|_, probe, sum| *sum += probe.seed);
            builder.build()
        }

        #[inline(never)]
        pub fn create(cx: Cx<'_>, seed: u64) -> Scope<Probe> {
            cx.create(Probe { seed })
        }

        #[inline(never)]
        pub fn create_plain(cx: Cx<'_>, value: u64) -> Scope<Plain> {
            cx.create(Plain(value))
        }

        #[inline(never)]
        pub fn drop_scope(scope: Scope<Probe>) {
            drop(scope)
        }

        #[inline(never)]
        pub fn emit($cx: Cx<'_>, $scope: &Scope<Probe>, $args: &mut u64) {
            $emit
        }

        #[inline(never)]
        pub fn emit_unheard($cx: Cx<'_>, $scope: &Scope<Probe>, $args: &mut u64) {
            $unheard
        }

        #[inline(never)]
        pub fn emit_mut($cx: Cx<'_>, $scope: &mut Scope<Probe>, $args: &mut u64) {
            $emit_mut
        }

        /// Both emits twice: with more than one caller, `run_shared` and `run_exclusive` stay
        /// functions of their own instead of being inlined into the one that calls them.
        #[inline(never)]
        pub fn emit_all($cx: Cx<'_>, $scope: &mut Scope<Probe>, $args: &mut u64) {
            $emit;
            $emit_mut;
            $emit;
            $emit_mut;
        }

        #[inline(never)]
        pub fn child($scope: &Scope<Probe>) -> Option<&Part<2>> {
            $child
        }

        #[inline(never)]
        pub fn child_mut($scope: &mut Scope<Probe>) -> Option<&mut Part<3>> {
            $child_mut
        }

        #[inline(never)]
        pub fn child_count($scope: &Scope<Probe>) -> usize {
            $count
        }

        #[inline(never)]
        pub fn into_parent($scope: Scope<Probe>) -> Probe {
            $into
        }
    };
}
