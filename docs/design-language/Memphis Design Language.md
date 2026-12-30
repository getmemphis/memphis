# Memphis Design Language

Dec 30, 2026 · @chloë

Version 0.1, draft. This standard defines how Memphis, a lightweight shell replacement for Windows 11, looks and behaves.

## 1 Scope

It applies to the shell, its settings app, first-party plugins and project graphics such as the repository card. Third-party plugins should follow it. App windows that Memphis only hosts are out of scope.

### 1.1 Conformance wording

- **Must** and **must not** mark requirements. Breaking one makes a surface non-conforming.
- **Should** and **should not** mark strong defaults. Depart from one only with a written reason.
- **May** marks an option.

Each rule has an ID, such as COL-2, so issues and reviews can cite it. IDs are never reused.

### 1.2 Principles

When two rules conflict, the principle listed first wins.

1. **Readable first.** Every label and glyph survives 16 px and both themes.
2. **Light by construction.** Flat fills, few shapes, no gradients, blurs or bitmap textures in our own artwork.
3. **One loud thing.** Each view has a single bold element. Everything around it stays quiet.
4. **Offset, not depth.** A hard, shifted shape replaces soft shadow. It is the signature of the style.

## 2 Color

Four bright colors carry the brand. Ink, white and three surface colors carry everything people read.

![Memphis palette: blue, pink, yellow, mint, ink, night, dusk and mist, each with its hex value and role](images/image-33e40770514aa373.png)

### 2.1 Rules

- **COL-1** Artwork and interface must use only the palette above and the theme tokens in section 8.
- **COL-2** Content on blue must be white. Content on pink, yellow or mint must be ink.
- **COL-3** Pink, yellow and mint must not be used for text on light surfaces.
- **COL-4** Blue is the only action color: primary buttons, selection and switches that are on.
- **COL-5** Pink, yellow and mint should cover no more than about a tenth of a settings page. The logo and repository card are exempt.
- **COL-6** Color must not be the only sign of a state. Pair it with an icon, a shape or a word.
- **COL-7** Gradients must not be used.

### 2.2 Measured contrast

Ratios follow the WCAG 2 formula. Text needs 4.5:1, and large text and glyphs need 3:1.

| Pair | Ratio | Text use |
| --- | --- | --- |
| Ink on white | 17.9:1 | Allowed |
| Ink on yellow | 12.2:1 | Allowed |
| Ink on mint | 11.1:1 | Allowed |
| White on blue | 7.6:1 | Allowed |
| Ink on pink | 6.9:1 | Allowed |
| White on pink | 2.6:1 | Not allowed |
| Ink on blue | 2.4:1 | Not allowed |
| White on yellow | 1.5:1 | Not allowed |

## 3 Typography

Outfit speaks for the brand, and Segoe UI Variable does the work.

| Style | Font | Size / line height | Weight | Used for |
| --- | --- | --- | --- | --- |
| Display | Outfit | 40 / 48 px | 700 | Welcome and about screens |
| Title | Outfit | 28 / 36 px | 700 | Page titles |
| Heading | Outfit | 20 / 28 px | 600 | Section headings |
| Body strong | Segoe UI Variable | 14 / 20 px | 600 | Setting names, buttons |
| Body | Segoe UI Variable | 14 / 20 px | 400 | Descriptions, menus |
| Caption | Segoe UI Variable | 12 / 16 px | 400 | Hints, timestamps |
| Code | JetBrains Mono | 13 / 20 px | 400 | Hotkeys, paths, config |

- **TYP-1** Outfit must not be set below 20 px.
- **TYP-2** Text must not be set below 12 px.
- **TYP-3** Segoe UI Variable must be used from the system and must not be bundled. Its license does not allow redistribution.
- **TYP-4** The interface must fall back to Segoe UI, then the system sans serif.
- **TYP-5** Labels must use sentence case. The wordmark is always lowercase: memphis.
- **TYP-6** Text must follow the Windows text size setting.

## 4 Logo

The logo is a lowercase m built from two overlapping arches on a blue tile. It has two drawings, chosen by size.

### 4.1 Construction

All values are in units of the 256-unit canvas.

![Logo construction on a 256-unit grid with its dimensions, beside the small drawing for 24 px and below](images/image-d16504c966a0cb8d.png)

| Part | Value |
| --- | --- |
| Tile | 224 square, inset 16, corner radius 50, blue |
| Front arch | Pink, legs 36 wide, 26 apart |
| Back arch | Yellow, moved 62 right, behind the pink arch |
| Striped leg | 5 bands of 12, white and ink, white first and last |
| Shadow | Ink, moved 8 right and 8 down |

### 4.2 Rules

- **LOG-1** Use the full drawing above 24 px and the small drawing at 24 px and below.
- **LOG-2** The small drawing must have no shadow and no bands. Its last leg ends in solid white.
- **LOG-3** The logo must not be shown below 16 px.
- **LOG-4** Keep clear space of at least one eighth of the tile width on every side. Taskbar and tray icons are exempt.
- **LOG-5** The logo must not be recolored, rotated, outlined, stretched or given a soft shadow.
- **LOG-6** The arches may appear without the tile only on blue, at 96 px tall or more.

## 5 Iconography

Every icon is one glyph with two layers, a shifted fill under a line. That glyph ships in two styles, tile and line.

![How a glyph is built: shifted fill, then line, then both together, beside the four tile color pairs](images/image-11b6b57ef8c66fca.png)

### 5.1 Glyph

- **ICO-1** Glyphs must be drawn on a 24-unit grid with a 2-unit line, round caps and round joins.
- **ICO-2** Each glyph must have one fill layer, moved 1.5 right and 1.5 down so it sits off-register with the line.
- **ICO-3** The line alone must identify the icon. The fill is decoration and may be removed.
- **ICO-4** Dots must be the same width as the line.
- **ICO-5** Glyphs should be built from circles, arches, rectangles and straight strokes.
- **ICO-6** Glyphs must not contain third-party logos. The Bluetooth symbol is the one exception, used only for that setting.

### 5.2 Tile style

A tile is a 40-unit square with corner radius 9 and the glyph centered at 24 units.

| Tile | Line | Fill |
| --- | --- | --- |
| Blue | White | Pink |
| Pink | Ink | Yellow |
| Yellow | Ink | Pink |
| Mint | Ink | White |

- **ICO-7** Tiles must use one of these four pairs.
- **ICO-8** Neighboring tiles should not share a color. Tile color carries no meaning.
- **ICO-9** An icon must keep its tile color everywhere in the settings app.
- **ICO-10** Tiles must not be shown below 32 px. Use the line style instead.

### 5.3 Line style

- **ICO-11** The line must take the surrounding text color.
- **ICO-12** The fill must be the theme accent, or the text color at 28% opacity.
- **ICO-13** Line icons should be 20 px or larger and must not be below 16 px.
- **ICO-14** One row, menu or toolbar must not mix the two styles.

## 6 Shape and layout

Spacing runs on a 4 px base, and corners grow with the size of the surface.

| Element | Radius | Padding |
| --- | --- | --- |
| Button, text field | 8 px | 12 px sides |
| Menu, tooltip | 12 px | 8 px |
| Card, dialog | 16 px | 16 px |
| Floating taskbar | 24 px | 16 px sides |

- **LAY-1** Spacing must be 4, 8, 12, 16, 24, 32 or 48 px.
- **LAY-2** Pointer targets must be at least 32 px, and at least 44 px in touch mode.
- **LAY-3** Offset shadows must be solid ink, with no blur, moved equally right and down.
- **LAY-4** Offset shadows must appear only on artwork and on the one emphasized element of a view.
- **LAY-5** Cards and menus should separate by surface color, or by a 1 px outline where the colors are too close.
- **LAY-6** In the interface, decorative shapes such as the squiggle and circle must appear only on welcome, about and empty screens. Project graphics may use them freely.

## 7 Components and motion

Every interactive component defines five states: rest, hover, pressed, focused and disabled.

### 7.1 Components

- **CMP-1** A view should have at most one primary button. It is accent-filled with a white label.
- **CMP-2** Secondary buttons must use a 1 px outline and the text color.
- **CMP-3** Destructive buttons must use the danger color and name the action, such as “Delete theme”.
- **CMP-4** Switches must show their state by thumb position as well as color.
- **CMP-5** A settings row holds an icon, a name, an optional description and one control, in that order.
- **CMP-6** The selected navigation item must have a fill and a visible marker on its leading edge.
- **CMP-7** Taskbar items must show running and active states with different marker lengths.

### 7.2 Motion

| Token | Duration | Used for |
| --- | --- | --- |
| Fast | 100 ms | Hover, press, switches |
| Normal | 180 ms | Menus, flyouts |
| Slow | 280 ms | Page and workspace changes |

- **MOT-1** Entrances must ease out, and exits must ease in.
- **MOT-2** Interface motion must not exceed 300 ms or block input.
- **MOT-3** Bounce and overshoot must not be used.
- **MOT-4** When Windows animation effects are off, changes must be instant.

## 8 Theming

A theme is a set of values for the tokens below. Components read tokens and never raw colors.

| Token | Light | Dark | Role |
| --- | --- | --- | --- |
| `--memphis-window` | #F6F5FF | #1B1838 | Window background |
| `--memphis-card` | #FFFFFF | #2A2650 | Cards, menus |
| `--memphis-text` | #14103D | #FFFFFF | Main text, icon line |
| `--memphis-text-muted` | #5B5780 | #B9B5DC | Descriptions, hints |
| `--memphis-outline` | #8A86AD | #8A86AD | Control outlines |
| `--memphis-action` | #3B34E0 | #5A52FF | Primary buttons, selection |
| `--memphis-on-action` | #FFFFFF | #FFFFFF | Content on action |
| `--memphis-accent` | #FF9DBE | #5A52FF | Line icon fill |
| `--memphis-focus` | #3B34E0 | #FFD02E | Focus ring |
| `--memphis-danger` | #C2183F | #FF8FA3 | Destructive actions, errors |
| `--memphis-on-danger` | #FFFFFF | #14103D | Content on danger |

- **THM-1** Every theme must define all eleven tokens.
- **THM-2** Memphis must ship light and dark themes and follow the Windows setting by default.
- **THM-3** Text and on-color tokens must reach 4.5:1 on every surface they are used on.
- **THM-4** Outline and focus tokens must reach 3:1 against window and card.
- **THM-5** Memphis should warn when an imported theme fails THM-3 or THM-4, and still let the user apply it.
- **THM-6** Themes must not recolor the logo or icon tiles.

## 9 Accessibility

A surface that fails this section is non-conforming, whatever else it gets right.

- **ACC-1** Every function must work by keyboard alone, in a logical focus order.
- **ACC-2** Keyboard focus must show a 2 px ring with a 2 px gap.
- **ACC-3** Icon-only controls must have an accessible name and a tooltip.
- **ACC-4** Controls must expose name, role and state through UI Automation.
- **ACC-5** In a Windows contrast theme, system colors must replace all tokens and icon fills must be removed.
- **ACC-6** Layouts must hold at 200% text size without lost content.

## Annex A: Conformance checklist

A surface conforms when every applicable box is ticked. Passing this list does not replace the full rules.

- [ ] Only tokens or palette colors are used (COL-1)
- [ ] Content on each bright color uses its allowed pair (COL-2)
- [ ] No state relies on color alone (COL-6)
- [ ] Outfit is 20 px or larger, and all text is 12 px or larger (TYP-1, TYP-2)
- [ ] The correct logo drawing is used for its size (LOG-1)
- [ ] Icons follow the grid, line and offset (ICO-1, ICO-2)
- [ ] Tiles are 32 px or larger, and styles are not mixed (ICO-10, ICO-14)
- [ ] Pointer targets are 32 px or larger (LAY-2)
- [ ] Motion stays within 300 ms and respects the system setting (MOT-2, MOT-4)
- [ ] Light, dark and contrast themes were all checked (THM-2, ACC-5)
- [ ] The whole surface works by keyboard with visible focus (ACC-1, ACC-2)

## Annex B: Icon names

The core set has 60 icons. Names are lowercase with hyphens, match the file names, and must not change once released.

| Group | Names |
| --- | --- |
| General | settings, search, account, users, sign-in, notifications, language, date-time, accessibility, about |
| Personalization | themes, colors, wallpaper, fonts, light-mode, dark-mode, contrast, cursor, corners, transparency |
| Shell | taskbar, start-menu, system-tray, desktop-icons, snapping, workspaces, title-bars, animations, hotkeys, widgets |
| System | display, sound, network, bluetooth, battery, storage, performance, keyboard, mouse, printer |
| Apps & data | apps, default-apps, startup, plugins, privacy, permissions, location, updates, backup, developer |
| Actions | power, restart, sleep, sign-out, add, edit, delete, reset, import, export |
