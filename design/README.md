# Design

tako's design kit. Open [kit.figcraft](kit.figcraft) in FigCraft.

> Draft. Three directions to compare. Pick one, or mix them.

## What's in the kit

| Page         | What's on it                                                                           |
| ------------ | -------------------------------------------------------------------------------------- |
| 00 Palette   | The 4 base colours, 3 status colours for Compare (right, gap, wrong), and the logo ink |
| A · Abyss    | Dark and dense, like a good terminal. Inter + JetBrains Mono, small radii.             |
| B · Shallows | Light and calm, like a good doc. Avenir Next + JetBrains Mono, medium radii.           |
| C · Tide     | Friendly and round, with a navy sidebar. SF Pro Rounded + JetBrains Mono, big radii.   |
| D · Ideas    | Five low-friction ideas from the [research](research.md), as mockups                   |

Each direction has the same parts, so you can compare them side by side:

- colour roles
- type scale
- components: buttons, confidence picker, arm status, result pills, prompt
- core cards: Predict, Compare, and a flash round item
- a sample screen: the Feature loop at the Predict step

## Base palette

| Name     | Hex       | Use                           |
| -------- | --------- | ----------------------------- |
| navy-900 | `#0F2854` | Depth, dark surfaces, text    |
| blue-700 | `#1C4D8D` | Brand, logo, primary          |
| blue-400 | `#4988C4` | Links, focus, arms at work    |
| ice-100  | `#BDE8F5` | Highlights, tints, your guess |

## Variables

The file has two variable collections:

- **Palette**: the base colours and the status colours.
- **Theme**: colour roles (`bg`, `surface`, `text`, `primary`, …) with one mode per direction: Abyss, Shallows, Tide.

All three directions use the same layers. Each one only switches the Theme mode, the fonts, and the radii. Direction C sets the sidebar to the Abyss mode.

## Previews

PNG exports of each page are in [previews/](previews/README.md).
