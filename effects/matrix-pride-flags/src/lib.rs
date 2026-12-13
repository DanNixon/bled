#![no_std]

use bled_effect::guest::prelude::*;

const MAX_FLAGS: usize = 5;
const STATIC_POLL_INTERVAL_MS: u32 = 100;
const DEFAULT_BRIGHTNESS: u8 = 255;
const DEFAULT_SPACING: u8 = 0;

buffer_enum! {
    enum PrideFlag {
        0 => None ("None", "No flag in this slot"),
        1 => Rainbow ("Rainbow", "6-stripe Rainbow pride flag"),
        2 => Progress ("Progress Pride", "Rainbow flag with 5-band chevron"),
        3 => IntersexProgress ("Intersex Progress", "Progress Pride flag with intersex triangle and ring"),
        4 => Philadelphia ("Philadelphia Pride", "8-stripe Rainbow flag with black and brown stripes"),
        5 => GilbertBaker ("Gilbert Baker (1978)", "Original 8-stripe pride flag"),
        6 => Transgender ("Transgender", "5-stripe Transgender pride flag"),
        7 => NonBinary ("Non-Binary", "4-stripe Non-Binary pride flag"),
        8 => Bisexual ("Bisexual", "Pink, purple, and blue Bisexual pride flag"),
        9 => Pansexual ("Pansexual", "3-stripe Pansexual pride flag"),
        10 => Lesbian ("Lesbian", "5-stripe Lesbian pride flag"),
        11 => Lesbian7 ("Lesbian (7-Stripe)", "7-stripe Lesbian pride flag"),
        12 => GayMen ("Gay Men (MLM)", "5-stripe Gay Men pride flag"),
        13 => GayMen7 ("Gay Men (7-Stripe)", "7-stripe Gay Men pride flag"),
        14 => Asexual ("Asexual", "4-stripe Asexual pride flag"),
        15 => Aromantic ("Aromantic", "5-stripe Aromantic pride flag"),
        16 => Aroace ("Aroace", "5-stripe Aroace pride flag"),
        17 => Demisexual ("Demisexual", "Demisexual pride flag with black chevron"),
        18 => Demiromantic ("Demiromantic", "Demiromantic pride flag with black chevron"),
        19 => Intersex ("Intersex", "Yellow flag with a purple circle"),
        20 => Agender ("Agender", "7-stripe Agender pride flag"),
        21 => Genderfluid ("Genderfluid", "5-stripe Genderfluid pride flag"),
        22 => Genderqueer ("Genderqueer", "3-stripe Genderqueer pride flag"),
        23 => Polysexual ("Polysexual", "3-stripe Polysexual pride flag"),
        24 => Omnisexual ("Omnisexual", "5-stripe Omnisexual pride flag"),
        25 => Abrosexual ("Abrosexual", "5-stripe Abrosexual pride flag"),
        26 => Bigender ("Bigender", "7-stripe Bigender pride flag"),
        27 => Demiboy ("Demiboy", "7-stripe Demiboy pride flag"),
        28 => Demigirl ("Demigirl", "7-stripe Demigirl pride flag"),
        29 => Deminonbinary ("Demi-nonbinary", "7-stripe Demi-nonbinary pride flag"),
        30 => Polyamory ("Polyamory", "Blue, red, and black flag with gold centre symbol"),
        31 => Bear ("Bear Brotherhood", "7-stripe Bear Brotherhood flag"),
        32 => Leather ("Leather Pride", "9-stripe Leather pride flag with red heart"),
    }
}

buffer_enum! {
    enum Orientation {
        0 => Horizontal ("Horizontal", "Horizontal stripes with hoist on the left"),
        1 => Vertical ("Vertical", "Vertical stripes with hoist at the top"),
    }
}

buffer_enum! {
    enum ColourMode {
        0 => Full ("Full Colour", "Standard flag colours"),
        1 => Low ("Low Colour", "High-contrast 4-level palette for limited LEDs"),
    }
}

const PARAM_FLAG_1: Field<PrideFlag> = Field::at_byte(0)
    .with_name("Flag 1")
    .with_description("First pride flag to display");
const PARAM_FLAG_2: Field<PrideFlag> = Field::at_byte(1)
    .with_name("Flag 2")
    .with_description("Second pride flag to display");
const PARAM_FLAG_3: Field<PrideFlag> = Field::at_byte(2)
    .with_name("Flag 3")
    .with_description("Third pride flag to display");
const PARAM_FLAG_4: Field<PrideFlag> = Field::at_byte(3)
    .with_name("Flag 4")
    .with_description("Fourth pride flag to display");
const PARAM_FLAG_5: Field<PrideFlag> = Field::at_byte(4)
    .with_name("Flag 5")
    .with_description("Fifth pride flag to display");
const PARAM_BRIGHTNESS: Field<u8> = Field::at_byte(5)
    .with_name("Brightness")
    .with_description("Maximum channel intensity (0-255)");
const PARAM_ORIENTATION: Field<Orientation> = Field::at_byte(6)
    .with_name("Orientation")
    .with_description("Stripe orientation on the matrix");
const PARAM_SPACING: Field<u8> = Field::at_byte(7)
    .with_name("Spacing")
    .with_description("Blank columns between side-by-side flags");
const PARAM_COLOUR_MODE: Field<ColourMode> = Field::at_byte(8)
    .with_name("Colour Mode")
    .with_description("Colour palette mode");

const FLAG_FIELDS: [Field<PrideFlag>; MAX_FLAGS] = [
    PARAM_FLAG_1,
    PARAM_FLAG_2,
    PARAM_FLAG_3,
    PARAM_FLAG_4,
    PARAM_FLAG_5,
];

const MANIFEST: ManifestDef<'static> = ManifestDef::new("Pride Flags").parameters(&[
    PARAM_FLAG_1.manifest(),
    PARAM_FLAG_2.manifest(),
    PARAM_FLAG_3.manifest(),
    PARAM_FLAG_4.manifest(),
    PARAM_FLAG_5.manifest(),
    PARAM_BRIGHTNESS.manifest(),
    PARAM_ORIENTATION.manifest(),
    PARAM_SPACING.manifest(),
    PARAM_COLOUR_MODE.manifest(),
]);

const PARAMETER_LEN: usize = MANIFEST.parameter_bytes();

#[cfg(target_arch = "wasm32")]
wasm_effect!(MANIFEST, MatrixPrideFlags, 4096);

const fn rgb(r: u8, g: u8, b: u8) -> RGB8 {
    RGB8::new(r, g, b)
}

const BLACK: RGB8 = rgb(0x00, 0x00, 0x00);
const WHITE: RGB8 = rgb(0xFF, 0xFF, 0xFF);

const STRIPES_RAINBOW: &[RGB8] = &[
    rgb(0xE4, 0x03, 0x03),
    rgb(0xFF, 0x8C, 0x00),
    rgb(0xFF, 0xED, 0x00),
    rgb(0x00, 0x80, 0x26),
    rgb(0x00, 0x4D, 0xFF),
    rgb(0x75, 0x07, 0x87),
];

const STRIPES_PHILADELPHIA: &[RGB8] = &[
    BLACK,
    rgb(0x78, 0x4F, 0x17),
    rgb(0xE4, 0x03, 0x03),
    rgb(0xFF, 0x8C, 0x00),
    rgb(0xFF, 0xED, 0x00),
    rgb(0x00, 0x80, 0x26),
    rgb(0x00, 0x4D, 0xFF),
    rgb(0x75, 0x07, 0x87),
];

const STRIPES_GILBERT_BAKER: &[RGB8] = &[
    rgb(0xFF, 0x69, 0xB4),
    rgb(0xFF, 0x00, 0x00),
    rgb(0xFF, 0x8E, 0x00),
    rgb(0xFF, 0xFF, 0x00),
    rgb(0x00, 0x8E, 0x00),
    rgb(0x00, 0xC0, 0xC0),
    rgb(0x40, 0x00, 0x98),
    rgb(0x8E, 0x00, 0x8E),
];

const STRIPES_TRANSGENDER: &[RGB8] = &[
    rgb(0x5B, 0xCE, 0xFA),
    rgb(0xF5, 0xA9, 0xB8),
    WHITE,
    rgb(0xF5, 0xA9, 0xB8),
    rgb(0x5B, 0xCE, 0xFA),
];

const STRIPES_NON_BINARY: &[RGB8] = &[
    rgb(0xFC, 0xF4, 0x34),
    WHITE,
    rgb(0x9C, 0x59, 0xD1),
    rgb(0x2C, 0x2C, 0x2C),
];

const STRIPES_BISEXUAL: &[RGB8] = &[
    rgb(0xD6, 0x02, 0x70),
    rgb(0xD6, 0x02, 0x70),
    rgb(0x9B, 0x4F, 0x96),
    rgb(0x00, 0x38, 0xA8),
    rgb(0x00, 0x38, 0xA8),
];

const STRIPES_PANSEXUAL: &[RGB8] = &[
    rgb(0xFF, 0x21, 0x8C),
    rgb(0xFF, 0xD8, 0x00),
    rgb(0x21, 0xB1, 0xFF),
];

const STRIPES_LESBIAN_5: &[RGB8] = &[
    rgb(0xD5, 0x2D, 0x00),
    rgb(0xEF, 0x76, 0x27),
    WHITE,
    rgb(0xB5, 0x56, 0x90),
    rgb(0xA3, 0x02, 0x62),
];

const STRIPES_LESBIAN_7: &[RGB8] = &[
    rgb(0xD5, 0x2D, 0x00),
    rgb(0xFF, 0x9A, 0x56),
    rgb(0xFF, 0xD1, 0xA9),
    WHITE,
    rgb(0xD1, 0x62, 0xA4),
    rgb(0xB5, 0x56, 0x90),
    rgb(0xA3, 0x02, 0x62),
];

const STRIPES_GAY_MEN_5: &[RGB8] = &[
    rgb(0x07, 0x8D, 0x70),
    rgb(0x98, 0xE8, 0xC1),
    WHITE,
    rgb(0x7B, 0xAD, 0xE2),
    rgb(0x3D, 0x1A, 0x78),
];

const STRIPES_GAY_MEN_7: &[RGB8] = &[
    rgb(0x07, 0x8D, 0x70),
    rgb(0x26, 0xCE, 0xAA),
    rgb(0x98, 0xE8, 0xC1),
    WHITE,
    rgb(0x7B, 0xAD, 0xE2),
    rgb(0x50, 0x49, 0xCC),
    rgb(0x3D, 0x1A, 0x78),
];

const STRIPES_ASEXUAL: &[RGB8] = &[BLACK, rgb(0xA3, 0xA3, 0xA3), WHITE, rgb(0x80, 0x00, 0x80)];

const STRIPES_AROMANTIC: &[RGB8] = &[
    rgb(0x3D, 0xA5, 0x42),
    rgb(0xA7, 0xD3, 0x79),
    WHITE,
    rgb(0xA9, 0xA9, 0xA9),
    BLACK,
];

const STRIPES_AROACE: &[RGB8] = &[
    rgb(0xE2, 0x8C, 0x00),
    rgb(0xEC, 0xCD, 0x00),
    WHITE,
    rgb(0x62, 0xAE, 0xDD),
    rgb(0x20, 0x38, 0x56),
];

const STRIPES_AGENDER: &[RGB8] = &[
    BLACK,
    rgb(0xBC, 0xC4, 0xC7),
    WHITE,
    rgb(0xB8, 0xF4, 0x83),
    WHITE,
    rgb(0xBC, 0xC4, 0xC7),
    BLACK,
];

const STRIPES_GENDERFLUID: &[RGB8] = &[
    rgb(0xFF, 0x76, 0xA4),
    WHITE,
    rgb(0xC0, 0x11, 0xD7),
    BLACK,
    rgb(0x2F, 0x3C, 0xBE),
];

const STRIPES_GENDERQUEER: &[RGB8] = &[rgb(0xB5, 0x7E, 0xDC), WHITE, rgb(0x4A, 0x81, 0x23)];

const STRIPES_POLYSEXUAL: &[RGB8] = &[
    rgb(0xF6, 0x1C, 0xB9),
    rgb(0x07, 0xD5, 0x69),
    rgb(0x1C, 0x92, 0xF6),
];

const STRIPES_OMNISEXUAL: &[RGB8] = &[
    rgb(0xFE, 0x9A, 0xCE),
    rgb(0xFF, 0x53, 0xBF),
    rgb(0x20, 0x00, 0x44),
    rgb(0x67, 0x60, 0xFE),
    rgb(0x8E, 0xA6, 0xFF),
];

const STRIPES_ABROSEXUAL: &[RGB8] = &[
    rgb(0x75, 0xCA, 0x92),
    rgb(0xB2, 0xE4, 0xC5),
    WHITE,
    rgb(0xE6, 0x95, 0xB5),
    rgb(0xD9, 0x44, 0x6E),
];

const STRIPES_BIGENDER: &[RGB8] = &[
    rgb(0xC4, 0x79, 0xA2),
    rgb(0xED, 0xA5, 0xCD),
    rgb(0xD5, 0xC7, 0xE8),
    WHITE,
    rgb(0xD5, 0xC7, 0xE8),
    rgb(0x9A, 0xC7, 0xE8),
    rgb(0x6D, 0x82, 0xD1),
];

const STRIPES_DEMIBOY: &[RGB8] = &[
    rgb(0x7F, 0x7F, 0x7F),
    rgb(0xC4, 0xC4, 0xC4),
    rgb(0x9A, 0xD9, 0xEB),
    WHITE,
    rgb(0x9A, 0xD9, 0xEB),
    rgb(0xC4, 0xC4, 0xC4),
    rgb(0x7F, 0x7F, 0x7F),
];

const STRIPES_DEMIGIRL: &[RGB8] = &[
    rgb(0x7F, 0x7F, 0x7F),
    rgb(0xC4, 0xC4, 0xC4),
    rgb(0xFF, 0xAE, 0xC9),
    WHITE,
    rgb(0xFF, 0xAE, 0xC9),
    rgb(0xC4, 0xC4, 0xC4),
    rgb(0x7F, 0x7F, 0x7F),
];

const STRIPES_DEMINONBINARY: &[RGB8] = &[
    rgb(0x7F, 0x7F, 0x7F),
    rgb(0xC4, 0xC4, 0xC4),
    rgb(0xFB, 0xFF, 0x74),
    WHITE,
    rgb(0xFB, 0xFF, 0x74),
    rgb(0xC4, 0xC4, 0xC4),
    rgb(0x7F, 0x7F, 0x7F),
];

const STRIPES_POLYAMORY: &[RGB8] = &[rgb(0x00, 0x00, 0xFF), rgb(0xFF, 0x00, 0x00), BLACK];

const STRIPES_BEAR: &[RGB8] = &[
    rgb(0x62, 0x38, 0x04),
    rgb(0xD5, 0x63, 0x00),
    rgb(0xFE, 0xDD, 0x63),
    rgb(0xFE, 0xE6, 0xB8),
    WHITE,
    rgb(0x55, 0x55, 0x55),
    BLACK,
];

const LEATHER_BLUE: RGB8 = rgb(0x18, 0x18, 0x6B);
const STRIPES_LEATHER: &[RGB8] = &[
    BLACK,
    LEATHER_BLUE,
    BLACK,
    LEATHER_BLUE,
    WHITE,
    LEATHER_BLUE,
    BLACK,
    LEATHER_BLUE,
    BLACK,
];

const PROGRESS_CHEVRON: [RGB8; 5] = [
    WHITE,
    rgb(0xF5, 0xA9, 0xB8),
    rgb(0x5B, 0xCE, 0xFA),
    rgb(0x78, 0x4F, 0x17),
    BLACK,
];

const INTERSEX_YELLOW: RGB8 = rgb(0xFF, 0xD8, 0x00);
const INTERSEX_PURPLE: RGB8 = rgb(0x79, 0x02, 0xAA);

// Low-colour palette using 4 levels per channel (0x00, 0x55, 0xAA, 0xFF).
const LC_DARK_GREY: RGB8 = rgb(0x55, 0x55, 0x55);
const LC_LIGHT_GREY: RGB8 = rgb(0xAA, 0xAA, 0xAA);
const LC_RED: RGB8 = rgb(0xFF, 0x00, 0x00);
const LC_ORANGE: RGB8 = rgb(0xFF, 0x55, 0x00);
const LC_AMBER: RGB8 = rgb(0xFF, 0xAA, 0x00);
const LC_YELLOW: RGB8 = rgb(0xFF, 0xFF, 0x00);
const LC_BROWN: RGB8 = rgb(0x55, 0x55, 0x00);
const LC_GREEN: RGB8 = rgb(0x00, 0xFF, 0x00);
const LC_DARK_GREEN: RGB8 = rgb(0x00, 0xAA, 0x00);
const LC_LIME: RGB8 = rgb(0xAA, 0xFF, 0x00);
const LC_TEAL: RGB8 = rgb(0x00, 0xFF, 0x55);
const LC_CYAN: RGB8 = rgb(0x00, 0xFF, 0xFF);
const LC_SKY: RGB8 = rgb(0x00, 0xAA, 0xFF);
const LC_BLUE: RGB8 = rgb(0x00, 0x00, 0xFF);
const LC_PURPLE: RGB8 = rgb(0xAA, 0x00, 0xFF);
const LC_MAGENTA: RGB8 = rgb(0xFF, 0x00, 0xFF);
const LC_ROSE: RGB8 = rgb(0xFF, 0x00, 0xAA);
const LC_PINK: RGB8 = rgb(0xFF, 0x55, 0xAA);
const LC_LAVENDER: RGB8 = rgb(0xAA, 0x55, 0xFF);

const LC_STRIPES_RAINBOW: &[RGB8] = &[LC_RED, LC_ORANGE, LC_YELLOW, LC_GREEN, LC_BLUE, LC_PURPLE];
const LC_STRIPES_PHILADELPHIA: &[RGB8] = &[
    BLACK, LC_BROWN, LC_RED, LC_ORANGE, LC_YELLOW, LC_GREEN, LC_BLUE, LC_PURPLE,
];
const LC_STRIPES_GILBERT_BAKER: &[RGB8] = &[
    LC_PINK, LC_RED, LC_ORANGE, LC_YELLOW, LC_GREEN, LC_CYAN, LC_BLUE, LC_PURPLE,
];
const LC_STRIPES_TRANSGENDER: &[RGB8] = &[LC_CYAN, LC_PINK, WHITE, LC_PINK, LC_CYAN];
const LC_STRIPES_NON_BINARY: &[RGB8] = &[LC_YELLOW, WHITE, LC_PURPLE, BLACK];
const LC_STRIPES_BISEXUAL: &[RGB8] = &[LC_ROSE, LC_ROSE, LC_PURPLE, LC_BLUE, LC_BLUE];
const LC_STRIPES_PANSEXUAL: &[RGB8] = &[LC_MAGENTA, LC_YELLOW, LC_CYAN];
const LC_STRIPES_LESBIAN_5: &[RGB8] = &[LC_RED, LC_ORANGE, WHITE, LC_PINK, LC_MAGENTA];
const LC_STRIPES_LESBIAN_7: &[RGB8] = &[
    LC_RED, LC_ORANGE, LC_AMBER, WHITE, LC_PINK, LC_ROSE, LC_PURPLE,
];
const LC_STRIPES_GAY_MEN_5: &[RGB8] = &[LC_DARK_GREEN, LC_TEAL, WHITE, LC_CYAN, LC_BLUE];
const LC_STRIPES_GAY_MEN_7: &[RGB8] = &[
    LC_DARK_GREEN,
    LC_GREEN,
    LC_TEAL,
    WHITE,
    LC_CYAN,
    LC_SKY,
    LC_BLUE,
];
const LC_STRIPES_ASEXUAL: &[RGB8] = &[BLACK, LC_LIGHT_GREY, WHITE, LC_PURPLE];
const LC_STRIPES_AROMANTIC: &[RGB8] = &[LC_DARK_GREEN, LC_LIME, WHITE, LC_LIGHT_GREY, BLACK];
const LC_STRIPES_AROACE: &[RGB8] = &[LC_ORANGE, LC_YELLOW, WHITE, LC_CYAN, LC_BLUE];
const LC_STRIPES_AGENDER: &[RGB8] = &[
    BLACK,
    LC_LIGHT_GREY,
    WHITE,
    LC_GREEN,
    WHITE,
    LC_LIGHT_GREY,
    BLACK,
];
const LC_STRIPES_GENDERFLUID: &[RGB8] = &[LC_PINK, WHITE, LC_MAGENTA, BLACK, LC_BLUE];
const LC_STRIPES_GENDERQUEER: &[RGB8] = &[LC_PURPLE, WHITE, LC_GREEN];
const LC_STRIPES_POLYSEXUAL: &[RGB8] = &[LC_MAGENTA, LC_GREEN, LC_CYAN];
const LC_STRIPES_OMNISEXUAL: &[RGB8] = &[LC_PINK, LC_MAGENTA, BLACK, LC_BLUE, LC_CYAN];
const LC_STRIPES_ABROSEXUAL: &[RGB8] = &[LC_GREEN, LC_TEAL, WHITE, LC_PINK, LC_ROSE];
const LC_STRIPES_BIGENDER: &[RGB8] = &[
    LC_ROSE,
    LC_PINK,
    LC_LAVENDER,
    WHITE,
    LC_LAVENDER,
    LC_CYAN,
    LC_BLUE,
];
const LC_STRIPES_DEMIBOY: &[RGB8] = &[
    LC_DARK_GREY,
    LC_LIGHT_GREY,
    LC_CYAN,
    WHITE,
    LC_CYAN,
    LC_LIGHT_GREY,
    LC_DARK_GREY,
];
const LC_STRIPES_DEMIGIRL: &[RGB8] = &[
    LC_DARK_GREY,
    LC_LIGHT_GREY,
    LC_PINK,
    WHITE,
    LC_PINK,
    LC_LIGHT_GREY,
    LC_DARK_GREY,
];
const LC_STRIPES_DEMINONBINARY: &[RGB8] = &[
    LC_DARK_GREY,
    LC_LIGHT_GREY,
    LC_YELLOW,
    WHITE,
    LC_YELLOW,
    LC_LIGHT_GREY,
    LC_DARK_GREY,
];
const LC_STRIPES_POLYAMORY: &[RGB8] = &[LC_BLUE, LC_RED, BLACK];
const LC_STRIPES_BEAR: &[RGB8] = &[
    LC_BROWN,
    LC_ORANGE,
    LC_AMBER,
    LC_YELLOW,
    WHITE,
    LC_DARK_GREY,
    BLACK,
];
const LC_STRIPES_LEATHER: &[RGB8] = &[
    BLACK, LC_BLUE, BLACK, LC_BLUE, WHITE, LC_BLUE, BLACK, LC_BLUE, BLACK,
];
const LC_PROGRESS_CHEVRON: [RGB8; 5] = [WHITE, LC_PINK, LC_CYAN, LC_BROWN, BLACK];

impl PrideFlag {
    const fn stripes(self, mode: ColourMode) -> &'static [RGB8] {
        match mode {
            ColourMode::Full => match self {
                Self::None => &[],
                Self::Rainbow | Self::Progress | Self::IntersexProgress => STRIPES_RAINBOW,
                Self::Philadelphia => STRIPES_PHILADELPHIA,
                Self::GilbertBaker => STRIPES_GILBERT_BAKER,
                Self::Transgender => STRIPES_TRANSGENDER,
                Self::NonBinary => STRIPES_NON_BINARY,
                Self::Bisexual => STRIPES_BISEXUAL,
                Self::Pansexual => STRIPES_PANSEXUAL,
                Self::Lesbian => STRIPES_LESBIAN_5,
                Self::Lesbian7 => STRIPES_LESBIAN_7,
                Self::GayMen => STRIPES_GAY_MEN_5,
                Self::GayMen7 => STRIPES_GAY_MEN_7,
                Self::Asexual => STRIPES_ASEXUAL,
                Self::Aromantic => STRIPES_AROMANTIC,
                Self::Aroace => STRIPES_AROACE,
                Self::Demisexual | Self::Demiromantic | Self::Intersex => &[],
                Self::Agender => STRIPES_AGENDER,
                Self::Genderfluid => STRIPES_GENDERFLUID,
                Self::Genderqueer => STRIPES_GENDERQUEER,
                Self::Polysexual => STRIPES_POLYSEXUAL,
                Self::Omnisexual => STRIPES_OMNISEXUAL,
                Self::Abrosexual => STRIPES_ABROSEXUAL,
                Self::Bigender => STRIPES_BIGENDER,
                Self::Demiboy => STRIPES_DEMIBOY,
                Self::Demigirl => STRIPES_DEMIGIRL,
                Self::Deminonbinary => STRIPES_DEMINONBINARY,
                Self::Polyamory => STRIPES_POLYAMORY,
                Self::Bear => STRIPES_BEAR,
                Self::Leather => STRIPES_LEATHER,
            },
            ColourMode::Low => match self {
                Self::None => &[],
                Self::Rainbow | Self::Progress | Self::IntersexProgress => LC_STRIPES_RAINBOW,
                Self::Philadelphia => LC_STRIPES_PHILADELPHIA,
                Self::GilbertBaker => LC_STRIPES_GILBERT_BAKER,
                Self::Transgender => LC_STRIPES_TRANSGENDER,
                Self::NonBinary => LC_STRIPES_NON_BINARY,
                Self::Bisexual => LC_STRIPES_BISEXUAL,
                Self::Pansexual => LC_STRIPES_PANSEXUAL,
                Self::Lesbian => LC_STRIPES_LESBIAN_5,
                Self::Lesbian7 => LC_STRIPES_LESBIAN_7,
                Self::GayMen => LC_STRIPES_GAY_MEN_5,
                Self::GayMen7 => LC_STRIPES_GAY_MEN_7,
                Self::Asexual => LC_STRIPES_ASEXUAL,
                Self::Aromantic => LC_STRIPES_AROMANTIC,
                Self::Aroace => LC_STRIPES_AROACE,
                Self::Demisexual | Self::Demiromantic | Self::Intersex => &[],
                Self::Agender => LC_STRIPES_AGENDER,
                Self::Genderfluid => LC_STRIPES_GENDERFLUID,
                Self::Genderqueer => LC_STRIPES_GENDERQUEER,
                Self::Polysexual => LC_STRIPES_POLYSEXUAL,
                Self::Omnisexual => LC_STRIPES_OMNISEXUAL,
                Self::Abrosexual => LC_STRIPES_ABROSEXUAL,
                Self::Bigender => LC_STRIPES_BIGENDER,
                Self::Demiboy => LC_STRIPES_DEMIBOY,
                Self::Demigirl => LC_STRIPES_DEMIGIRL,
                Self::Deminonbinary => LC_STRIPES_DEMINONBINARY,
                Self::Polyamory => LC_STRIPES_POLYAMORY,
                Self::Bear => LC_STRIPES_BEAR,
                Self::Leather => LC_STRIPES_LEATHER,
            },
        }
    }

    const fn preferred_min_width(self, orientation: Orientation) -> u32 {
        match orientation {
            Orientation::Horizontal => match self {
                Self::None => 0,
                Self::Progress
                | Self::IntersexProgress
                | Self::Demisexual
                | Self::Demiromantic
                | Self::Intersex => 3,
                _ => 2,
            },
            Orientation::Vertical => match self {
                Self::None => 0,
                Self::Demisexual | Self::Demiromantic | Self::Intersex => 3,
                _ => {
                    let count = self.stripes(ColourMode::Full).len() as u32;
                    if count < 3 { 3 } else { count }
                }
            },
        }
    }
}

fn sample_stripes(stripes: &[RGB8], y: u32, h: u32) -> RGB8 {
    if stripes.is_empty() || h == 0 {
        return BLACK;
    }
    let idx = ((y as usize) * stripes.len()) / (h as usize);
    stripes[idx.min(stripes.len() - 1)]
}

fn sample_demi(middle_colour: RGB8, mode: ColourMode, x: u32, y: u32, w: u32, h: u32) -> RGB8 {
    if w >= 2 && h >= 2 {
        let chevron_w = (w / 2).max(1);
        let y2 = y * 2;
        let center2 = h.saturating_sub(1);
        let dy2 = y2.abs_diff(center2);
        // Inside hoist triangle if x / chevron_w <= 1 - dy2 / h
        if x * h < (h.saturating_sub(dy2)) * chevron_w {
            return BLACK;
        }
    }

    if h < 3 {
        return if y == 0 { WHITE } else { middle_colour };
    }

    let mid_start = (h * 2) / 5;
    let mid_end = ((h * 3).div_ceil(5)).max(mid_start + 1);
    if y < mid_start {
        WHITE
    } else if y < mid_end {
        middle_colour
    } else {
        match mode {
            ColourMode::Full => rgb(0xD2, 0xD2, 0xD2),
            ColourMode::Low => LC_LIGHT_GREY,
        }
    }
}

fn sample_intersex(mode: ColourMode, x: u32, y: u32, w: u32, h: u32) -> RGB8 {
    let (yellow, purple) = match mode {
        ColourMode::Full => (INTERSEX_YELLOW, INTERSEX_PURPLE),
        ColourMode::Low => (LC_YELLOW, LC_PURPLE),
    };

    let min_dim = w.min(h);
    if min_dim < 3 {
        if x == w / 2 && y == h / 2 {
            return purple;
        }
        return yellow;
    }

    let cx2 = (w - 1) as i32;
    let cy2 = (h - 1) as i32;
    let dx2 = (x as i32) * 2 - cx2;
    let dy2 = (y as i32) * 2 - cy2;
    let dist_sq = (dx2 * dx2 + dy2 * dy2) as u32;

    // Outer radius in 2x coordinates is roughly min_dim / 2.
    let r_outer2 = (min_dim / 2).max(2);
    let r_inner2 = r_outer2.saturating_sub(2);
    let outer_sq = r_outer2 * r_outer2 + r_outer2;
    let inner_sq = r_inner2 * r_inner2;

    if dist_sq <= outer_sq && dist_sq >= inner_sq {
        purple
    } else {
        yellow
    }
}

fn sample_progress(intersex: bool, mode: ColourMode, x: u32, y: u32, w: u32, h: u32) -> RGB8 {
    let base = sample_stripes(PrideFlag::Rainbow.stripes(mode), y, h);
    if w < 3 || h < 3 {
        return base;
    }

    let chevron = match mode {
        ColourMode::Full => &PROGRESS_CHEVRON,
        ColourMode::Low => &LC_PROGRESS_CHEVRON,
    };

    let cy2 = (h - 1) as i32;
    let dy = ((y as i32) * 2 - cy2).unsigned_abs() / 2;
    let depth = x + dy;

    let max_reach = ((w * 3) / 5).max(3);
    if depth >= max_reach {
        return base;
    }

    if intersex {
        let (yellow, purple) = match mode {
            ColourMode::Full => (INTERSEX_YELLOW, INTERSEX_PURPLE),
            ColourMode::Low => (LC_YELLOW, LC_PURPLE),
        };
        let tri_reach = (max_reach / 3).max(1);
        if depth < tri_reach {
            // Inside the yellow intersex hoist triangle; place a purple dot/ring near the hoist.
            let ring_cx = (tri_reach / 3).max(1).min(w - 1);
            let ring_cy = h / 2;
            if x == ring_cx && y == ring_cy {
                return purple;
            }
            return yellow;
        }
        let band_span = max_reach - tri_reach;
        let band_idx =
            (((depth - tri_reach) as usize) * chevron.len()) / (band_span as usize).max(1);
        chevron[band_idx.min(chevron.len() - 1)]
    } else {
        let band_idx = ((depth as usize) * chevron.len()) / (max_reach as usize);
        chevron[band_idx.min(chevron.len() - 1)]
    }
}

fn sample_flag(
    flag: PrideFlag,
    mode: ColourMode,
    u: u32,
    v: u32,
    w: u32,
    h: u32,
    orientation: Orientation,
) -> RGB8 {
    let (x, y, fw, fh) = match orientation {
        Orientation::Horizontal => (u, v, w, h),
        Orientation::Vertical => (v, u, h, w),
    };

    if fw == 0 || fh == 0 {
        return BLACK;
    }

    match flag {
        PrideFlag::None => BLACK,
        PrideFlag::Progress => sample_progress(false, mode, x, y, fw, fh),
        PrideFlag::IntersexProgress => sample_progress(true, mode, x, y, fw, fh),
        PrideFlag::Demisexual => {
            let mid = match mode {
                ColourMode::Full => rgb(0x6E, 0x00, 0x70),
                ColourMode::Low => LC_PURPLE,
            };
            sample_demi(mid, mode, x, y, fw, fh)
        }
        PrideFlag::Demiromantic => {
            let mid = match mode {
                ColourMode::Full => rgb(0x3D, 0xA5, 0x42),
                ColourMode::Low => LC_GREEN,
            };
            sample_demi(mid, mode, x, y, fw, fh)
        }
        PrideFlag::Intersex => sample_intersex(mode, x, y, fw, fh),
        PrideFlag::Polyamory => {
            if fw >= 3 && fh >= 3 && x == fw / 2 && y == fh / 2 {
                match mode {
                    ColourMode::Full => rgb(0xFF, 0xFF, 0x00),
                    ColourMode::Low => LC_YELLOW,
                }
            } else {
                sample_stripes(flag.stripes(mode), y, fh)
            }
        }
        PrideFlag::Leather => {
            if fw >= 4 && fh >= 4 && x == 1 && y == 1 {
                match mode {
                    ColourMode::Full => rgb(0xE4, 0x03, 0x03),
                    ColourMode::Low => LC_RED,
                }
            } else {
                sample_stripes(flag.stripes(mode), y, fh)
            }
        }
        other => sample_stripes(other.stripes(mode), y, fh),
    }
}

fn scale_brightness(colour: RGB8, brightness: u8) -> RGB8 {
    if brightness == 255 {
        return colour;
    }
    let b = brightness as u16;
    RGB8::new(
        ((colour.r as u16 * b) / 255) as u8,
        ((colour.g as u16 * b) / 255) as u8,
        ((colour.b as u16 * b) / 255) as u8,
    )
}

/// Determine how many of the active flags (`1..=active.len()`) can fit side by side
/// on a matrix of width `matrix_width` with `spacing` blank columns between them.
fn fit_flag_count(
    active: &[PrideFlag],
    matrix_width: u32,
    spacing: u32,
    orientation: Orientation,
) -> usize {
    if active.is_empty() || matrix_width == 0 {
        return 0;
    }

    // First pass: try to give every flag at least its preferred minimum width.
    for count in (2..=active.len()).rev() {
        let gaps = (count as u32 - 1).saturating_mul(spacing);
        let min_widths: u32 = active[..count]
            .iter()
            .map(|flag| flag.preferred_min_width(orientation))
            .sum();
        if gaps.saturating_add(min_widths) <= matrix_width {
            return count;
        }
    }

    // Second pass: in horizontal orientation, allow 2-column flags if preferred didn't fit.
    if orientation == Orientation::Horizontal {
        for count in (2..=active.len()).rev() {
            let gaps = (count as u32 - 1).saturating_mul(spacing);
            let min_widths = (count as u32) * 2;
            if gaps.saturating_add(min_widths) <= matrix_width {
                return count;
            }
        }
    }

    1
}

struct MatrixPrideFlags {
    last_parameters: [u8; PARAMETER_LEN],
    has_rendered: bool,
    last_timestamp_ms: Option<u32>,
}

impl Effect for MatrixPrideFlags {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        let mut last_parameters = [0u8; PARAMETER_LEN];
        {
            let mut params = ctx.parameters_mut();
            params.fill(0);
            params.set(&PARAM_FLAG_1, PrideFlag::Rainbow).unwrap();
            params.set(&PARAM_FLAG_2, PrideFlag::None).unwrap();
            params.set(&PARAM_FLAG_3, PrideFlag::None).unwrap();
            params.set(&PARAM_FLAG_4, PrideFlag::None).unwrap();
            params.set(&PARAM_FLAG_5, PrideFlag::None).unwrap();
            params.set(&PARAM_BRIGHTNESS, DEFAULT_BRIGHTNESS).unwrap();
            params
                .set(&PARAM_ORIENTATION, Orientation::Horizontal)
                .unwrap();
            params.set(&PARAM_SPACING, DEFAULT_SPACING).unwrap();
            params.set(&PARAM_COLOUR_MODE, ColourMode::Full).unwrap();
            last_parameters.copy_from_slice(params.as_bytes());
        }

        Ok(Self {
            last_parameters,
            has_rendered: false,
            last_timestamp_ms: None,
        })
    }

    fn next_frame_time(&self, _ctx: &Context<'_>) -> u32 {
        self.last_timestamp_ms
            .map_or(0, |last| last.saturating_add(STATIC_POLL_INTERVAL_MS))
    }

    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult {
        let mut parameters = [0u8; PARAMETER_LEN];
        parameters.copy_from_slice(ctx.parameters().as_bytes());

        let fixtures = ctx.fixtures();
        let pixels = ctx.frame_mut().pixels_mut();
        self.render_with(fixtures, pixels, &parameters, timestamp_ms)
    }
}

impl MatrixPrideFlags {
    fn render_with(
        &mut self,
        fixtures: &Fixtures,
        pixels: &mut [RGB8],
        parameters: &[u8; PARAMETER_LEN],
        timestamp_ms: u32,
    ) -> RenderResult {
        self.last_timestamp_ms = Some(timestamp_ms);

        let first_matrix = fixtures
            .as_slice()
            .iter()
            .enumerate()
            .find_map(|(idx, fixture)| match fixture.layout() {
                PixelLayout::Matrix2d(matrix) => Some((idx, *matrix)),
                _ => None,
            });

        let Some((target_fixture_idx, target_matrix)) = first_matrix else {
            return RenderResult::Unchanged;
        };

        let width = *target_matrix.width();
        let height = *target_matrix.height();
        if width == 0 || height == 0 {
            return RenderResult::Unchanged;
        }

        if self.has_rendered && parameters == &self.last_parameters {
            return RenderResult::Unchanged;
        }

        self.last_parameters.copy_from_slice(parameters);
        self.has_rendered = true;

        let params = TypedBuffer::new(parameters);
        let brightness = params.get(&PARAM_BRIGHTNESS).unwrap_or(DEFAULT_BRIGHTNESS);
        let orientation = params
            .get(&PARAM_ORIENTATION)
            .unwrap_or(Orientation::Horizontal);
        let spacing = params.get(&PARAM_SPACING).unwrap_or(DEFAULT_SPACING) as u32;
        let colour_mode = params.get(&PARAM_COLOUR_MODE).unwrap_or(ColourMode::Full);

        let mut active_flags = [PrideFlag::None; MAX_FLAGS];
        let mut active_len = 0;
        for field in &FLAG_FIELDS {
            let flag = params.get(field).unwrap_or(PrideFlag::None);
            if flag != PrideFlag::None {
                active_flags[active_len] = flag;
                active_len += 1;
            }
        }
        let active = &active_flags[..active_len];

        let shown_count = fit_flag_count(active, width, spacing, orientation);
        let effective_spacing = if shown_count > 1 { spacing } else { 0 };
        let total_spacing =
            (shown_count.saturating_sub(1) as u32).saturating_mul(effective_spacing);
        let avail_width = width.saturating_sub(total_spacing);

        for row in 0..height {
            for col in 0..width {
                let colour = if shown_count == 0 || avail_width == 0 {
                    BLACK
                } else {
                    match find_flag_column(col, shown_count as u32, avail_width, effective_spacing)
                    {
                        Some((flag_idx, local_x, flag_w)) => {
                            let flag = active[flag_idx as usize];
                            let raw = sample_flag(
                                flag,
                                colour_mode,
                                local_x,
                                row,
                                flag_w,
                                height,
                                orientation,
                            );
                            scale_brightness(raw, brightness)
                        }
                        None => BLACK,
                    }
                };

                let Some(local_pixel_idx) =
                    target_matrix.pixel_index(Point::new(col as i32, row as i32))
                else {
                    return RenderResult::Error;
                };

                let Some(global_pixel_idx) =
                    fixtures.fixture_pixel_index::<4>(target_fixture_idx, local_pixel_idx)
                else {
                    return RenderResult::Error;
                };

                if global_pixel_idx >= pixels.len() {
                    return RenderResult::Error;
                }

                pixels[global_pixel_idx] = colour;
            }
        }

        RenderResult::Changed
    }
}

/// Given a matrix column `col`, determine which flag (if any) occupies it, along with
/// the column's local offset `local_x` within that flag and the flag's width `flag_w`.
fn find_flag_column(
    col: u32,
    shown_count: u32,
    avail_width: u32,
    spacing: u32,
) -> Option<(u32, u32, u32)> {
    let base_w = avail_width / shown_count;
    let remainder = avail_width % shown_count;

    let mut cursor = 0;
    for idx in 0..shown_count {
        let flag_w = base_w + u32::from(idx < remainder);
        let end = cursor + flag_w;
        if col >= cursor && col < end {
            return Some((idx, col - cursor, flag_w));
        }
        cursor = end + spacing;
        if col < cursor {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix_fixtures(width: u32, height: u32) -> Fixtures {
        let len = width * height;
        let mut buf = [0u8; 512];
        let json = build_matrix_json(&mut buf, width, height, len);
        bled_effect::bled_core::io::decode_json(json).unwrap()
    }

    fn build_matrix_json(buf: &mut [u8], width: u32, height: u32, length: u32) -> &[u8] {
        use core::fmt::Write;
        struct SliceWriter<'a> {
            buf: &'a mut [u8],
            pos: usize,
        }
        impl Write for SliceWriter<'_> {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                let bytes = s.as_bytes();
                self.buf[self.pos..self.pos + bytes.len()].copy_from_slice(bytes);
                self.pos += bytes.len();
                Ok(())
            }
        }
        let mut writer = SliceWriter { buf, pos: 0 };
        write!(
            writer,
            r#"[{{"name":"matrix","layout":{{"matrix2d":{{"width":{width},"height":{height},"origin":"TopLeft","layout":"RowMajor","wiring_order":"Linear"}}}},"spans":[{{"name":"panel","channel":0,"start":0,"length":{length}}}]}}]"#
        )
        .unwrap();
        let pos = writer.pos;
        &buf[..pos]
    }

    fn default_params() -> [u8; PARAMETER_LEN] {
        let mut raw = [0u8; PARAMETER_LEN];
        let mut params = TypedBufferMut::new(&mut raw);
        params.set(&PARAM_FLAG_1, PrideFlag::Rainbow).unwrap();
        params.set(&PARAM_FLAG_2, PrideFlag::None).unwrap();
        params.set(&PARAM_FLAG_3, PrideFlag::None).unwrap();
        params.set(&PARAM_FLAG_4, PrideFlag::None).unwrap();
        params.set(&PARAM_FLAG_5, PrideFlag::None).unwrap();
        params.set(&PARAM_BRIGHTNESS, DEFAULT_BRIGHTNESS).unwrap();
        params
            .set(&PARAM_ORIENTATION, Orientation::Horizontal)
            .unwrap();
        params.set(&PARAM_SPACING, DEFAULT_SPACING).unwrap();
        params.set(&PARAM_COLOUR_MODE, ColourMode::Full).unwrap();
        raw
    }

    fn make_effect() -> (MatrixPrideFlags, [u8; PARAMETER_LEN]) {
        let params = default_params();
        let effect = MatrixPrideFlags {
            last_parameters: params,
            has_rendered: false,
            last_timestamp_ms: None,
        };
        (effect, params)
    }

    #[test]
    fn initializes_defaults_and_renders_rainbow_flag() {
        let fixtures = matrix_fixtures(6, 6);
        let (mut effect, params) = make_effect();
        let mut pixels = [BLACK; 36];

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0),
            RenderResult::Changed
        );
        // Second render with identical parameters should report Unchanged.
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 100),
            RenderResult::Unchanged
        );

        for (row, expected) in STRIPES_RAINBOW.iter().enumerate() {
            for col in 0..6 {
                assert_eq!(pixels[row * 6 + col], *expected);
            }
        }
    }

    #[test]
    fn renders_multiple_flags_side_by_side_with_spacing() {
        let fixtures = matrix_fixtures(7, 3);
        let (mut effect, mut params) = make_effect();
        let mut pixels = [BLACK; 21];

        {
            let mut buf = TypedBufferMut::new(&mut params);
            buf.set(&PARAM_FLAG_1, PrideFlag::Pansexual).unwrap();
            buf.set(&PARAM_FLAG_2, PrideFlag::Genderqueer).unwrap();
            buf.set(&PARAM_SPACING, 1).unwrap();
        }

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 100),
            RenderResult::Changed
        );

        // Columns 0..3 = Pansexual, Column 3 = black spacing, Columns 4..7 = Genderqueer.
        for row in 0..3 {
            for col in 0..3 {
                assert_eq!(pixels[row * 7 + col], STRIPES_PANSEXUAL[row]);
            }
            assert_eq!(pixels[row * 7 + 3], BLACK);
            for col in 4..7 {
                assert_eq!(pixels[row * 7 + col], STRIPES_GENDERQUEER[row]);
            }
        }
    }

    #[test]
    fn drops_extra_flags_when_matrix_is_too_narrow() {
        let fixtures = matrix_fixtures(3, 3);
        let (mut effect, mut params) = make_effect();
        let mut pixels = [BLACK; 9];

        {
            let mut buf = TypedBufferMut::new(&mut params);
            buf.set(&PARAM_FLAG_1, PrideFlag::Pansexual).unwrap();
            buf.set(&PARAM_FLAG_2, PrideFlag::Transgender).unwrap();
            buf.set(&PARAM_FLAG_3, PrideFlag::NonBinary).unwrap();
        }

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 100),
            RenderResult::Changed
        );

        for row in 0..3 {
            for col in 0..3 {
                assert_eq!(pixels[row * 3 + col], STRIPES_PANSEXUAL[row]);
            }
        }
    }

    #[test]
    fn supports_vertical_orientation_and_brightness_scaling() {
        let fixtures = matrix_fixtures(3, 4);
        let (mut effect, mut params) = make_effect();
        let mut pixels = [BLACK; 12];

        {
            let mut buf = TypedBufferMut::new(&mut params);
            buf.set(&PARAM_FLAG_1, PrideFlag::Pansexual).unwrap();
            buf.set(&PARAM_ORIENTATION, Orientation::Vertical).unwrap();
            buf.set(&PARAM_BRIGHTNESS, 128).unwrap();
        }

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 100),
            RenderResult::Changed
        );

        for row in 0..4 {
            for (col, stripe) in STRIPES_PANSEXUAL.iter().enumerate() {
                assert_eq!(pixels[row * 3 + col], scale_brightness(*stripe, 128));
            }
        }
    }

    #[test]
    fn renders_chevron_and_circle_flags() {
        let fixtures = matrix_fixtures(8, 8);
        let (mut effect, mut params) = make_effect();
        let mut pixels = [BLACK; 64];

        for flag in [
            PrideFlag::Progress,
            PrideFlag::IntersexProgress,
            PrideFlag::Demisexual,
            PrideFlag::Demiromantic,
            PrideFlag::Intersex,
            PrideFlag::Polyamory,
            PrideFlag::Leather,
        ] {
            {
                let mut buf = TypedBufferMut::new(&mut params);
                buf.set(&PARAM_FLAG_1, flag).unwrap();
            }
            assert_eq!(
                effect.render_with(&fixtures, &mut pixels, &params, 100),
                RenderResult::Changed
            );
            assert!(pixels.iter().any(|&px| px != BLACK));
        }
    }

    #[test]
    fn clears_matrix_when_all_slots_are_none() {
        let fixtures = matrix_fixtures(4, 4);
        let (mut effect, mut params) = make_effect();
        let mut pixels = [WHITE; 16];

        {
            let mut buf = TypedBufferMut::new(&mut params);
            buf.set(&PARAM_FLAG_1, PrideFlag::None).unwrap();
        }

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 100),
            RenderResult::Changed
        );
        assert!(pixels.iter().all(|&px| px == BLACK));
    }

    #[test]
    fn low_colour_mode_uses_4_level_channels_and_distinct_stripes() {
        let fixtures = matrix_fixtures(9, 9);
        let (mut effect, mut params) = make_effect();
        let mut pixels = [BLACK; 81];

        {
            let mut buf = TypedBufferMut::new(&mut params);
            buf.set(&PARAM_COLOUR_MODE, ColourMode::Low).unwrap();
        }

        for disc in 1u8..=32 {
            let flag = PrideFlag::from_u8(disc).unwrap();
            {
                let mut buf = TypedBufferMut::new(&mut params);
                buf.set(&PARAM_FLAG_1, flag).unwrap();
            }

            assert_eq!(
                effect.render_with(&fixtures, &mut pixels, &params, 100),
                RenderResult::Changed
            );

            for px in &pixels {
                assert!(matches!(px.r, 0x00 | 0x55 | 0xAA | 0xFF));
                assert!(matches!(px.g, 0x00 | 0x55 | 0xAA | 0xFF));
                assert!(matches!(px.b, 0x00 | 0x55 | 0xAA | 0xFF));
            }

            let full_stripes = flag.stripes(ColourMode::Full);
            let low_stripes = flag.stripes(ColourMode::Low);
            assert_eq!(full_stripes.len(), low_stripes.len());

            if flag != PrideFlag::Bisexual {
                for pair in low_stripes.windows(2) {
                    assert_ne!(
                        pair[0], pair[1],
                        "adjacent low-colour stripes in {flag:?} must differ"
                    );
                }
            }
        }
    }
}
