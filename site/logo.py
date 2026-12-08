"""Draw the pixel logo, a stopwatch then L, infinity and m, into docs/assets.

Each glyph is a grid of text: `#` is a pixel, `.` is empty. Edit a grid and run
`python3 logo.py` from this folder to redraw every variant.
"""

from pathlib import Path

ASSETS = Path(__file__).parent / "docs" / "assets"
HEIGHT = 21  # rows of the canvas
DIAL_CENTER = 11  # row of the stopwatch's center; the other glyphs, all of odd height, are centered on it
HANDS_LOWER = 1  # rows the hands sit below the stopwatch's center
GAP = 3  # empty columns between the letters
STOPWATCH_GAP = 6  # empty columns between the stopwatch and the L
PIXEL = 32  # size of one pixel in the SVG
MARGIN = 3  # empty pixels around the logo

INK = 1
ACCENT = 2  # the hands and the infinity, for a variant that colours them apart


def glyph(rows, color=INK):
    return [[color if cell == "#" else 0 for cell in row] for row in rows]


# fmt: off
RING = (  # odd size, so the center is a pixel
    ["......#######......",
     "....###########....",
     "...##.........##...",
     "..##...........##..",
     ".##.............##.",
     ".##.............##."]
    + ["##...............##"] * 7
    + [".##.............##.",
       ".##.............##.",
       "..##...........##..",
       "...##.........##...",
       "....###########....",
       "......#######......"]
)
# fmt: on


def stopwatch():
    crown = [".......#####.......", ".........#........."]
    # the ring takes rows 2 to 20, its center is row 11, column 9
    grid = glyph(crown + RING)
    corner = DIAL_CENTER + HANDS_LOWER  # row where the two hands meet
    for y in range(corner - 5, corner + 1):  # minute hand
        grid[y][9] = ACCENT
    for x in range(9, 15):  # hour hand
        grid[corner][x] = ACCENT
    return grid


LETTER_HEIGHT = 15  # rows of the L and the m

# fmt: off
LETTER_L = glyph(["##........"] * (LETTER_HEIGHT - 2) + ["##########"] * 2)

INFINITY = glyph([
    "...###.......###...",
    "..#...#.....#...#..",
    ".#.....#...#.....#.",
    "#.......#.#.......#",
    "#........#........#",
    "#.......#.#.......#",
    ".#.....#...#.....#.",
    "..#...#.....#...#..",
    "...###.......###...",
], ACCENT)

LETTER_M = glyph([
    "##.#####.#####..",
    "###############.",
] + ["##.....##.....##"] * (LETTER_HEIGHT - 2))
# fmt: on

VARIANTS = {
    "black": {INK: "#000000", ACCENT: "#000000", "background": None},
    "white": {INK: "#ffffff", ACCENT: "#ffffff", "background": None},
    # for the README
    "banner": {INK: "#000000", ACCENT: "#000000", "background": "#ffffff"},
}
# The favicon: the stopwatch alone, black, white when the browser is in dark mode.
ICON_COLORS = {INK: "#000000", ACCENT: "#000000", "background": None, "dark": "#ffffff"}
ICON_MARGIN = 1
# The site header's logo: the stopwatch alone, black, no media rule, so that the
# site's own light and dark toggle (palette.css) decides its colour.
STOPWATCH_COLORS = {INK: "#000000", ACCENT: "#000000", "background": None}


def centered(grid):
    width = len(grid[0])
    above = DIAL_CENTER - len(grid) // 2
    below = HEIGHT - len(grid) - above
    return (
        [[0] * width for _ in range(above)] + grid + [[0] * width for _ in range(below)]
    )


def draw(glyphs, gaps, colors, margin=MARGIN):
    """Draw the glyphs left to right, `gaps[i]` empty columns after glyph `i`."""
    columns = sum(len(grid[0]) for grid in glyphs) + sum(gaps)
    width = (columns + 2 * margin) * PIXEL
    height = (HEIGHT + 2 * margin) * PIXEL
    lines = [
        (
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}" shape-rendering="crispEdges">'
        )
    ]
    if "dark" in colors:
        lines.append(
            f"<style>@media (prefers-color-scheme: dark) {{ rect {{ fill: {colors['dark']}; }} }}</style>"
        )
    if colors["background"]:
        lines.append(
            f'<rect width="{width}" height="{height}" fill="{colors["background"]}"/>'
        )
    left = margin
    for grid, gap in zip(glyphs, gaps + [0]):
        for y, row in enumerate(grid):
            for x, color in enumerate(row):
                if color:
                    lines.append(
                        f'<rect x="{(left + x) * PIXEL}" y="{(margin + y) * PIXEL}" '
                        f'width="{PIXEL}" height="{PIXEL}" fill="{colors[color]}"/>'
                    )
        left += len(grid[0]) + gap
    lines.append("</svg>")
    return "\n".join(lines) + "\n"


def main():
    glyphs = [stopwatch(), centered(LETTER_L), centered(INFINITY), centered(LETTER_M)]
    gaps = [STOPWATCH_GAP, GAP, GAP]
    for name, colors in VARIANTS.items():
        path = ASSETS / f"chronoloom-pixel-{name}.svg"
        path.write_text(draw(glyphs, gaps, colors))
        print(f"wrote {path}")
    # 19 columns plus 2 make it as wide as it is tall
    square = [[0] + row + [0] for row in stopwatch()]
    path = ASSETS / "chronoloom-pixel-icon.svg"
    path.write_text(draw([square], [], ICON_COLORS, margin=ICON_MARGIN))
    print(f"wrote {path}")
    path = ASSETS / "chronoloom-pixel-stopwatch.svg"
    path.write_text(draw([square], [], STOPWATCH_COLORS, margin=ICON_MARGIN))
    print(f"wrote {path}")


if __name__ == "__main__":
    main()
