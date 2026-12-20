# hl-editor

The `halation-editor` window: pick images, tune the film, see the print.

```sh
halation-editor path/to/folder
halation-editor IMAGE --screenshot out.png     # save the window and quit
```

![The editor](images/editor.png)

* **Left:** folder, filter, and images with ★ picks and ✗ rejects.
* **Centre:** the preview. View: Original, Print or Negative.
* **Right:** scene exposure, stock picker, Save and Load stock files, and every
  part of the stock: Negative (per layer: curve, sensitivity, dye), Inter-layer
  inhibition, Scatter, Halation, Grain, Print (printer lights, paper).

Keys: ←/→ move, `P` pick, `X` reject, `U` clear.

## How it is built

| Module | Content |
|---|---|
| `render` | A loader and a renderer on background threads. The renderer keeps only the newest job. |
| `session` | Folder scan, filters, stepping through visible images. |
| `sidecar` | `IMAGE.halation.toml`: rating, scene exposure and the whole stock. |
| `params` | The sliders for a `FilmStock`. |
| `app` | The window. |

The preview is 1400 pixels on the long edge. **Export full size** writes
`NAME.print.png` beside the image. See `docs/design/editor.md`.

## Not built yet

Zoom and pan, side-by-side compare, curve and spectrum plots, a histogram, batch
export.

## Tests

`cargo nextest run -p hl-editor`. The logic is tested without a window: sidecar
round trips, folder scanning and rating filters, stepping, the renderer delivering
the newest frame, error frames for bad stocks, the loader, and a headless frame of
the parameter panel that changes nothing without input.
