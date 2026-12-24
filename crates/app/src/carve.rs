//! Everything drawn with straight cuts only, the way runes were carved: icons,
//! the signs people wear, and the hewn edges of buttons and stones.

use eframe::egui::{
    Color32, ColorImage, Id, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions,
    pos2, vec2,
};
use gamerune_proto::say::{Badge, FACES};

use crate::theme::*;

type P = (f32, f32);

/// One step of a carving on a field of 24 by 24. Later steps lie on top.
enum Cut {
    Fill(&'static [P]),
    Hole(&'static [P]),
    Line(&'static [P], f32),
    Gap(&'static [P], f32),
}
use Cut::{Fill, Gap, Hole, Line};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Minimize,
    Maximize,
    Restore,
    Close,
    Mic,
    MicOff,
    Phones,
    PhonesOff,
    Leave,
    Sliders,
    Copy,
    React,
    Reply,
    Picture,
    Poll,
    Dice,
    Plus,
    Lock,
    Sound,
    Words,
    Door,
    Covered,
    Bin,
    Pen,
}

const SLASH: &[P] = &[(4.0, 3.0), (20.5, 21.0)];
const MIC: [Cut; 4] = [
    Fill(&[
        (9.5, 2.5),
        (14.5, 2.5),
        (16.0, 4.5),
        (16.0, 11.0),
        (14.5, 13.0),
        (9.5, 13.0),
        (8.0, 11.0),
        (8.0, 4.5),
    ]),
    Line(
        &[
            (4.8, 10.0),
            (4.8, 12.8),
            (8.5, 16.6),
            (15.5, 16.6),
            (19.2, 12.8),
            (19.2, 10.0),
        ],
        2.0,
    ),
    Line(&[(12.0, 17.0), (12.0, 20.6)], 2.0),
    Line(&[(8.5, 21.0), (15.5, 21.0)], 2.0),
];
const PHONES: [Cut; 3] = [
    Line(
        &[
            (4.4, 15.0),
            (4.4, 10.5),
            (8.4, 4.6),
            (15.6, 4.6),
            (19.6, 10.5),
            (19.6, 15.0),
        ],
        2.0,
    ),
    Fill(&[
        (3.4, 13.5),
        (7.0, 13.5),
        (8.4, 15.0),
        (8.4, 19.5),
        (7.0, 21.0),
        (3.4, 21.0),
    ]),
    Fill(&[
        (20.6, 13.5),
        (17.0, 13.5),
        (15.6, 15.0),
        (15.6, 19.5),
        (17.0, 21.0),
        (20.6, 21.0),
    ]),
];

fn icon_cuts(icon: Icon) -> &'static [Cut] {
    match icon {
        Icon::Minimize => &[Line(&[(6.0, 12.0), (18.0, 12.0)], 1.7)],
        Icon::Maximize => &[Line(
            &[
                (6.5, 6.5),
                (17.5, 6.5),
                (17.5, 17.5),
                (6.5, 17.5),
                (6.5, 6.5),
            ],
            1.7,
        )],
        Icon::Restore => &[
            Line(&[(9.0, 5.5), (18.5, 5.5), (18.5, 15.0)], 1.7),
            Line(
                &[
                    (5.5, 9.0),
                    (15.0, 9.0),
                    (15.0, 18.5),
                    (5.5, 18.5),
                    (5.5, 9.0),
                ],
                1.7,
            ),
        ],
        Icon::Close => &[
            Line(&[(6.8, 6.8), (17.2, 17.2)], 1.8),
            Line(&[(17.2, 6.8), (6.8, 17.2)], 1.8),
        ],
        Icon::Mic => &MIC,
        Icon::MicOff => {
            const OFF: [Cut; 6] = {
                let [a, b, c, d] = MIC;
                [a, b, c, d, Gap(SLASH, 5.4), Line(SLASH, 2.0)]
            };
            &OFF
        }
        Icon::Phones => &PHONES,
        Icon::PhonesOff => {
            const OFF: [Cut; 5] = {
                let [a, b, c] = PHONES;
                [a, b, c, Gap(SLASH, 5.4), Line(SLASH, 2.0)]
            };
            &OFF
        }
        Icon::Leave => &[
            Line(&[(12.5, 4.0), (4.5, 4.0), (4.5, 20.0), (12.5, 20.0)], 2.0),
            Line(&[(10.0, 12.0), (19.0, 12.0)], 2.0),
            Line(&[(15.0, 7.0), (20.0, 12.0), (15.0, 17.0)], 2.0),
        ],
        Icon::Sliders => &[
            Line(&[(3.5, 7.5), (20.5, 7.5)], 2.0),
            Gap(&[(7.0, 7.5), (11.0, 7.5)], 4.6),
            Fill(&[(9.0, 3.8), (12.5, 7.5), (9.0, 11.2), (5.5, 7.5)]),
            Line(&[(3.5, 16.5), (20.5, 16.5)], 2.0),
            Gap(&[(13.0, 16.5), (17.0, 16.5)], 4.6),
            Fill(&[(15.0, 12.8), (18.5, 16.5), (15.0, 20.2), (11.5, 16.5)]),
        ],
        Icon::Copy => &[
            Line(
                &[
                    (9.0, 9.0),
                    (20.0, 9.0),
                    (20.0, 20.0),
                    (9.0, 20.0),
                    (9.0, 9.0),
                ],
                2.0,
            ),
            Line(
                &[
                    (5.5, 15.0),
                    (4.0, 15.0),
                    (4.0, 4.0),
                    (15.0, 4.0),
                    (15.0, 5.5),
                ],
                2.0,
            ),
        ],
        Icon::React => &[
            Line(
                &[
                    (8.2, 3.2),
                    (15.8, 3.2),
                    (20.8, 8.2),
                    (20.8, 15.8),
                    (15.8, 20.8),
                    (8.2, 20.8),
                    (3.2, 15.8),
                    (3.2, 8.2),
                    (8.2, 3.2),
                ],
                1.9,
            ),
            Fill(&[(8.0, 8.4), (10.0, 8.4), (10.0, 11.4), (8.0, 11.4)]),
            Fill(&[(14.0, 8.4), (16.0, 8.4), (16.0, 11.4), (14.0, 11.4)]),
            Line(
                &[(7.6, 13.8), (10.0, 16.6), (14.0, 16.6), (16.4, 13.8)],
                1.9,
            ),
        ],
        Icon::Reply => &[
            Line(&[(9.5, 5.0), (4.0, 10.5), (9.5, 16.0)], 2.0),
            Line(
                &[(5.0, 10.5), (16.0, 10.5), (20.0, 14.5), (20.0, 19.5)],
                2.0,
            ),
        ],
        Icon::Picture => &[
            Line(
                &[
                    (3.5, 4.5),
                    (20.5, 4.5),
                    (20.5, 19.5),
                    (3.5, 19.5),
                    (3.5, 4.5),
                ],
                2.0,
            ),
            Fill(&[
                (5.0, 17.5),
                (9.6, 10.0),
                (12.6, 14.6),
                (14.6, 12.4),
                (19.0, 17.5),
            ]),
            Fill(&[(15.6, 6.8), (17.6, 8.8), (15.6, 10.8), (13.6, 8.8)]),
        ],
        Icon::Poll => &[
            Fill(&[(4.0, 11.0), (8.0, 11.0), (8.0, 20.0), (4.0, 20.0)]),
            Fill(&[(10.0, 4.0), (14.0, 4.0), (14.0, 20.0), (10.0, 20.0)]),
            Fill(&[(16.0, 14.0), (20.0, 14.0), (20.0, 20.0), (16.0, 20.0)]),
        ],
        Icon::Dice => &[
            Line(
                &[
                    (12.0, 2.8),
                    (20.0, 7.4),
                    (20.0, 16.6),
                    (12.0, 21.2),
                    (4.0, 16.6),
                    (4.0, 7.4),
                    (12.0, 2.8),
                ],
                1.9,
            ),
            Line(&[(4.5, 7.7), (12.0, 12.0), (19.5, 7.7)], 1.9),
            Line(&[(12.0, 12.0), (12.0, 20.5)], 1.9),
        ],
        Icon::Plus => &[
            Line(&[(12.0, 5.5), (12.0, 18.5)], 2.0),
            Line(&[(5.5, 12.0), (18.5, 12.0)], 2.0),
        ],
        Icon::Lock => &[
            Line(
                &[
                    (8.0, 11.0),
                    (8.0, 6.4),
                    (10.2, 4.0),
                    (13.8, 4.0),
                    (16.0, 6.4),
                    (16.0, 11.0),
                ],
                2.0,
            ),
            Fill(&[(5.0, 10.5), (19.0, 10.5), (19.0, 20.5), (5.0, 20.5)]),
            Hole(&[
                (12.0, 13.2),
                (13.6, 15.2),
                (12.6, 18.0),
                (11.4, 18.0),
                (10.4, 15.2),
            ]),
        ],
        Icon::Sound => &[
            Fill(&[
                (3.0, 9.0),
                (7.0, 9.0),
                (12.0, 4.2),
                (12.0, 19.8),
                (7.0, 15.0),
                (3.0, 15.0),
            ]),
            Line(&[(15.0, 8.6), (17.0, 12.0), (15.0, 15.4)], 1.9),
            Line(&[(18.2, 5.6), (21.4, 12.0), (18.2, 18.4)], 1.9),
        ],
        Icon::Words => &[
            Line(
                &[
                    (3.5, 4.5),
                    (20.5, 4.5),
                    (20.5, 16.0),
                    (12.5, 16.0),
                    (8.0, 20.0),
                    (8.0, 16.0),
                    (3.5, 16.0),
                    (3.5, 4.5),
                ],
                2.0,
            ),
            Line(&[(8.0, 10.2), (16.0, 10.2)], 2.0),
        ],
        Icon::Door => &[
            Line(&[(6.5, 20.0), (6.5, 3.5), (17.5, 3.5), (17.5, 20.0)], 2.0),
            Line(&[(3.0, 20.5), (21.0, 20.5)], 2.0),
            Fill(&[(12.8, 11.0), (15.0, 11.0), (15.0, 14.0), (12.8, 14.0)]),
        ],
        Icon::Covered => &[
            Line(
                &[
                    (2.6, 12.0),
                    (7.6, 6.8),
                    (16.4, 6.8),
                    (21.4, 12.0),
                    (16.4, 17.2),
                    (7.6, 17.2),
                    (2.6, 12.0),
                ],
                1.9,
            ),
            Fill(&[(12.0, 8.8), (15.2, 12.0), (12.0, 15.2), (8.8, 12.0)]),
            Gap(SLASH, 5.0),
            Line(SLASH, 1.9),
        ],
        Icon::Bin => &[
            Line(&[(3.5, 6.5), (20.5, 6.5)], 2.0),
            Line(&[(9.0, 6.0), (9.0, 3.5), (15.0, 3.5), (15.0, 6.0)], 1.8),
            Line(&[(5.8, 6.5), (7.0, 20.5), (17.0, 20.5), (18.2, 6.5)], 2.0),
            Line(&[(10.0, 10.5), (10.0, 16.8)], 1.7),
            Line(&[(14.0, 10.5), (14.0, 16.8)], 1.7),
        ],
        Icon::Pen => &[
            Fill(&[
                (16.5, 2.8),
                (21.2, 7.5),
                (9.0, 19.7),
                (3.2, 20.8),
                (4.3, 15.0),
            ]),
            Gap(&[(13.0, 6.3), (17.7, 11.0)], 1.5),
        ],
    }
}

/// How many signs and colours there are to choose from.
pub const SIGNS: usize = 12;
pub const STONES: usize = 8;

const STONE: [Color32; STONES] = [
    Color32::from_rgb(0xDB, 0x76, 0x55),
    Color32::from_rgb(0x9A, 0xB8, 0x5E),
    Color32::from_rgb(0x52, 0xB2, 0x97),
    Color32::from_rgb(0x62, 0xA8, 0xDA),
    Color32::from_rgb(0xA0, 0x8D, 0xE0),
    Color32::from_rgb(0xDB, 0x7F, 0xAB),
    Color32::from_rgb(0xD2, 0xC8, 0xB0),
    Color32::from_rgb(0x92, 0xA3, 0xBC),
];

const SIGN: [&[Cut]; SIGNS] = [
    // Wolf
    &[
        Fill(&[
            (4.0, 2.0),
            (9.0, 7.0),
            (15.0, 7.0),
            (20.0, 2.0),
            (21.0, 11.0),
            (17.0, 17.0),
            (12.0, 22.0),
            (7.0, 17.0),
            (3.0, 11.0),
        ]),
        Hole(&[(6.6, 10.6), (10.6, 12.8), (8.0, 13.6)]),
        Hole(&[(17.4, 10.6), (13.4, 12.8), (16.0, 13.6)]),
        Hole(&[(10.4, 17.6), (13.6, 17.6), (12.0, 19.8)]),
    ],
    // Raven
    &[
        Fill(&[
            (1.5, 9.4),
            (6.5, 5.0),
            (10.6, 3.6),
            (14.0, 6.0),
            (15.4, 10.0),
            (22.5, 19.5),
            (15.0, 17.4),
            (11.5, 19.0),
            (8.0, 17.0),
            (6.0, 12.4),
            (6.2, 9.6),
        ]),
        Line(&[(11.0, 18.0), (10.4, 22.0)], 1.5),
        Line(&[(13.8, 17.6), (14.0, 22.0)], 1.5),
        Hole(&[(9.4, 6.4), (10.8, 7.7), (9.4, 9.0), (8.0, 7.7)]),
        Gap(&[(10.5, 11.0), (15.4, 15.8)], 1.1),
    ],
    // Axe
    &[
        Line(&[(6.2, 21.6), (14.6, 3.0)], 2.6),
        Fill(&[
            (12.4, 3.6),
            (19.2, 2.2),
            (22.4, 8.0),
            (20.6, 14.4),
            (10.0, 10.6),
        ]),
        Gap(&[(17.6, 1.5), (20.2, 8.0), (18.4, 14.6)], 1.0),
    ],
    // Helm
    &[
        Fill(&[
            (4.0, 12.6),
            (5.0, 7.6),
            (8.6, 3.6),
            (12.0, 1.8),
            (15.4, 3.6),
            (19.0, 7.6),
            (20.0, 12.6),
        ]),
        Gap(&[(12.0, 1.0), (12.0, 13.0)], 1.2),
        Fill(&[(3.0, 13.8), (21.0, 13.8), (21.0, 16.8), (3.0, 16.8)]),
        Fill(&[(10.4, 16.0), (13.6, 16.0), (13.0, 22.0), (11.0, 22.0)]),
        Fill(&[(3.8, 16.0), (7.8, 16.0), (7.4, 21.4), (5.2, 20.0)]),
        Fill(&[(20.2, 16.0), (16.2, 16.0), (16.6, 21.4), (18.8, 20.0)]),
    ],
    // Tower
    &[
        Fill(&[
            (4.6, 2.6),
            (8.0, 2.6),
            (8.0, 5.6),
            (10.2, 5.6),
            (10.2, 2.6),
            (13.8, 2.6),
            (13.8, 5.6),
            (16.0, 5.6),
            (16.0, 2.6),
            (19.4, 2.6),
            (19.4, 9.0),
            (17.2, 11.0),
            (17.2, 19.0),
            (19.4, 22.0),
            (4.6, 22.0),
            (6.8, 19.0),
            (6.8, 11.0),
            (4.6, 9.0),
        ]),
        Hole(&[
            (9.8, 22.0),
            (9.8, 17.4),
            (12.0, 15.2),
            (14.2, 17.4),
            (14.2, 22.0),
        ]),
        Hole(&[(11.1, 9.6), (12.9, 9.6), (12.9, 12.6), (11.1, 12.6)]),
    ],
    // Flame
    &[
        Fill(&[
            (12.6, 1.6),
            (17.2, 8.6),
            (20.2, 13.4),
            (18.4, 19.0),
            (14.2, 22.2),
            (9.8, 22.2),
            (5.6, 19.0),
            (3.8, 13.6),
            (6.8, 8.6),
            (9.2, 11.6),
        ]),
        Hole(&[
            (12.2, 12.4),
            (15.4, 17.2),
            (13.8, 20.4),
            (10.4, 20.4),
            (8.8, 17.2),
        ]),
    ],
    // Mushroom
    &[
        Fill(&[
            (1.8, 13.0),
            (4.0, 7.6),
            (8.4, 3.4),
            (15.6, 3.4),
            (20.0, 7.6),
            (22.2, 13.0),
        ]),
        Fill(&[(9.0, 14.4), (15.0, 14.4), (16.2, 21.6), (7.8, 21.6)]),
        Hole(&[(8.0, 6.8), (10.2, 9.0), (8.0, 11.2), (5.8, 9.0)]),
        Hole(&[(14.4, 5.0), (16.4, 7.0), (14.4, 9.0), (12.4, 7.0)]),
        Hole(&[(17.6, 9.0), (19.4, 10.8), (17.6, 12.6), (15.8, 10.8)]),
    ],
    // Fish
    &[
        Fill(&[
            (1.4, 12.0),
            (6.6, 6.8),
            (12.6, 5.6),
            (17.8, 10.6),
            (22.6, 6.2),
            (22.6, 17.8),
            (17.8, 13.4),
            (12.6, 18.4),
            (6.6, 17.2),
        ]),
        Hole(&[(6.0, 9.4), (7.4, 10.8), (6.0, 12.2), (4.6, 10.8)]),
        Gap(&[(9.8, 5.0), (11.4, 12.0), (9.8, 19.0)], 1.2),
    ],
    // Key
    &[
        Fill(&[(12.0, 1.2), (17.6, 6.8), (12.0, 12.4), (6.4, 6.8)]),
        Hole(&[(12.0, 4.4), (14.4, 6.8), (12.0, 9.2), (9.6, 6.8)]),
        Line(&[(12.0, 12.0), (12.0, 21.4)], 2.8),
        Fill(&[(12.0, 14.4), (17.0, 14.4), (17.0, 17.0), (12.0, 17.0)]),
        Fill(&[(12.0, 19.6), (18.4, 19.6), (18.4, 22.6), (12.0, 22.6)]),
    ],
    // Anvil
    &[Fill(&[
        (1.4, 6.0),
        (7.0, 7.4),
        (7.0, 5.0),
        (22.4, 5.0),
        (22.4, 9.4),
        (17.4, 11.6),
        (14.6, 12.6),
        (14.6, 16.0),
        (19.4, 17.8),
        (19.4, 21.0),
        (4.8, 21.0),
        (4.8, 17.8),
        (9.6, 16.0),
        (9.6, 12.8),
        (5.6, 11.4),
        (2.8, 9.0),
    ])],
    // Skull
    &[
        Fill(&[
            (5.0, 4.0),
            (9.0, 1.8),
            (15.0, 1.8),
            (19.0, 4.0),
            (21.2, 9.0),
            (20.0, 14.6),
            (16.6, 16.4),
            (16.6, 21.8),
            (7.4, 21.8),
            (7.4, 16.4),
            (4.0, 14.6),
            (2.8, 9.0),
        ]),
        Hole(&[(6.0, 8.8), (10.4, 9.6), (9.8, 13.2), (6.6, 12.6)]),
        Hole(&[(18.0, 8.8), (13.6, 9.6), (14.2, 13.2), (17.4, 12.6)]),
        Hole(&[(12.0, 13.4), (13.4, 16.0), (10.6, 16.0)]),
        Gap(&[(10.5, 18.6), (10.5, 22.0)], 1.1),
        Gap(&[(13.5, 18.6), (13.5, 22.0)], 1.1),
    ],
    // Moon
    &[
        Fill(&[
            (14.6, 1.6),
            (8.0, 3.4),
            (3.8, 8.6),
            (3.8, 15.4),
            (8.0, 20.6),
            (14.6, 22.4),
            (19.0, 20.8),
            (13.2, 17.0),
            (11.0, 12.0),
            (13.2, 7.0),
            (19.0, 3.2),
        ]),
        Fill(&[
            (18.4, 8.4),
            (19.6, 10.8),
            (22.0, 12.0),
            (19.6, 13.2),
            (18.4, 15.6),
            (17.2, 13.2),
            (14.8, 12.0),
            (17.2, 10.8),
        ]),
    ],
];

/// The rune for R, as in the icon of the program.
const RUNE: &[Cut] = &[
    Fill(&[(4.6, 2.4), (8.0, 2.4), (8.0, 21.6), (4.6, 21.6)]),
    Fill(&[(7.6, 2.4), (15.8, 8.6), (7.6, 14.8)]),
    Hole(&[(8.0, 6.2), (11.2, 8.6), (8.0, 11.0)]),
    Fill(&[
        (8.0, 11.4),
        (11.0, 11.6),
        (15.8, 21.6),
        (12.0, 21.6),
        (8.0, 14.2),
    ]),
];

fn inside(p: P, shape: &[P]) -> bool {
    let mut odd = false;
    let mut b = shape[shape.len() - 1];
    for &a in shape {
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            odd = !odd;
        }
        b = a;
    }
    odd
}

fn along(p: P, points: &[P], width: f32) -> bool {
    let half = width / 2.0;
    points.windows(2).any(|ab| {
        let (a, b) = (ab[0], ab[1]);
        let d = (b.0 - a.0, b.1 - a.1);
        let length = d.0.hypot(d.1);
        let d = (d.0 / length, d.1 / length);
        let v = (p.0 - a.0, p.1 - a.1);
        let (forth, aside) = (v.0 * d.0 + v.1 * d.1, v.1 * d.0 - v.0 * d.1);
        // Half a width further, so that corners close.
        aside.abs() <= half && (-half..=length + half).contains(&forth)
    })
}

fn covered(p: P, cuts: &[Cut]) -> bool {
    cuts.iter().fold(false, |is, cut| match cut {
        Fill(s) => is || inside(p, s),
        Hole(s) => is && !inside(p, s),
        Line(s, w) => is || along(p, s, *w),
        Gap(s, w) => is && !along(p, s, *w),
    })
}

/// Draws the carving at exactly the size it is shown, so it stays sharp.
fn carve(cuts: &[Cut], size: usize) -> ColorImage {
    const FINE: usize = 5;
    let step = 24.0 / (size * FINE) as f32;
    let mut pixels = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let mut hits = 0;
            for n in 0..FINE * FINE {
                let at = |i: usize, sub: usize| ((i * FINE + sub) as f32 + 0.5) * step;
                hits += usize::from(covered((at(x, n % FINE), at(y, n / FINE)), cuts));
            }
            let alpha = hits * 255 / (FINE * FINE);
            pixels.push(Color32::from_white_alpha(alpha as u8));
        }
    }
    ColorImage::new([size, size], pixels)
}

fn show(painter: &Painter, name: (u8, usize), cuts: &'static [Cut], rect: Rect, color: Color32) {
    let ctx = painter.ctx();
    let scale = ctx.pixels_per_point();
    let size = (rect.width() * scale).round().max(1.0);
    let id = Id::unique(("carved", name, size as usize));
    let known = ctx.data(|d| d.get_temp::<TextureHandle>(id));
    let texture = known.unwrap_or_else(|| {
        let picture = carve(cuts, size as usize);
        let texture = ctx.load_texture(format!("{name:?}"), picture, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    // On whole pixels, or it would blur.
    let corner = (rect.center() - vec2(size, size) / scale / 2.0) * scale;
    let corner = pos2(corner.x.round(), corner.y.round()) / scale;
    let rect = Rect::from_min_size(corner, vec2(size, size) / scale);
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    painter.image(texture.id(), rect, whole, color);
}

pub fn icon(painter: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let rect = Rect::from_center_size(center, vec2(size, size));
    show(painter, (0, icon as usize), icon_cuts(icon), rect, color);
}

/// The rune with the block caret at its foot.
pub fn logo(painter: &Painter, center: Pos2, size: f32) {
    let rect = Rect::from_center_size(center, vec2(size, size));
    show(painter, (1, 0), RUNE, rect, CHALK);
    let u = size / 24.0;
    let foot = rect.min + vec2(18.4, 14.6) * u;
    painter.rect_filled(Rect::from_min_size(foot, vec2(4.0, 7.0) * u), 0.0, AMBER);
}

const HEAD: &[P] = &[
    (7.5, 2.0),
    (16.5, 2.0),
    (22.0, 7.5),
    (22.0, 16.5),
    (16.5, 22.0),
    (7.5, 22.0),
    (2.0, 16.5),
    (2.0, 7.5),
];

/// What can be put under a message, in the order of `gamerune_proto::say::FACES`.
const FACE: [&[Cut]; FACES as usize] = [
    // Thumbs up
    &[
        Fill(&[(2.0, 11.0), (6.0, 11.0), (6.0, 21.5), (2.0, 21.5)]),
        Fill(&[
            (8.0, 11.0),
            (11.5, 7.5),
            (11.5, 2.5),
            (14.0, 2.5),
            (16.0, 4.5),
            (15.0, 9.5),
            (20.5, 9.5),
            (22.0, 11.5),
            (20.0, 20.0),
            (18.5, 21.5),
            (8.0, 21.5),
        ]),
    ],
    // Laughing
    &[
        Fill(HEAD),
        Gap(&[(5.0, 11.0), (7.75, 7.5), (10.5, 11.0)], 2.0),
        Gap(&[(13.5, 11.0), (16.25, 7.5), (19.0, 11.0)], 2.0),
        Hole(&[(5.5, 13.5), (18.5, 13.5), (15.5, 19.0), (8.5, 19.0)]),
    ],
    // Heart
    &[Fill(&[
        (12.0, 22.0),
        (2.0, 12.0),
        (2.0, 6.5),
        (5.5, 3.0),
        (9.0, 3.0),
        (12.0, 6.0),
        (15.0, 3.0),
        (18.5, 3.0),
        (22.0, 6.5),
        (22.0, 12.0),
    ])],
    // Fire
    SIGN[5],
    // Surprised
    &[
        Fill(HEAD),
        Hole(&[(6.5, 7.0), (9.5, 7.0), (9.5, 11.0), (6.5, 11.0)]),
        Hole(&[(14.5, 7.0), (17.5, 7.0), (17.5, 11.0), (14.5, 11.0)]),
        Hole(&[
            (10.5, 13.0),
            (13.5, 13.0),
            (15.5, 15.0),
            (15.5, 17.5),
            (13.5, 19.5),
            (10.5, 19.5),
            (8.5, 17.5),
            (8.5, 15.0),
        ]),
    ],
    // Crying
    &[
        Fill(HEAD),
        Gap(&[(4.5, 9.0), (10.0, 9.0)], 2.0),
        Gap(&[(14.0, 9.0), (19.5, 9.0)], 2.0),
        Gap(&[(7.0, 9.0), (7.0, 17.5)], 2.0),
        Gap(&[(17.0, 9.0), (17.0, 17.5)], 2.0),
        Gap(&[(9.5, 18.5), (12.0, 15.5), (14.5, 18.5)], 2.0),
    ],
    // Skull
    SIGN[10],
    // Party popper
    &[
        Fill(&[(2.0, 22.0), (7.0, 9.0), (15.0, 17.0)]),
        Line(&[(10.5, 8.5), (12.0, 2.5)], 2.0),
        Line(&[(15.5, 13.5), (22.0, 12.0)], 2.0),
        Line(&[(13.0, 11.0), (17.0, 7.0)], 2.0),
        Fill(&[(20.0, 2.0), (22.0, 4.0), (20.0, 6.0), (18.0, 4.0)]),
        Fill(&[(19.5, 16.0), (21.5, 18.0), (19.5, 20.0), (17.5, 18.0)]),
        Fill(&[(6.0, 2.5), (8.0, 4.5), (6.0, 6.5), (4.0, 4.5)]),
    ],
];

pub fn face(painter: &Painter, face: usize, center: Pos2, size: f32, color: Color32) {
    if let Some(cuts) = FACE.get(face) {
        let rect = Rect::from_center_size(center, vec2(size, size));
        show(painter, (3, face), cuts, rect, color);
    }
}

/// A rectangle whose corners were struck off.
pub fn hewn(rect: Rect, cut: f32) -> Vec<Pos2> {
    uneven(rect, [cut; 4])
}

fn uneven(r: Rect, [a, b, c, d]: [f32; 4]) -> Vec<Pos2> {
    vec![
        pos2(r.left() + a, r.top()),
        pos2(r.right() - b, r.top()),
        pos2(r.right(), r.top() + b),
        pos2(r.right(), r.bottom() - c),
        pos2(r.right() - c, r.bottom()),
        pos2(r.left() + d, r.bottom()),
        pos2(r.left(), r.bottom() - d),
        pos2(r.left(), r.top() + a),
    ]
}

pub fn plate(rect: Rect, cut: f32, fill: Color32, edge: Stroke) -> Shape {
    let rect = rect.shrink(edge.width / 2.0);
    Shape::convex_polygon(hewn(rect, cut), fill, edge)
}

pub fn sign_of(badge: Badge) -> usize {
    usize::from(badge.sign) % SIGNS
}

pub fn stone_of(badge: Badge) -> usize {
    usize::from(badge.color) % STONES
}

pub fn stone_color(badge: Badge) -> Color32 {
    STONE[stone_of(badge)]
}

/// The colour of someone's name.
pub fn name_color(badge: Badge) -> Color32 {
    STONE[stone_of(badge)].lerp_to_gamma(CHALK, 0.2)
}

/// Someone's stone. No two signs are struck off quite the same way.
pub fn stone(painter: &Painter, badge: Badge, rect: Rect, ring: Option<Color32>) {
    let (sign, color) = (sign_of(badge), STONE[stone_of(badge)]);
    let u = rect.width() / 36.0;
    let corners = [0, 1, 2, 3].map(|n| (5 + (sign * 7 + n * 5) % 6) as f32 * u);
    if let Some(ring) = ring {
        let out = 3.0;
        let around = corners.map(|c| c + out * 0.6);
        let line = Stroke::new(2.0, ring);
        painter.add(Shape::closed_line(uneven(rect.expand(out), around), line));
    }
    let edge = Stroke::NONE;
    painter.add(Shape::convex_polygon(uneven(rect, corners), color, edge));
    let sign_rect = rect.shrink(rect.width() * 0.17);
    let dark = color.lerp_to_gamma(Color32::from_rgb(0x12, 0x14, 0x1C), 0.86);
    show(painter, (2, sign), SIGN[sign], sign_rect, dark);
}
