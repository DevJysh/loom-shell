# Loom Shell Design System

> *A calming presence — rendered with graphic-novel discipline.*

## Visual Principles

1. **Ligne Claire Clarity**: Crisp `2px` ink borders, tight `2px–3px` corners, and grounded hard offset contact shadows define hierarchy cleanly without muddy glow blurs.
2. **Editorial Restraint**: Subtle paper grain (3–4% opacity) and faint halftone accents provide print-like warmth while keeping every pill and list item immediately scannable.
3. **Typography First**:
   - **Display**: `Bebas Neue` — clocks, mastheads, lockscreen headers.
   - **Editorial Accent**: `Cinzel` — small-caps issue headers and metadata dividers.
   - **Body / UI**: `Space Grotesk` — bar capsules, launcher items, file lists, controls.
   - **Telemetry**: `JetBrains Mono` (`tabular-nums`) — readouts, timestamps, percentages, CLI output.
4. **Calm Motion**: Critically damped spring physics (`stiffness = 320`, `damping = 34`) give immediate tactile feedback with zero jitter. Static surfaces render zero GPU frames.

## Segmented Comic Top Bar Anatomy

Loom Shell's default bar anchors to the top edge (`40px` height) with a crisp `2px` ink frame and three balanced capsule clusters:

- **Left Cluster**: Crest / Launcher badge · Active Window pill · Now Playing pill · System Tray capsule · System Updates badge.
- **Center Cluster**: Focused Workspace & Running-App Dock capsule featuring crisp app icons and a bold filigree-gold active underline indicator.
- **Right Cluster**: Individual compact status pills for Volume, Network, Battery, CPU/Sysmon, Clock, Night Light / Idle, and Notification count.

Each capsule uses `1.75px` ink borders, `3px` corners, and a `2px` hard contact shadow. The bar can also anchor to `bottom`, `left`, or `right` edges via `bar.toml`.

## Default Palette: Anastasya

Crafted around glacial silver-white, pale frost blue, deep winter slate, and imperial filigree gold — cold, serene, and high-contrast. Defined in [`palettes/anastasya.json`](../palettes/anastasya.json).

### Dark Mode (*Anastasya Winter*)

| Token | Hex | Usage |
| :--- | :--- | :--- |
| `background` | `#0C1018` | Base ink canvas |
| `surface` | `#121824` | Primary panels, launcher, file explorer |
| `surface_container` | `#172030` | Bar capsules and inset cards |
| `primary` | `#93C9F5` | Active borders, focus rings, key indicators |
| `secondary` | `#DFC180` | Active dock underline, filigree rules, hover highlights |
| `tertiary` | `#5D8CC2` | Supporting accents and telemetry charts |
| `on_surface` | `#EEF4FA` | Primary typography |
| `outline` | `#4B6488` | Crisp comic panel borders |
| `shadow` | `#04060A` | Hard offset contact shadow |

### Light Mode (*Anastasya Snow*)

| Token | Hex | Usage |
| :--- | :--- | :--- |
| `background` | `#F4F8FC` | Crisp porcelain snow canvas |
| `surface` | `#EAF1F8` | Primary panels, launcher, file explorer |
| `surface_container` | `#E4EDF6` | Bar capsules and inset cards |
| `primary` | `#2B659C` | Active ink accents and focus rings |
| `secondary` | `#9A7730` | Burnished gold accents and rules |
| `on_surface` | `#101724` | High-contrast dark ink typography |
| `outline` | `#384E6E` | Panel ink strokes |

## Global Material Styles

Every surface (bar, panels, launcher, file explorer, lockscreen) supports four global styles:

- **Ligne Claire** *(default)*: Crisp `2px` ink borders, tight corners, hard offset contact shadows, subtle paper grain.
- **Nocturne Ink**: High-contrast dark print treatment with deepened ink shadows.
- **Washi Paper**: Calm daytime warm-paper ink surfaces.
- **Quiet Glass**: Soft frosted compositor blur with hairline ink borders.
