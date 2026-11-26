//! Build-cost probe for check 7: the `probe-ecs` program wrapped in a `bevy_app` plugin.
//! Built twice by the measurement: with default features off (`std` only) and with the
//! `bevy-default` feature, which turns the default features of both crates back on.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;

#[derive(Resource, Default)]
struct Counter(u32);

#[derive(Component, Default)]
struct Child;

#[derive(Component)]
#[require(Child)]
struct Parent;

struct CounterPlugin;

impl Plugin for CounterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Counter>()
            .add_observer(|_: On<Add<Parent>>, mut counter: ResMut<Counter>| counter.0 += 1)
            .add_systems(Update, |children: Query<&Child>, mut counter: ResMut<Counter>| {
                counter.0 += children.iter().count() as u32;
            });
    }
}

fn main() {
    let mut app = App::new();
    app.add_plugins(CounterPlugin);
    app.add_systems(Startup, |mut commands: Commands| {
        commands.spawn(Parent);
    });
    app.finish();
    app.cleanup();
    app.update();
    println!(
        "{} {}",
        app.world().resource::<Counter>().0,
        option_env!("DEMO_EDIT_MARKER").unwrap_or("unset")
    );
}
