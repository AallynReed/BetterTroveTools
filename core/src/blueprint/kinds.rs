//! What the game does with each kind of block: its name, whether it is drawn, and in what
//! colour and finish.

pub const SOLID: u8 = 0;
pub const GLASS: u8 = 1;
pub const GLOW: u8 = 2;
pub const GLOW_GLASS: u8 = 3;
pub const LIQUID: u8 = 4;
pub const UNDRAWN: u8 = 5;
pub const OPEN: u8 = 6;

type Rgb = (u8, u8, u8);

/// Only these show the colour stored in the voxel.
const OWN_COLOUR: [u16; 12] = [18, 21, 23, 24, 25, 26, 28, 29, 52, 54, 55, 56];

const LAST_KIND: u16 = 181;
const UNSEEN: [u16; 51] = [
    0, 4, 5, 7, 8, 9, 11, 12, 34, 38, 57, 58, 59, 60, 61, 62, 63, 64, 66, 72, 74, 77, 78, 82, 85, 89, 94, 97, 105, 106, 107, 109, 120, 121,
    122, 150, 152, 153, 155, 156, 157, 159, 160, 171, 173, 174, 175, 177, 178, 180, 181,
];

const DIRT: [Rgb; 20] = [
    (155, 70, 18), (104, 100, 76), (44, 33, 23), (70, 52, 40), (55, 46, 48), (163, 88, 79), (41, 32, 21), (35, 39, 43), (8, 129, 110),
    (126, 93, 30), (37, 27, 15), (52, 11, 19), (210, 120, 44), (153, 45, 174), (202, 53, 10), (0, 127, 147), (178, 63, 78), (23, 151, 193),
    (0, 127, 147), (106, 234, 226),
];
const GRASS: [Rgb; 15] = [
    (23, 117, 7), (53, 60, 93), (79, 99, 5), (163, 88, 79), (7, 102, 66), (56, 42, 39), (243, 101, 50), (228, 157, 190), (36, 37, 43),
    (9, 153, 142), (204, 186, 149), (5, 4, 1), (48, 38, 23), (87, 19, 48), (25, 100, 4),
];
const STONE: [Rgb; 18] = [
    (56, 48, 42), (132, 129, 105), (53, 49, 44), (36, 34, 32), (31, 17, 17), (121, 60, 52), (75, 128, 156), (242, 238, 219), (24, 26, 28),
    (129, 125, 107), (63, 64, 59), (56, 48, 42), (132, 129, 105), (36, 34, 32), (24, 26, 28), (36, 34, 32), (41, 33, 30), (137, 134, 112),
];
const ICE: [Rgb; 2] = [(141, 211, 225), (141, 211, 225)];
const NO_LOOK: Rgb = (128, 128, 128);
const UNKNOWN: Rgb = (110, 110, 110);
const CARAMEL: Rgb = (235, 175, 76);

/// A kind's name, where it has one worth showing.
pub fn name(t: u16) -> Option<&'static str> {
    Some(match t {
        1 => "Dirt",
        2 => "Grass",
        3 => "Stone",
        4 => "Prefab",
        5 => "Game object",
        6 => "Cornerstone base",
        7 => "Sign",
        8 => "Grass patch",
        9 => "Medium decoration",
        10 => "Pictured block",
        11 => "Trophy",
        12 => "Player trophy",
        19 => "Water",
        23 => "Colour",
        24 => "Player colour",
        25 => "Colour",
        26 => "Colour",
        28 => "Reflective",
        34 => "Small decoration",
        36 => "Path",
        38 => "Tag",
        39 => "Fake air",
        53 => "Colour rock",
        59 => "Prefab decoration",
        66 => "Water source",
        67 => "Lava",
        70 => "Plasma",
        75 => "Spawner",
        79 => "Gold",
        80 => "Chocolate",
        83 => "Acid",
        86 => "Lava",
        94 => "LED",
        95 => "Milk",
        100 => "Snow",
        102 => "Ice",
        105 => "Prefab without collision",
        121 => "Monorail track",
        151 => "Air vent",
        158 => "Air current source",
        159 => "Air current",
        174 => "Anti-gravity",
        _ => return None,
    })
}

pub fn is_drawn(t: u16) -> bool {
    t <= LAST_KIND && !UNSEEN.contains(&t)
}

pub fn has_own_colour(t: u16) -> bool {
    OWN_COLOUR.contains(&t)
}

/// For these the stored colour is a number that picks one of the looks.
fn by_value(t: u16) -> Option<&'static [Rgb]> {
    Some(match t {
        1 | 50 => &DIRT,
        2 => &GRASS,
        3 | 51 => &STONE,
        102 => &ICE,
        _ => return None,
    })
}

fn fixed(t: u16) -> Option<(Rgb, u8)> {
    Some(match t {
        6 => ((61, 50, 56), 1),
        15 => ((34, 30, 32), 0),
        16 => ((132, 129, 105), 0),
        17 => ((255, 255, 255), 0),
        22 => ((121, 60, 52), 0),
        35 => ((155, 70, 18), 0),
        36 => ((139, 139, 139), 0),
        37 => ((255, 255, 255), 0),
        53 => ((136, 136, 133), 0),
        75 => ((255, 255, 255), 0),
        76 => ((34, 30, 32), 0),
        79 => ((255, 218, 76), 1),
        100 => ((211, 226, 230), 2),
        101 => ((190, 208, 217), 2),
        103 => ((39, 45, 51), 2),
        108 => ((255, 218, 76), 1),
        // These have a picture in the game; this is its average colour.
        151 => ((30, 85, 41), 0),
        158 => ((197, 214, 120), 0),
        _ => return None,
    })
}

fn liquid(t: u16) -> Option<(Rgb, u8)> {
    Some(match t {
        19 => ((0, 186, 170), 0),
        67 => ((250, 180, 0), 7),
        70 => ((67, 209, 255), 7),
        80 => ((59, 24, 8), 0),
        83 => ((10, 255, 55), 7),
        86 => ((50, 176, 44), 7),
        95 => ((255, 255, 255), 0),
        _ => return None,
    })
}

/// `(r, g, b, kind, level, finish)`: level is the opacity of glass and the height of
/// liquids, 255 elsewhere.
pub fn look(r: u8, g: u8, b: u8, w: u8, t: u16) -> (u8, u8, u8, u8, u8, u8) {
    let finish = w & 7;
    let value = (r as usize) << 16 | (g as usize) << 8 | b as usize;
    let of = |(r, g, b): Rgb, kind: u8, level: u8, finish: u8| (r, g, b, kind, level, finish);
    let own = (r, g, b);
    match t {
        18 | 54 => return of(own, GLASS, 16 + 32 * finish, 0),
        56 => return of(own, GLOW_GLASS, 16 + 32 * finish, 0),
        55 | 25 => return of(own, GLOW, 255, 0),
        28 => return of(own, SOLID, 255, 0),
        39 => return of((255, 255, 255), OPEN, 255, 0),
        _ if has_own_colour(t) => return of(own, SOLID, 255, finish),
        _ if !is_drawn(t) => return of(UNKNOWN, UNDRAWN, 255, 0),
        10 if value == 64 => return of((25, 114, 231), GLOW, 255, 0),
        10 if value == 72 => return of((124, 124, 124), SOLID, 255, 0),
        _ => {}
    }
    if let Some(looks) = by_value(t) {
        return of(looks.get(value).copied().unwrap_or(NO_LOOK), SOLID, 255, finish);
    }
    if let Some((rgb, finish)) = fixed(t) {
        return of(rgb, SOLID, 255, finish);
    }
    if let Some((rgb, finish)) = liquid(t) {
        let rgb = if t == 80 && value >= 32 { CARAMEL } else { rgb };
        return of(rgb, LIQUID, if b & 16 != 0 { 255 } else { 128 }, finish);
    }
    of(UNKNOWN, SOLID, 255, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_look_as_the_game_draws_them() {
        assert_eq!(look(1, 2, 3, 0, 21), (1, 2, 3, SOLID, 255, 0));
        assert_eq!(look(9, 9, 9, 9, 21), (9, 9, 9, SOLID, 255, 1));
        assert_eq!(look(9, 9, 9, 9, 54), (9, 9, 9, GLASS, 48, 0));
        assert_eq!(look(9, 9, 9, 3, 55), (9, 9, 9, GLOW, 255, 0));
        assert_eq!(look(0, 0, 9, 0, 2), (9, 153, 142, SOLID, 255, 0));
        assert_eq!(look(1, 2, 3, 0, 3), (128, 128, 128, SOLID, 255, 0));
        assert_eq!(look(1, 2, 3, 0, 79), (255, 218, 76, SOLID, 255, 1));
        assert_eq!(look(0, 0, 0, 0, 19), (0, 186, 170, LIQUID, 128, 0));
        assert_eq!(look(0, 0, 16, 0, 19), (0, 186, 170, LIQUID, 255, 0));
        assert_eq!(look(0, 0, 0, 0, 59).3, UNDRAWN);
        assert_eq!(look(0, 0, 0, 0, 300).3, UNDRAWN);
    }
}
