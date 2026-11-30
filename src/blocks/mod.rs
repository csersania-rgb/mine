use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Block {
    #[default]
    Air,
    Grass,
    Dirt,
    Stone,
    Sand,
    Log,
    Leaves,
    Planks,
    Water,
    FreshWater,
    Clay,
    Driftwood,
}

pub const PALETTE: [Block; 9] = [
    Block::Grass,
    Block::Dirt,
    Block::Stone,
    Block::Sand,
    Block::Log,
    Block::Leaves,
    Block::Planks,
    Block::Clay,
    Block::Driftwood,
];

impl Block {
    pub fn solid(self) -> bool {
        self != Self::Air && !self.liquid()
    }
    pub fn liquid(self) -> bool {
        matches!(self, Self::Water | Self::FreshWater)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Air => "Воздух",
            Self::Grass => "Дёрн",
            Self::Dirt => "Земля",
            Self::Stone => "Камень",
            Self::Sand => "Песок",
            Self::Log => "Ствол",
            Self::Leaves => "Хвоя",
            Self::Planks => "Доски",
            Self::Water => "Морская вода",
            Self::FreshWater => "Пресная вода",
            Self::Clay => "Глина",
            Self::Driftwood => "Плавник",
        }
    }

    pub fn tile(self, normal_y: i32) -> usize {
        match self {
            Self::Grass if normal_y > 0 => 0,
            Self::Grass if normal_y == 0 => 1,
            Self::Grass | Self::Dirt => 2,
            Self::Stone => 3,
            Self::Sand => 4,
            Self::Log if normal_y != 0 => 6,
            Self::Log => 5,
            Self::Leaves => 7,
            Self::Planks => 8,
            Self::Water => 9,
            Self::Clay => 10,
            Self::Driftwood => 11,
            Self::FreshWater => 12,
            Self::Air => 0,
        }
    }
}
