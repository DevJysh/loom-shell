# Loom Shell Design System

> *A calming presence — rendered with graphic-novel discipline.*

## Visual Principles

1. **Ligne Claire Clarity**: Crisp `2px` ink borders, tight `2px` corners, and grounded offset contact shadows define panel hierarchy without blurry visual clutter.
2. **Editorial Restraint**: Subtle paper grain (3–5% opacity) and halftone accents add tactile warmth while keeping every control instantly scannable.
3. **Typography First**:
   - **Display**: `Bebas Neue` — clocks, mastheads, lockscreen titles.
   - **Editorial Accent**: `Cinzel` — small-caps issue headers and metadata dividers.
   - **Body / UI**: `Space Grotesk` — navigation, labels, controls.
   - **Telemetry**: `JetBrains Mono` (`tabular-nums`) — readouts, timestamps, IPC output.
4. **Calm Motion**: Critically damped spring physics (`stiffness = 320`, `damping = 34`) give immediate responsiveness without jitter. Static surfaces trigger zero GPU frames.

## Default Palette: Anastasya

Crafted around glacial silver-white, pale frost blue, deep winter slate, and imperial filigree gold — cold, serene, and high-contrast.

Defined in [`palettes/anastasya.json`](../palettes/anastasya.json).

### Dark Mode (*Anastasya Winter*)

| Token | Hex | Usage |
| :--- | :--- | :--- |
| `background` | `#0C1018` | Base ink canvas |
| `surface` | `#121824` | Primary panels and bars |
| `surface_container` | `#172030` | Capsules and inset cards |
| `primary` | `#93C9F5` | Active borders, focus rings, key indicators |
| `secondary` | `#DFC180` | Filigree rules, hover highlights, chapter labels |
| `tertiary` | `#5D8CC2` | Supporting accents and charts |
| `on_surface` | `#EEF4FA` | Primary typography |
| `outline` | `#4B6488` | Crisp comic panel borders |
| `shadow` | `#04060A` | Hard offset contact shadow |

### Light Mode (*Anastasya Snow*)

| Token | Hex | Usage |
| :--- | :--- | :--- |
| `background` | `#F4F8FC` | Crisp porcelain snow canvas |
| `surface` | `#EAF1F8` | Primary panels and bars |
| `surface_container` | `#E4EDF6` | Capsules and inset cards |
| `primary` | `#2B659C` | Active ink accents and focus rings |
| `secondary` | `#9A7730` | Burnished gold rules and editorial labels |
| `on_surface` | `#101724` | High-contrast dark ink typography |
| `outline` | `#384E6E` | Panel ink strokes |

## Shell Families × Global Styles

Shell layout and visual material are independent axes:

- **Families**: `Folio` (edge bar + attached panels), `Weave` (dynamic island + dock), `Plate` (floating bar + spread dashboard), `Desk` (grounded taskbar + Start drawer).
- **Global Styles**: `Ligne Claire` (signature comic ink), `Nocturne Ink` (high-contrast dark print), `Washi Paper` (calm warm parchment), `Quiet Glass` (frosted blur + hairline ink).
