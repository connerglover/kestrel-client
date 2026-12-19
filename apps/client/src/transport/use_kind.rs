//! Classify the press/release lifecycle only. The server decides whether use
//! succeeds, including hunger, ammunition, effects and inventory changes.
//! IDs and stack limits: <https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/items.json>
//! Potion flags: <https://minecraft.wiki/w/Java_Edition_pre-flattening_data_values#Potions>
use kestrel_protocol::inventory::Stack;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum UseKind {
    Held,
    Instant,
}

pub(super) fn classify(stack: Stack) -> Option<UseKind> {
    use UseKind::*;
    match (stack.id, stack.count, stack.damage) {
        // Bow, then iron, wood, stone, diamond and gold swords.
        (261, 1, 0..=384)
        | (267, 1, 0..=250)
        | (268, 1, 0..=59)
        | (272, 1, 0..=131)
        | (276, 1, 0..=1561)
        | (283, 1, 0..=32) => Some(Held),
        // Stews and milk. Cake requires placement, so is not handheld food.
        (282 | 335 | 413, 1, 0) => Some(Held),
        // Golden apples, cooked fish and raw fish have food variants.
        (322 | 350, 1..=64, 0..=1) | (349, 1..=64, 0..=3) => Some(Held),
        // Fruit, bread, cookie, vegetables and pie.
        (260 | 297 | 357 | 360 | 391..=394 | 396 | 400, 1..=64, 0) => Some(Held),
        // Meat, rotten flesh and spider eye.
        (319 | 320 | 363..=367 | 375 | 411 | 412 | 423 | 424, 1..=64, 0) => Some(Held),
        (373, 1, damage @ 0..) => Some(if damage & 0x4000 != 0 { Instant } else { Held }),
        // Snowball, egg, ender pearl, experience bottle and fishing rod.
        (332 | 344 | 368, 1..=16, 0) | (384, 1..=64, 0) | (346, 1, 0..=64) => Some(Instant),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use UseKind::*;

    fn item(id: i16, count: i8, damage: i16) -> Option<UseKind> {
        classify(Stack { id, count, damage })
    }

    #[test]
    fn damaged_gear_and_held_food_variants() {
        for id in [261, 267, 268, 272, 276, 283] {
            assert_eq!(item(id, 1, 23), Some(Held));
            assert_eq!(item(id, 1, -1), None);
            assert_eq!(item(id, 1, 1562), None);
        }
        for id in [282, 335, 413] {
            assert_eq!(item(id, 1, 0), Some(Held));
        }
        for (id, last) in [(322, 1), (349, 3), (350, 1), (360, 0), (423, 0)] {
            assert_eq!(item(id, 64, last), Some(Held));
            assert_eq!(item(id, 64, last + 1), None);
        }
    }

    #[test]
    fn potion_effect_and_tier_do_not_determine_whether_to_release() {
        for damage in [0, 5, 0x2005, 0x2029, 0x204a] {
            assert_eq!(item(373, 1, damage), Some(Held));
            assert_eq!(item(373, 1, damage | 0x4000), Some(Instant));
        }
        assert_eq!(item(373, 1, -1), None);
    }

    #[test]
    fn only_supported_stacks_within_item_limits() {
        for (id, limit) in [(332, 16), (344, 16), (368, 16), (384, 64), (346, 1)] {
            assert_eq!(item(id, limit, 0), Some(Instant));
            assert_eq!(item(id, limit + 1, 0), None);
        }
        for id in [261, 276, 282, 335, 373, 413] {
            assert_eq!(item(id, 2, 0), None);
        }
        for count in [-1, 0, 65, 127] {
            for id in [260, 261, 332, 373, 384] {
                assert_eq!(item(id, count, 0), None);
            }
        }
        for id in [-1, 0, 1, 262, 281, 354, 376, 382, 383, 395, i16::MAX] {
            assert_eq!(item(id, 1, 0), None);
        }
    }
}
