# The editor

`halation-editor` is a window for choosing images and tuning the film. Run it on
a folder or an image: `halation-editor path/to/folder`.

## Layout

* **Left:** the folder path, a filter (All, Not rejected, Picks, Unrated), and the
  list of images with a mark for picks (★) and rejects (✗).
* **Centre:** the preview.
* **Right:** view (Original, Print, Negative), scene exposure with an Auto button,
  the stock picker, Save and Load for stock files, and sections for Negative,
  Inter-layer inhibition, Scatter, Halation, Grain and Print.

Keys: left and right (or up and down) move through the visible images, `P` picks,
`X` rejects, `U` clears. Keys are ignored while a text box has focus.

## How it stays responsive

Two background threads do all the heavy work. The UI never waits.

* The **loader** opens an image (developing a raw) off the UI thread.
* The **renderer** takes jobs from a channel and always renders the newest. If
  you drag a slider through twenty positions while one frame renders, the next
  frame rendered is the twentieth.

The preview is the image shrunk to 1400 pixels on the long edge. **Export full
size** renders the original and writes `NAME.print.png` beside it, on a thread of
its own.

## What is saved

For `IMG_0001.dng` the editor writes `IMG_0001.dng.halation.toml`. It holds the
rating, the scene exposure and the whole film stock. It is written when you
change image, rate an image, and on exit.

Selecting an image with no sidecar keeps the current settings, so one look
carries across a set of shots. Selecting one with a sidecar loads its look. A new
image starts at an automatic exposure.

## Taking a screenshot

`halation-editor IMAGE --screenshot out.png` loads the image, waits for the first
preview to be on screen, saves the window and quits. The README image is made
this way.

## Not built yet

No zoom or pan (the preview always fits the window). No side-by-side compare. No
histogram. No curve plots, so you cannot yet see the characteristic curve or the
spectra you are editing. No batch export. See the roadmap.
