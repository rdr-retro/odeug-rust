/// IDs conservados del juego Java para mantener compatibilidad futura con sus chunks.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockId {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    Rock = 4,
    Wood = 5,
    Water = 6,
    WaterLevel1 = 7,
    WaterLevel2 = 8,
    WaterLevel3 = 9,
    WaterLevel4 = 10,
    WaterLevel5 = 11,
    WaterLevel6 = 12,
    WaterLevel7 = 13,
    WaterLevel8 = 14,
    WaterLevel9 = 15,
    Lava = 16,
    LavaLevel1 = 17,
    LavaLevel2 = 18,
    LavaLevel3 = 19,
    LavaLevel4 = 20,
    LavaLevel5 = 21,
    LavaLevel6 = 22,
    LavaLevel7 = 23,
    LavaLevel8 = 24,
    LavaLevel9 = 25,
    Obsidian = 26,
    Cobblestone = 27,
    Sand = 28,
    StoneBrick = 29,
    Sandstone = 30,
    Gravel = 31,
    Clay = 32,
    Snow = 33,
    SnowLayer = 34,
    Ice = 35,
    Leaves = 36,
    Planks = 37,
    SnowBrick = 38,
    AliagaBase = 39,
    AliagaTop = 40,
    Grass2 = 41,
    RoseFlower = 42,
    CoalOre = 43,
    IronOre = 44,
    TinOre = 45,
    GoldOre = 46,
    RoseGoldOre = 47,
    CopperOre = 48,
    DiamondOre = 49,
    Brick = 50,
    Fire = 51,
}

/// Bloques que aparecen en la paleta del selector Java, en su orden original.
pub const BLOCK_PALETTE: [BlockId; 32] = [
    BlockId::Grass,
    BlockId::Rock,
    BlockId::Stone,
    BlockId::Dirt,
    BlockId::Wood,
    BlockId::Water,
    BlockId::Lava,
    BlockId::Fire,
    BlockId::Cobblestone,
    BlockId::Sand,
    BlockId::StoneBrick,
    BlockId::Sandstone,
    BlockId::Gravel,
    BlockId::Clay,
    BlockId::Snow,
    BlockId::SnowLayer,
    BlockId::Ice,
    BlockId::Leaves,
    BlockId::Planks,
    BlockId::SnowBrick,
    BlockId::AliagaBase,
    BlockId::AliagaTop,
    BlockId::Grass2,
    BlockId::RoseFlower,
    BlockId::CoalOre,
    BlockId::IronOre,
    BlockId::TinOre,
    BlockId::GoldOre,
    BlockId::RoseGoldOre,
    BlockId::CopperOre,
    BlockId::DiamondOre,
    BlockId::Brick,
];

/// Propiedades compartidas por renderizado e interacción de cada bloque.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockDefinition {
    /// Nombre que usa el atlas `blocks.json`.
    pub texture_name: &'static str,
    /// Indica si el bloque oculta las caras de sus vecinos y bloquea al jugador.
    pub solid: bool,
    /// Indica si el raycast del jugador puede seleccionar el bloque.
    pub selectable: bool,
}

impl BlockId {
    /// Indica si el ID pertenece a cualquiera de los niveles Java de agua/lava.
    pub const fn is_fluid(self) -> bool {
        self.is_water() || self.is_lava()
    }

    /// Indica si el bloque es uno de los IDs Java reservados para agua.
    pub const fn is_water(self) -> bool {
        matches!(
            self,
            Self::Water
                | Self::WaterLevel1
                | Self::WaterLevel2
                | Self::WaterLevel3
                | Self::WaterLevel4
                | Self::WaterLevel5
                | Self::WaterLevel6
                | Self::WaterLevel7
                | Self::WaterLevel8
                | Self::WaterLevel9
        )
    }

    /// Indica si el bloque es uno de los IDs Java reservados para lava.
    pub const fn is_lava(self) -> bool {
        matches!(
            self,
            Self::Lava
                | Self::LavaLevel1
                | Self::LavaLevel2
                | Self::LavaLevel3
                | Self::LavaLevel4
                | Self::LavaLevel5
                | Self::LavaLevel6
                | Self::LavaLevel7
                | Self::LavaLevel8
                | Self::LavaLevel9
        )
    }

    /// Devuelve el nivel codificado por los IDs Java de fluidos (fuente = 0).
    pub const fn fluid_level(self) -> Option<u8> {
        match self {
            Self::Water | Self::Lava => Some(0),
            Self::WaterLevel1 | Self::LavaLevel1 => Some(1),
            Self::WaterLevel2 | Self::LavaLevel2 => Some(2),
            Self::WaterLevel3 | Self::LavaLevel3 => Some(3),
            Self::WaterLevel4 | Self::LavaLevel4 => Some(4),
            Self::WaterLevel5 | Self::LavaLevel5 => Some(5),
            Self::WaterLevel6 | Self::LavaLevel6 => Some(6),
            Self::WaterLevel7 | Self::LavaLevel7 => Some(7),
            Self::WaterLevel8 | Self::LavaLevel8 => Some(8),
            Self::WaterLevel9 | Self::LavaLevel9 => Some(9),
            _ => None,
        }
    }

    /// Devuelve la definición del bloque para sus sistemas comunes.
    pub const fn definition(self) -> BlockDefinition {
        match self {
            Self::Air => BlockDefinition {
                texture_name: "",
                solid: false,
                selectable: false,
            },
            Self::Grass => BlockDefinition {
                texture_name: "grass",
                solid: true,
                selectable: true,
            },
            Self::Dirt => BlockDefinition {
                texture_name: "dirt",
                solid: true,
                selectable: true,
            },
            Self::Stone => BlockDefinition {
                texture_name: "baserock",
                solid: true,
                selectable: true,
            },
            Self::Rock => BlockDefinition {
                texture_name: "rock",
                solid: true,
                selectable: true,
            },
            Self::Wood => BlockDefinition {
                texture_name: "wood",
                solid: true,
                selectable: true,
            },
            Self::Water
            | Self::WaterLevel1
            | Self::WaterLevel2
            | Self::WaterLevel3
            | Self::WaterLevel4
            | Self::WaterLevel5
            | Self::WaterLevel6
            | Self::WaterLevel7
            | Self::WaterLevel8
            | Self::WaterLevel9 => BlockDefinition {
                texture_name: "water",
                solid: false,
                selectable: true,
            },
            Self::Lava
            | Self::LavaLevel1
            | Self::LavaLevel2
            | Self::LavaLevel3
            | Self::LavaLevel4
            | Self::LavaLevel5
            | Self::LavaLevel6
            | Self::LavaLevel7
            | Self::LavaLevel8
            | Self::LavaLevel9 => BlockDefinition {
                texture_name: "lava",
                solid: false,
                selectable: true,
            },
            Self::Obsidian => BlockDefinition {
                texture_name: "obsidian",
                solid: true,
                selectable: true,
            },
            Self::Cobblestone => BlockDefinition {
                texture_name: "cobblestone",
                solid: true,
                selectable: true,
            },
            Self::Sand => BlockDefinition {
                texture_name: "sand",
                solid: true,
                selectable: true,
            },
            Self::StoneBrick => BlockDefinition {
                texture_name: "stone brick",
                solid: true,
                selectable: true,
            },
            Self::Sandstone => BlockDefinition {
                texture_name: "sandstone",
                solid: true,
                selectable: true,
            },
            Self::Gravel => BlockDefinition {
                texture_name: "gravel",
                solid: true,
                selectable: true,
            },
            Self::Clay => BlockDefinition {
                texture_name: "clay",
                solid: true,
                selectable: true,
            },
            Self::Snow => BlockDefinition {
                texture_name: "snow",
                solid: true,
                selectable: true,
            },
            Self::SnowLayer => BlockDefinition {
                texture_name: "snow layer",
                solid: false,
                selectable: true,
            },
            Self::Ice => BlockDefinition {
                texture_name: "ice",
                solid: true,
                selectable: true,
            },
            Self::Leaves => BlockDefinition {
                texture_name: "leaves",
                solid: true,
                selectable: true,
            },
            Self::Planks => BlockDefinition {
                texture_name: "planks",
                solid: true,
                selectable: true,
            },
            Self::SnowBrick => BlockDefinition {
                texture_name: "snowbrick",
                solid: true,
                selectable: true,
            },
            Self::AliagaBase | Self::AliagaTop => BlockDefinition {
                texture_name: "aliaga",
                solid: false,
                selectable: true,
            },
            Self::Grass2 => BlockDefinition {
                texture_name: "grass2",
                solid: false,
                selectable: true,
            },
            Self::RoseFlower => BlockDefinition {
                texture_name: "roseflower",
                solid: false,
                selectable: true,
            },
            Self::CoalOre => BlockDefinition {
                texture_name: "coal ore",
                solid: true,
                selectable: true,
            },
            Self::IronOre => BlockDefinition {
                texture_name: "iron ore",
                solid: true,
                selectable: true,
            },
            Self::TinOre => BlockDefinition {
                texture_name: "tin ore",
                solid: true,
                selectable: true,
            },
            Self::GoldOre => BlockDefinition {
                texture_name: "gold ore",
                solid: true,
                selectable: true,
            },
            Self::RoseGoldOre => BlockDefinition {
                texture_name: "rose gold ore",
                solid: true,
                selectable: true,
            },
            Self::CopperOre => BlockDefinition {
                texture_name: "copper ore",
                solid: true,
                selectable: true,
            },
            Self::DiamondOre => BlockDefinition {
                texture_name: "diamond ore",
                solid: true,
                selectable: true,
            },
            Self::Brick => BlockDefinition {
                texture_name: "brick",
                solid: true,
                selectable: true,
            },
            Self::Fire => BlockDefinition {
                texture_name: "fire",
                solid: false,
                selectable: true,
            },
        }
    }

    pub fn from_raw(id: u8) -> Option<Self> {
        match id {
            0 => Some(Self::Air),
            1 => Some(Self::Grass),
            2 => Some(Self::Dirt),
            3 => Some(Self::Stone),
            4 => Some(Self::Rock),
            5 => Some(Self::Wood),
            6 => Some(Self::Water),
            7 => Some(Self::WaterLevel1),
            8 => Some(Self::WaterLevel2),
            9 => Some(Self::WaterLevel3),
            10 => Some(Self::WaterLevel4),
            11 => Some(Self::WaterLevel5),
            12 => Some(Self::WaterLevel6),
            13 => Some(Self::WaterLevel7),
            14 => Some(Self::WaterLevel8),
            15 => Some(Self::WaterLevel9),
            16 => Some(Self::Lava),
            17 => Some(Self::LavaLevel1),
            18 => Some(Self::LavaLevel2),
            19 => Some(Self::LavaLevel3),
            20 => Some(Self::LavaLevel4),
            21 => Some(Self::LavaLevel5),
            22 => Some(Self::LavaLevel6),
            23 => Some(Self::LavaLevel7),
            24 => Some(Self::LavaLevel8),
            25 => Some(Self::LavaLevel9),
            26 => Some(Self::Obsidian),
            27 => Some(Self::Cobblestone),
            28 => Some(Self::Sand),
            29 => Some(Self::StoneBrick),
            30 => Some(Self::Sandstone),
            31 => Some(Self::Gravel),
            32 => Some(Self::Clay),
            33 => Some(Self::Snow),
            34 => Some(Self::SnowLayer),
            35 => Some(Self::Ice),
            36 => Some(Self::Leaves),
            37 => Some(Self::Planks),
            38 => Some(Self::SnowBrick),
            39 => Some(Self::AliagaBase),
            40 => Some(Self::AliagaTop),
            41 => Some(Self::Grass2),
            42 => Some(Self::RoseFlower),
            43 => Some(Self::CoalOre),
            44 => Some(Self::IronOre),
            45 => Some(Self::TinOre),
            46 => Some(Self::GoldOre),
            47 => Some(Self::RoseGoldOre),
            48 => Some(Self::CopperOre),
            49 => Some(Self::DiamondOre),
            50 => Some(Self::Brick),
            51 => Some(Self::Fire),
            _ => None,
        }
    }

    pub fn is_solid(self) -> bool {
        self.definition().solid
    }

    /// Devuelve la altura física de colisión, separada de la oclusión visual.
    pub const fn collision_height(self) -> Option<f32> {
        match self {
            Self::Air
            | Self::Water
            | Self::WaterLevel1
            | Self::WaterLevel2
            | Self::WaterLevel3
            | Self::WaterLevel4
            | Self::WaterLevel5
            | Self::WaterLevel6
            | Self::WaterLevel7
            | Self::WaterLevel8
            | Self::WaterLevel9
            | Self::Lava
            | Self::LavaLevel1
            | Self::LavaLevel2
            | Self::LavaLevel3
            | Self::LavaLevel4
            | Self::LavaLevel5
            | Self::LavaLevel6
            | Self::LavaLevel7
            | Self::LavaLevel8
            | Self::LavaLevel9
            | Self::AliagaBase
            | Self::AliagaTop
            | Self::Grass2
            | Self::RoseFlower
            | Self::Fire => None,
            Self::SnowLayer => Some(0.125),
            _ => Some(1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockFace {
    PositiveX,
    NegativeX,
    Top,
    Bottom,
    PositiveZ,
    NegativeZ,
}

impl BlockFace {
    pub const ALL: [Self; 6] = [
        Self::PositiveX,
        Self::NegativeX,
        Self::Top,
        Self::Bottom,
        Self::PositiveZ,
        Self::NegativeZ,
    ];

    pub fn neighbor_offset(self) -> [i32; 3] {
        match self {
            Self::PositiveX => [1, 0, 0],
            Self::NegativeX => [-1, 0, 0],
            Self::Top => [0, 1, 0],
            Self::Bottom => [0, -1, 0],
            Self::PositiveZ => [0, 0, 1],
            Self::NegativeZ => [0, 0, -1],
        }
    }

    /// Quad corners in counter-clockwise order when viewed from outside the block.
    pub fn corners(self) -> [[f32; 3]; 4] {
        match self {
            Self::PositiveX => [
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0],
                [1.0, 0.0, 1.0],
            ],
            Self::NegativeX => [
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
            ],
            Self::Top => [
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            Self::Bottom => [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            Self::PositiveZ => [
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            Self::NegativeZ => [
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
            ],
        }
    }

    pub fn shade(self) -> f32 {
        match self {
            Self::Top => 1.0,
            Self::Bottom => 0.92,
            Self::PositiveX | Self::NegativeX => 0.96,
            Self::PositiveZ | Self::NegativeZ => 0.98,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BlockFace, BlockId};

    #[test]
    fn face_tints_match_java_world_manager_coefficients() {
        assert_eq!(BlockFace::Top.shade(), 1.0);
        assert_eq!(BlockFace::Bottom.shade(), 0.92);
        assert_eq!(BlockFace::PositiveX.shade(), 0.96);
        assert_eq!(BlockFace::NegativeX.shade(), 0.96);
        assert_eq!(BlockFace::PositiveZ.shade(), 0.98);
        assert_eq!(BlockFace::NegativeZ.shade(), 0.98);
    }

    #[test]
    fn every_cube_face_winding_points_outward_for_opengl_culling() {
        for face in BlockFace::ALL {
            let corners = face.corners();
            let edge_a = glam::Vec3::from_array(corners[1]) - glam::Vec3::from_array(corners[0]);
            let edge_b = glam::Vec3::from_array(corners[2]) - glam::Vec3::from_array(corners[0]);
            let normal = edge_a.cross(edge_b);
            let offset = face.neighbor_offset();
            let outward = glam::Vec3::new(offset[0] as f32, offset[1] as f32, offset[2] as f32);
            assert!(
                normal.dot(outward) > 0.0,
                "{face:?} debe mirar hacia afuera"
            );
        }
    }

    #[test]
    fn water_and_lava_keep_java_ids_and_levels() {
        for raw in 6..=15 {
            let block = BlockId::from_raw(raw).expect("el ID Java de agua debe existir");
            assert!(block.is_water());
            assert!(block.is_fluid());
            assert!(!block.is_solid());
            assert_eq!(block.fluid_level(), Some(raw - 6));
            assert_eq!(block as u8, raw);
        }
        for raw in 16..=25 {
            let block = BlockId::from_raw(raw).expect("el ID Java de lava debe existir");
            assert!(block.is_lava());
            assert!(block.is_fluid());
            assert!(!block.is_solid());
            assert_eq!(block.fluid_level(), Some(raw - 16));
            assert_eq!(block as u8, raw);
        }
    }

    #[test]
    fn unknown_block_ids_remain_unmapped() {
        assert_eq!(BlockId::from_raw(52), None);
        assert_eq!(BlockId::from_raw(255), None);
    }
}
