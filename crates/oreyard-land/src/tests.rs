use super::*;

const SIZES: [(u32, u32, u32); 8] = [
    (60, 20, 8),
    (246, 181, 56),
    (300, 190, 80),
    (340, 234, 103),
    (440, 278, 115),
    (620, 330, 115),
    (820, 330, 115),
    (900, 420, 115),
];

fn order(place: Place, asleep: bool, built: u8) -> Paint {
    Paint {
        place,
        asleep,
        built,
        stone: [14, 17, 16],
        ore: [95, 198, 85],
        rock: [43, 49, 47],
    }
}

#[test]
fn the_same_order_gives_the_same_picture() {
    let paint = order(Place::Copper, false, 3);
    let (one, two) = (home(&paint, 440, 278, 115), home(&paint, 440, 278, 115));
    assert_eq!(one.picture, two.picture);
}

#[test]
fn people_around_the_fire_stand_on_flat_ground() {
    for (width, height, under) in SIZES {
        let land = home(&order(Place::Emerald, false, 3), width, height, under);
        let (x, y) = land.fire;
        assert_eq!(y, height - under, "at {width} x {height}");
        let people = x.saturating_sub(95)..(x + 95).min(width);
        assert!(people.into_iter().all(|x| land.ground[x as usize] == y));
    }
    for width in [60, 246, 440, 900] {
        let land = strip(&order(Place::Emerald, false, 3), width, 54);
        let (x, y) = land.fire;
        let people = x.saturating_sub(60)..(x + 60).min(width);
        assert!(people.into_iter().all(|x| land.ground[x as usize] == y));
    }
}

#[test]
fn the_middle_of_the_field_is_flat() {
    for (width, height, _) in SIZES {
        for asleep in [false, true] {
            let land = field(&order(Place::Emerald, asleep, 0), width, height, false);
            let (x, y) = (width / 2, land.fire.1);
            let around = x.saturating_sub(90)..(x + 90).min(width);
            assert!(around.into_iter().all(|x| land.ground[x as usize] == y));
        }
    }
}

#[test]
fn every_picture_has_the_size_that_was_asked_for() {
    for (width, height, under) in [(60, 20, 8), (246, 181, 56), (900, 420, 115)] {
        for (place, asleep) in [(Place::Emerald, true), (Place::Quartz, false)] {
            let paint = order(place, asleep, 3);
            let lands = [
                home(&paint, width, height, under),
                field(&paint, width, height, true),
                strip(&paint, width, height),
                gate(&paint, width, height).0,
            ];
            for land in lands {
                assert_eq!(land.picture.dimensions(), (width, height));
                assert_eq!(land.ground.len(), width as usize);
            }
        }
    }
    // No room for a sky, or for anything at all.
    home(&order(Place::Emerald, false, 3), 60, 20, 40);
    strip(&order(Place::Emerald, false, 3), 300, 22);
    home(&order(Place::Emerald, false, 3), 0, 0, 0);
}

#[test]
fn every_place_looks_different() {
    let places = [
        Place::Emerald,
        Place::Diamond,
        Place::Amethyst,
        Place::Copper,
        Place::Quartz,
    ];
    for asleep in [false, true] {
        let pictures = places.map(|place| strip(&order(place, asleep, 0), 200, 54).picture);
        for (number, picture) in pictures.iter().enumerate() {
            assert!(!pictures[..number].contains(picture));
        }
    }
}

#[test]
fn every_building_changes_the_picture() {
    let pictures: Vec<_> = (0..=3)
        .map(|built| home(&order(Place::Emerald, false, built), 440, 278, 115).picture)
        .collect();
    for (one, two) in pictures.iter().zip(&pictures[1..]) {
        assert_ne!(one, two);
    }
}

#[test]
fn the_gate_stands_right_of_the_fire() {
    let (land, gate) = gate(&order(Place::Emerald, false, 3), 299, 120);
    assert_eq!(land.fire, (78, 108));
    assert_eq!(gate, 150..204);
}

#[test]
fn the_same_name_wears_the_same_clothes() {
    assert_eq!(clothes("Riya"), clothes("riya"));
    assert_ne!(clothes("Riya"), clothes("Kabir"));
}

#[test]
fn a_person_is_see_through_around_the_body() {
    let person = little_person(&[[200, 150, 100]; 64], [1, 2, 3], [4, 5, 6], 1);
    assert_eq!(person.dimensions(), PERSON);
    // Beside the head, and between the legs and the arms.
    assert_eq!(person.get_pixel(0, 3).0[3], 0);
    assert_eq!(person.get_pixel(1, 25).0[3], 0);
    assert_eq!(person.get_pixel(7, 3).0, [200, 150, 100, 255]);
}
