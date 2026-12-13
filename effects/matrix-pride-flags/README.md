# Matrix Pride Flags

Displays up to five pride flags on the first fixture with a `Matrix2d` layout.

When multiple flags are selected, the effect fits as many of them side by side across the matrix width as can be clearly displayed (preferring each flag's minimum width, or at least 2 columns per flag in horizontal mode), and distributes any remaining columns evenly.
If the matrix is not wide enough for all selected flags, later flags are omitted so the displayed flags remain legible.

## Requirements

A fixture with a `matrix2d` layout.
The first matrix in the configuration is used; fixtures with other layouts and later matrices are ignored.

## Commands

Command buffer: none.

## Parameters

Parameter buffer: 9 bytes.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Flag 1 | 0 | enum (`u8`) | 1 (Rainbow) | First pride flag to display (`0` = None). |
| Flag 2 | 1 | enum (`u8`) | 0 (None) | Second pride flag to display (`0` = None). |
| Flag 3 | 2 | enum (`u8`) | 0 (None) | Third pride flag to display (`0` = None). |
| Flag 4 | 3 | enum (`u8`) | 0 (None) | Fourth pride flag to display (`0` = None). |
| Flag 5 | 4 | enum (`u8`) | 0 (None) | Fifth pride flag to display (`0` = None). |
| Brightness | 5 | `u8` | 255 | Maximum channel intensity (`0`–`255`). |
| Orientation | 6 | enum (`u8`) | 0 (Horizontal) | Stripe orientation (`0` = Horizontal, `1` = Vertical). |
| Spacing | 7 | `u8` | 0 | Number of blank columns between side-by-side flags. |
| Colour Mode | 8 | enum (`u8`) | 0 (Full Colour) | Colour palette mode (`0` = Full Colour, `1` = Low Colour). |

### Flags

| Value | Name | Description |
| :-- | :-- | :-- |
| 0 | None | No flag in this slot |
| 1 | Rainbow | 6-stripe Rainbow pride flag |
| 2 | Progress Pride | Rainbow flag with 5-band hoist chevron |
| 3 | Intersex Progress | Progress Pride flag with intersex triangle and ring |
| 4 | Philadelphia Pride | 8-stripe Rainbow flag with black and brown stripes |
| 5 | Gilbert Baker (1978) | Original 8-stripe pride flag |
| 6 | Transgender | 5-stripe Transgender pride flag |
| 7 | Non-Binary | 4-stripe Non-Binary pride flag |
| 8 | Bisexual | Pink, purple, and blue Bisexual pride flag |
| 9 | Pansexual | 3-stripe Pansexual pride flag |
| 10 | Lesbian | 5-stripe sunset Lesbian pride flag |
| 11 | Lesbian (7-Stripe) | 7-stripe sunset Lesbian pride flag |
| 12 | Gay Men (MLM) | 5-stripe ocean Gay Men pride flag |
| 13 | Gay Men (7-Stripe) | 7-stripe ocean Gay Men pride flag |
| 14 | Asexual | 4-stripe Asexual pride flag |
| 15 | Aromantic | 5-stripe Aromantic pride flag |
| 16 | Aroace | 5-stripe sunset Aroace pride flag |
| 17 | Demisexual | Demisexual pride flag with black hoist chevron |
| 18 | Demiromantic | Demiromantic pride flag with black hoist chevron |
| 19 | Intersex | Yellow flag with a purple circle |
| 20 | Agender | 7-stripe Agender pride flag |
| 21 | Genderfluid | 5-stripe Genderfluid pride flag |
| 22 | Genderqueer | 3-stripe Genderqueer pride flag |
| 23 | Polysexual | 3-stripe Polysexual pride flag |
| 24 | Omnisexual | 5-stripe Omnisexual pride flag |
| 25 | Abrosexual | 5-stripe Abrosexual pride flag |
| 26 | Bigender | 7-stripe Bigender pride flag |
| 27 | Demiboy | 7-stripe Demiboy pride flag |
| 28 | Demigirl | 7-stripe Demigirl pride flag |
| 29 | Deminonbinary | 7-stripe Deminonbinary pride flag |
| 30 | Polyamory | Blue, red, and black flag with gold centre symbol |
| 31 | Bear Brotherhood | 7-stripe Bear Brotherhood flag |
| 32 | Leather Pride | 9-stripe Leather pride flag with red heart |

### Orientations

| Value | Name | Description |
| :-- | :-- | :-- |
| 0 | Horizontal | Horizontal stripes with hoist on the left |
| 1 | Vertical | Vertical stripes with hoist at the top |

### Colour Modes

| Value | Name | Description |
| :-- | :-- | :-- |
| 0 | Full Colour | Standard flag colours |
| 1 | Low Colour | High-contrast 4-level palette (`0`, `85`, `170`, `255` per channel) for limited LEDs |

## Presets

No bundled presets.
