# oputmaze brand

The mark is an octagon maze around a play triangle: a video (play) built from paths you write (maze).

## Colours

| Name | Hex | Use |
|---|---|---|
| Maze orange | `#FF8048` | the mark, accent in the UI |
| Ink | `#0D0E12` | icon tile, app background |
| Paper | `#F4F5F7` | play triangle, text on ink |
| Peach | `#FFB38A` | secondary accent only, never in the mark |

## Wordmark

`oputmaze`, always lowercase, Inter SemiBold.

## Usage

- Keep clear space around the icon of at least 1/8 of its width.
- At 20 px and below use the simplified mark (one ring + play). The `.ico` already does this.
- Do not recolour, outline, rotate or add shadows to the mark.

## Files

| File | For |
|---|---|
| `oputmaze.ico` | Windows exe, shortcuts, installer (16 to 256 px) |
| `oputmaze-256.png` | app window icon |
| `oputmaze-1024.png` | master icon |
| `oputmaze-lockup.png` | README, release notes, slides |
| `source.png` | original artwork (generated with ChatGPT) |

Rebuild: `python assets/brand/make_icons.py`. After changing the `.ico`, rebuild the Windows resource
from a Visual Studio developer prompt: `rc /fo assets\brand\oputmaze.res assets\brand\oputmaze.rc`.
