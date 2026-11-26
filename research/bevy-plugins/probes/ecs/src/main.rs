//! Build-cost probe for check 7: `bevy_ecs` alone with default features off (`std` only).
//! It uses the ECS features the demo relies on (a required component, a resource, an
//! observer, a scheduled system with a query) without `bevy_app`.

use bevy_ecs::prelude::*;

#[derive(Resource, Default)]
struct Counter(u32);

#[derive(Component, Default)]
struct Child;

#[derive(Component)]
#[require(Child)]
struct Parent;

fn main() {
    let mut world = World::new();
    world.init_resource::<Counter>();
    world.add_observer(|_: On<Add<Parent>>, mut counter: ResMut<Counter>| counter.0 += 1);
    let mut schedule = Schedule::default();
    schedule.add_systems(|children: Query<&Child>, mut counter: ResMut<Counter>| {
        counter.0 += children.iter().count() as u32;
    });
    world.spawn(Parent);
    schedule.run(&mut world);
    println!(
        "{} {}",
        world.resource::<Counter>().0,
        option_env!("DEMO_EDIT_MARKER").unwrap_or("unset")
    );
}
